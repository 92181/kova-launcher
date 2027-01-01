use crate::state::{
    ActiveModal, AppTab, LIBRARY_DROPDOWN_FILTERS, LibraryToolbarItem, PerGameDraft,
    ProtonInstallProgress, SettingsCategory, SettingsDraft, ShutdownOption, ToastMessage,
};
use crate::text_input::{TextFieldId, TextFieldState, handle_text_key_event};
use crate::theme::Theme;
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    WindowControlArea, div, px, svg,
};
use launcher_core::{
    AccentColor, ArtworkKind, GameId, GameLaunchConfig, GameRecord, InstallState, LibraryFilter,
    LibraryQuery, LibraryStore, Storefront, ThemeMode, UiScale,
};
use launcher_input::{
    ControllerStatus, GamepadEvent, GamepadManager, InputMode, NavAction, SpatialGrid,
};
use launcher_runner::{
    PlatformPowerProvider, PowerAction, PowerCapabilities, ProtonGeRelease, SystemPowerProvider,
    discover_runners, fetch_proton_ge_releases, install_proton_ge_release_with_progress,
    launch_prepared_game,
};
use launcher_stores::{
    CliToolKind, DownloadManager, EpicAdapter, GogAdapter, SteamAdapter, StorefrontProvider,
    detect_tool, install_tool_from_github, steam::steam_cover_fallbacks,
};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tracing::info;

enum DownloadAction {
    OpenSteam,
    Toggle { task_id: String, is_paused: bool },
    Cancel(String),
    Launch(GameId),
    Clear(String),
}

pub struct LauncherApp {
    pub store: LibraryStore,
    pub downloads: DownloadManager,
    pub runtime: Arc<Runtime>,
    pub power: Arc<PlatformPowerProvider>,
    pub power_caps: PowerCapabilities,
    pub _gamepad: GamepadManager,

    pub focus_handle: FocusHandle,
    pub input_mode: InputMode,
    pub keyboard_nav: bool,
    pub controller_status: ControllerStatus,

    pub active_tab: AppTab,
    pub query: LibraryQuery,
    pub filtered_games: Vec<GameRecord>,
    pub grid: SpatialGrid,
    pub library_scroll: ScrollHandle,

    pub downloads_focus_idx: usize,
    pub settings_category: SettingsCategory,
    pub settings_cat_focus: usize,
    pub modal: ActiveModal,
    pub modal_focus_idx: usize,

    pub text_fields: TextFieldState,
    pub per_game_draft: PerGameDraft,
    pub settings_draft: SettingsDraft,

    pub syncing: bool,
    pub clock_label: String,
    pub toast: Option<ToastMessage>,
    pub library_filter_menu_open: bool,
    pub library_toolbar_focus: Option<LibraryToolbarItem>,
    pub library_filter_menu_focus: usize,
}

impl LauncherApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = LibraryStore::open_default().expect("failed to open launcher library store");
        let runtime = Arc::new(
            Runtime::new().expect("failed to create tokio runtime for launcher background tasks"),
        );
        let downloads = DownloadManager::new(store.clone());
        let power = Arc::new(PlatformPowerProvider);
        let gamepad = GamepadManager::start();
        let gamepad_rx = gamepad.subscribe();

        let cfg = store.config();
        let onboarding_completed = cfg.onboarding_completed;
        let steam_root = SteamAdapter::new(store.clone()).locate_steam_root();

        let settings_draft = SettingsDraft {
            panel_focus: None,
            steam_path: cfg
                .steam
                .custom_steam_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            gog_install_dir: cfg.gog.default_install_dir.display().to_string(),
            epic_install_dir: cfg.epic.default_install_dir.display().to_string(),
            auth_code_input: String::new(),
            discovered_runners: discover_runners(store.paths(), steam_root.as_deref()),
            proton_releases: Vec::new(),
            proton_loading: false,
            proton_install: None,
            installing_tool: None,
            cli_tool_statuses: None,
            cli_tools_loading: false,
        };

        let query = LibraryQuery::default();
        let filtered_games = store.query_games(&query);
        let grid = SpatialGrid::new(filtered_games.len(), 5);

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let mut app = Self {
            store,
            downloads,
            runtime,
            power,
            power_caps: PowerCapabilities::default(),
            _gamepad: gamepad,
            focus_handle,
            input_mode: InputMode::Pointer,
            keyboard_nav: false,
            controller_status: ControllerStatus::default(),
            active_tab: AppTab::Library,
            query,
            filtered_games,
            grid,
            library_scroll: ScrollHandle::new(),
            downloads_focus_idx: 0,
            settings_category: SettingsCategory::AccountsSync,
            settings_cat_focus: 0,
            modal: if onboarding_completed {
                ActiveModal::None
            } else {
                ActiveModal::Onboarding
            },
            modal_focus_idx: 0,
            text_fields: TextFieldState::default(),
            per_game_draft: PerGameDraft::default(),
            settings_draft,
            syncing: false,
            clock_label: current_clock_label(),
            toast: None,
            library_filter_menu_open: false,
            library_toolbar_focus: None,
            library_filter_menu_focus: 0,
        };

        app.spawn_background_workers(gamepad_rx, cx);
        app.prefetch_visible_artwork(app.store.clone(), cx);
        app.refresh_cli_tool_statuses(cx);
        app
    }

    fn spawn_background_workers(
        &self,
        mut gamepad_rx: tokio::sync::broadcast::Receiver<GamepadEvent>,
        cx: &mut Context<Self>,
    ) {
        // 1. Gamepad listener loop
        cx.spawn(async move |weak, cx| {
            loop {
                match gamepad_rx.recv().await {
                    Ok(GamepadEvent::Action(action)) => {
                        let _ = weak.update(cx, |this, cx| {
                            this.input_mode = InputMode::Controller;
                            this.handle_nav_action(action, cx);
                        });
                    }
                    Ok(GamepadEvent::StatusChanged(status)) => {
                        let _ = weak.update(cx, |this, cx| {
                            this.controller_status = status;
                            cx.notify();
                        });
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        })
        .detach();

        // 2. Power capabilities probe
        let power = self.power.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let caps = rt
                .spawn(async move { power.capabilities().await })
                .await
                .unwrap_or_default();
            let _ = weak.update(cx, |this, cx| {
                this.power_caps = caps;
                cx.notify();
            });
        })
        .detach();

        // 3. 1-second timer tick for clock, Steam ACF download monitoring, and toast expiry
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(1))
                    .await;
                let keep_going = weak
                    .update(cx, |this, cx| {
                        this.clock_label = current_clock_label();
                        this.downloads.sync_steam_downloads();
                        if let Some(toast) = &this.toast
                            && Instant::now() >= toast.expires_at
                        {
                            this.toast = None;
                        }
                        if this.active_tab == AppTab::Library {
                            this.refresh_filtered_games();
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();

        // 4. Optional auto-sync on startup
        if self.store.config().display.auto_sync_on_startup {
            let weak_self = cx.entity().downgrade();
            cx.spawn(async move |_weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let _ = weak_self.update(cx, |this, cx| {
                    this.sync_all_libraries(cx);
                });
            })
            .detach();
        }
    }

    pub fn refresh_filtered_games(&mut self) {
        self.filtered_games = self.store.query_games(&self.query);
        self.grid.set_layout(self.filtered_games.len(), self.grid.columns);
    }

    fn download_actions(&self) -> Vec<DownloadAction> {
        let tasks = self.store.list_download_tasks();
        let mut actions = Vec::new();
        for task in &tasks {
            if matches!(task.status, launcher_core::DownloadStatus::Completed) {
                continue;
            }
            if task.is_read_only {
                actions.push(DownloadAction::OpenSteam);
            } else {
                let is_paused = matches!(
                    task.status,
                    launcher_core::DownloadStatus::Paused
                        | launcher_core::DownloadStatus::Failed(_)
                );
                actions.push(DownloadAction::Toggle {
                    task_id: task.task_id.clone(),
                    is_paused,
                });
                actions.push(DownloadAction::Cancel(task.task_id.clone()));
            }
        }
        for task in &tasks {
            if matches!(task.status, launcher_core::DownloadStatus::Completed) {
                actions.push(DownloadAction::Launch(task.game_id.clone()));
                actions.push(DownloadAction::Clear(task.task_id.clone()));
            }
        }
        actions
    }

    fn activate_download_action(&mut self, action: DownloadAction, cx: &mut Context<Self>) {
        match action {
            DownloadAction::OpenSteam => {
                let _ = launcher_stores::SteamAdapter::open_steam_uri(
                    "steam://open/downloads",
                );
                self.push_toast("Opened Steam Downloads", false, cx);
            }
            DownloadAction::Toggle { task_id, is_paused } => {
                if is_paused {
                    self.resume_download(task_id, cx);
                } else {
                    self.pause_download(task_id, cx);
                }
            }
            DownloadAction::Cancel(task_id) => self.cancel_download(task_id, cx),
            DownloadAction::Launch(game_id) => self.launch_game(game_id, cx),
            DownloadAction::Clear(task_id) => {
                let _ = self.store.remove_download_task(&task_id);
                cx.notify();
            }
        }
    }

    pub(crate) fn nav_focus_active(&self) -> bool {
        self.input_mode == InputMode::Controller || self.keyboard_nav
    }

    pub(crate) fn settings_controller_focus(&self) -> Option<usize> {
        if self.nav_focus_active() {
            self.settings_draft.panel_focus
        } else {
            None
        }
    }

    pub(crate) fn settings_cli_tool_kinds(&self) -> Vec<CliToolKind> {
        self.settings_draft
            .cli_tool_statuses
            .as_ref()
            .map(|statuses| statuses.iter().map(|status| status.kind).collect())
            .unwrap_or_else(available_cli_tool_kinds)
    }

    pub fn settings_panel_item_count(&self) -> usize {
        match self.settings_category {
            SettingsCategory::AccountsSync => 8,
            SettingsCategory::Appearance => {
                AccentColor::ALL.len() + ThemeMode::ALL.len() + 2
            }
            SettingsCategory::StorageCli => 2 + self.settings_cli_tool_kinds().len() + 1,
            SettingsCategory::Compatibility => {
                if launcher_runner::linux_compatibility_supported() {
                    5 + self.settings_draft.proton_releases.len()
                } else {
                    0
                }
            }
            SettingsCategory::DisplayInput => 1 + UiScale::ALL.len() + 1 + 1,
        }
    }

    pub fn activate_settings_panel_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        match self.settings_category {
            SettingsCategory::AccountsSync => match idx {
                0 => self.sync_all_libraries(cx),
                1 => self.save_steam_settings_and_sync(cx),
                2 => {
                    if launcher_stores::gog::embedded_login_available() {
                        self.start_embedded_gog_login(cx);
                    } else {
                        self.open_browser_auth_prompt(Storefront::Gog, cx);
                    }
                }
                3 => self.sync_storefront(Storefront::Gog, cx),
                4 => {
                    let gog = launcher_stores::GogAdapter::new(self.store.clone());
                    let _ = gog.sign_out();
                    self.push_toast("Signed out of GOG", false, cx);
                }
                5 => {
                    if launcher_stores::epic::embedded_login_available() {
                        self.start_embedded_epic_login(cx);
                    } else {
                        self.open_browser_auth_prompt(Storefront::Epic, cx);
                    }
                }
                6 => self.sync_storefront(Storefront::Epic, cx),
                7 => self.sign_out_epic(cx),
                _ => {}
            },
            SettingsCategory::Appearance => {
                let accents = AccentColor::ALL.len();
                let themes = ThemeMode::ALL.len();
                if idx < accents {
                    let color = AccentColor::ALL[idx];
                    let _ = self.store.update_config(|c| c.display.accent_color = color);
                } else if idx < accents + themes {
                    let mode = ThemeMode::ALL[idx - accents];
                    let _ = self.store.update_config(|c| c.display.theme = mode);
                } else if idx == accents + themes {
                    let _ = self.store.update_config(|c| {
                        c.display.gamecard_badges = !c.display.gamecard_badges;
                    });
                } else {
                    let _ = self.store.update_config(|c| {
                        c.display.gamecard_title = !c.display.gamecard_title;
                    });
                }
            }
            SettingsCategory::StorageCli => {
                let kinds = self.settings_cli_tool_kinds();
                let tool_start = 2;
                let tool_end = tool_start + kinds.len();
                if idx == 0 {
                    let _ = self.store.update_config(|c| {
                        c.downloads.max_concurrent_downloads =
                            (c.downloads.max_concurrent_downloads % 4) + 1;
                    });
                } else if idx == 1 {
                    let gog_dir = self.settings_draft.gog_install_dir.clone();
                    let epic_dir = self.settings_draft.epic_install_dir.clone();
                    let _ = self.store.update_config(|c| {
                        if !gog_dir.trim().is_empty() {
                            c.gog.default_install_dir = gog_dir.into();
                        }
                        if !epic_dir.trim().is_empty() {
                            c.epic.default_install_dir = epic_dir.into();
                        }
                    });
                    self.push_toast("Saved storage paths", false, cx);
                } else if idx >= tool_start && idx < tool_end {
                    self.install_cli_tool(kinds[idx - tool_start], cx);
                } else {
                    self.clear_image_cache(cx);
                }
            }
            SettingsCategory::Compatibility => {
                if !launcher_runner::linux_compatibility_supported() {
                    return;
                }
                match idx {
                    0 => self.cycle_default_runner(cx),
                    1 => {
                        let _ = self.store.update_config(|c| {
                            c.compatibility.default_gamemode =
                                !c.compatibility.default_gamemode;
                        });
                    }
                    2 => {
                        let _ = self.store.update_config(|c| {
                            c.compatibility.default_mangohud =
                                !c.compatibility.default_mangohud;
                        });
                    }
                    3 => {
                        self.refresh_runners();
                        self.push_toast("Rescanned Proton / Wine runners", false, cx);
                    }
                    4 => self.fetch_proton_ge(cx),
                    _ => {
                        if let Some(release) = self.settings_draft.proton_releases.get(idx - 5).cloned() {
                            self.install_proton_ge(release, cx);
                        }
                    }
                }
            }
            SettingsCategory::DisplayInput => {
                let scales = UiScale::ALL.len();
                if idx == 0 {
                    let windows = cx.windows();
                    if let Some(window) = windows.first().copied() {
                        let _ = window.update(cx, |_, window, _| window.toggle_fullscreen());
                    }
                    let next = !self.store.config().display.fullscreen;
                    let _ = self.store.update_config(|c| c.display.fullscreen = next);
                } else if idx >= 1 && idx <= scales {
                    let scale = UiScale::ALL[idx - 1];
                    let _ = self.store.update_config(|c| c.display.ui_scale = scale);
                } else if idx == scales + 1 {
                    let _ = self.store.update_config(|c| {
                        c.display.glyph_style = c.display.glyph_style.next();
                    });
                } else {
                    let _ = self.store.update_config(|c| {
                        c.display.auto_sync_on_startup = !c.display.auto_sync_on_startup;
                    });
                }
            }
        }
        cx.notify();
    }

    pub fn set_filter(&mut self, filter: LibraryFilter, cx: &mut Context<Self>) {
        self.query.filter = filter;
        self.library_filter_menu_open = false;
        self.grid.selected_index = 0;
        self.refresh_filtered_games();
        cx.notify();
    }

    fn activate_library_toolbar_item(
        &mut self,
        item: LibraryToolbarItem,
        cx: &mut Context<Self>,
    ) {
        if let Some(filter) = item.filter() {
            self.set_filter(filter, cx);
            return;
        }
        match item {
            LibraryToolbarItem::Dropdown => {
                if self.library_filter_menu_open {
                    self.library_filter_menu_open = false;
                } else {
                    self.library_filter_menu_open = true;
                    self.library_filter_menu_focus = LIBRARY_DROPDOWN_FILTERS
                        .iter()
                        .position(|filter| *filter == self.query.filter)
                        .unwrap_or(0);
                }
                cx.notify();
            }
            LibraryToolbarItem::Search => {
                self.text_fields.focus(TextFieldId::LibrarySearch);
                cx.notify();
            }
            LibraryToolbarItem::Sort => self.cycle_sort(cx),
            LibraryToolbarItem::Sync => {
                if !self.syncing {
                    self.sync_all_libraries(cx);
                }
            }
            _ => {}
        }
    }

    pub fn cycle_sort(&mut self, cx: &mut Context<Self>) {
        self.query.sort = self.query.sort.next();
        self.refresh_filtered_games();
        cx.notify();
    }

    pub fn push_toast(&mut self, text: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.toast = Some(ToastMessage {
            text: text.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(4),
        });
        cx.notify();
    }

    pub fn refresh_runners(&mut self) {
        let steam = SteamAdapter::new(self.store.clone());
        self.settings_draft.discovered_runners = discover_runners(
            self.store.paths(),
            steam.locate_steam_root().as_deref(),
        );
    }

    pub fn sync_all_libraries(&mut self, cx: &mut Context<Self>) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        cx.notify();

        let store = self.store.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let outcome = rt
                .spawn(async move {
                    let steam = SteamAdapter::new(store.clone());
                    let gog = GogAdapter::new(store.clone());
                    let epic = EpicAdapter::new(store.clone());

                    let mut total = 0usize;
                    if let Ok(list) = steam.sync_library().await {
                        total += list.len();
                    }
                    if let Ok(list) = gog.sync_library().await {
                        total += list.len();
                    }
                    if let Ok(list) = epic.sync_library().await {
                        total += list.len();
                    }
                    (store, total)
                })
                .await;

            match outcome {
                Ok((store, total)) => {
                    let _ = weak.update(cx, |this, cx| {
                        this.syncing = false;
                        this.refresh_filtered_games();
                        this.push_toast(format!("Synced {total} library entries"), false, cx);
                        this.prefetch_visible_artwork(store, cx);
                    });
                }
                Err(err) => {
                    let _ = weak.update(cx, |this, cx| {
                        this.syncing = false;
                        this.push_toast(format!("Library sync failed: {err}"), true, cx);
                    });
                }
            }
        })
        .detach();
    }

    pub fn sync_storefront(&mut self, storefront: Storefront, cx: &mut Context<Self>) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        cx.notify();

        let store = self.store.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    let games = match storefront {
                        Storefront::Steam => SteamAdapter::new(store.clone()).sync_library().await?,
                        Storefront::Gog => GogAdapter::new(store.clone()).sync_library().await?,
                        Storefront::Epic => EpicAdapter::new(store.clone()).sync_library().await?,
                    };
                    anyhow::Ok((store, games.len()))
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.syncing = false;
                match res {
                    Ok(Ok((store, count))) => {
                        this.refresh_filtered_games();
                        this.push_toast(
                            format!("Synced {count} {} titles", storefront.display_name()),
                            false,
                            cx,
                        );
                        this.prefetch_visible_artwork(store, cx);
                    }
                    Ok(Err(err)) => {
                        this.push_toast(
                            format!("{} sync failed: {err}", storefront.display_name()),
                            true,
                            cx,
                        );
                    }
                    Err(err) => {
                        this.push_toast(format!("Sync task error: {err}"), true, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn prefetch_visible_artwork(&self, store: LibraryStore, cx: &mut Context<Self>) {
        let games = store.query_games(&LibraryQuery {
            filter: LibraryFilter::All,
            include_hidden: true,
            ..Default::default()
        });
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let mut updated_any = false;
            for game in games {
                if game.cover_local_path.is_none() {
                    let cover_urls: Vec<String> = match game.storefront {
                        Storefront::Steam => steam_cover_fallbacks(&game.store_app_id).to_vec(),
                        _ => game.cover_url.clone().into_iter().collect(),
                    };
                    if !cover_urls.is_empty() {
                        let s = store.clone();
                        let gid = game.id.clone();
                        let fetched = rt
                            .spawn(async move {
                                let refs: Vec<&str> = cover_urls.iter().map(|s| s.as_str()).collect();
                                s.artwork().fetch_or_get(&gid, ArtworkKind::Cover, &refs).await
                            })
                            .await
                            .ok()
                            .flatten();
                        if let Some(path) = fetched {
                            let _ = store.set_artwork_path(&game.id, ArtworkKind::Cover, path);
                            updated_any = true;
                        }
                    }
                }
                if game.hero_local_path.is_none()
                    && let Some(hero_url) = game.hero_url.clone()
                {
                    let s = store.clone();
                    let gid = game.id.clone();
                    let fetched = rt
                        .spawn(async move {
                            s.artwork()
                                .fetch_or_get(&gid, ArtworkKind::Hero, &[hero_url.as_str()])
                                .await
                        })
                        .await
                        .ok()
                        .flatten();
                    if let Some(path) = fetched {
                        let _ = store.set_artwork_path(&game.id, ArtworkKind::Hero, path);
                        updated_any = true;
                    }
                }
            }
            let auto_hidden = store
                .apply_missing_artwork_autohide()
                .unwrap_or(0);
            if updated_any || auto_hidden > 0 {
                let _ = weak.update(cx, |this, cx| {
                    this.refresh_filtered_games();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn open_game_detail(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        self.modal = ActiveModal::GameDetail(game_id.clone());
        self.modal_focus_idx = 0;
        self.text_fields.blur();

        // Trigger on-demand hero/cover fetch if missing
        if let Some(game) = self.store.get_game(&game_id) {
            let store = self.store.clone();
            let rt = self.runtime.clone();
            cx.spawn(async move |weak, cx| {
                let mut changed = false;
                if game.hero_local_path.is_none()
                    && let Some(hero_url) = game.hero_url.clone()
                {
                    let s = store.clone();
                    let gid = game.id.clone();
                    if let Ok(Some(path)) = rt
                        .spawn(async move {
                            s.artwork()
                                .fetch_or_get(&gid, ArtworkKind::Hero, &[hero_url.as_str()])
                                .await
                        })
                        .await
                    {
                        let _ = store.set_artwork_path(&game.id, ArtworkKind::Hero, path);
                        changed = true;
                    }
                }
                if changed {
                    let _ = weak.update(cx, |this, cx| {
                        this.refresh_filtered_games();
                        cx.notify();
                    });
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub fn open_per_game_settings(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        self.refresh_runners();
        let cfg = self.store.get_game_config(&game_id);
        self.per_game_draft = PerGameDraft {
            runner_id: cfg.runner_id,
            wine_prefix_path: cfg
                .wine_prefix_path
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            launch_args: cfg.launch_args,
            gamemode_enabled: cfg.gamemode_enabled,
            mangohud_enabled: cfg.mangohud_enabled,
            cloud_save_sync: cfg.cloud_save_sync,
        };
        self.modal = ActiveModal::PerGameSettings(game_id);
        self.modal_focus_idx = 0;
        self.text_fields.blur();
        cx.notify();
    }

    pub fn cycle_per_game_runner(&mut self, cx: &mut Context<Self>) {
        let runners = &self.settings_draft.discovered_runners;
        if runners.is_empty() {
            return;
        }
        let next = match self.per_game_draft.runner_id.as_deref() {
            None => Some(runners[0].id.clone()),
            Some(cur) => {
                let pos = runners.iter().position(|r| r.id == cur);
                match pos {
                    Some(i) if i + 1 < runners.len() => Some(runners[i + 1].id.clone()),
                    _ => None,
                }
            }
        };
        self.per_game_draft.runner_id = next;
        cx.notify();
    }

    pub fn cycle_default_runner(&mut self, cx: &mut Context<Self>) {
        let runners = &self.settings_draft.discovered_runners;
        if runners.is_empty() {
            return;
        }
        let cur = self.store.config().compatibility.default_runner_id;
        let next = match cur.as_deref() {
            None => Some(runners[0].id.clone()),
            Some(c) => match runners.iter().position(|r| r.id == c) {
                Some(i) if i + 1 < runners.len() => Some(runners[i + 1].id.clone()),
                _ => None,
            },
        };
        let _ = self.store.update_config(|c| {
            c.compatibility.default_runner_id = next.clone();
        });
        cx.notify();
    }

    pub fn save_per_game_settings(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        let existing = self.store.get_game_config(&game_id);
        let updated = GameLaunchConfig {
            runner_id: self.per_game_draft.runner_id.clone(),
            wine_prefix_path: if self.per_game_draft.wine_prefix_path.trim().is_empty() {
                None
            } else {
                Some(self.per_game_draft.wine_prefix_path.trim().into())
            },
            launch_args: self.per_game_draft.launch_args.clone(),
            env_vars: existing.env_vars,
            gamemode_enabled: self.per_game_draft.gamemode_enabled,
            mangohud_enabled: self.per_game_draft.mangohud_enabled,
            cloud_save_sync: self.per_game_draft.cloud_save_sync,
        };
        if let Err(err) = self.store.set_game_config(game_id.clone(), updated) {
            self.push_toast(format!("Failed to save game settings: {err}"), true, cx);
            return;
        }
        self.text_fields.blur();
        self.modal = ActiveModal::GameDetail(game_id);
        self.push_toast("Saved per-game compatibility settings", false, cx);
    }

    pub fn handle_game_primary_cta(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        let Some(game) = self.store.get_game(&game_id) else {
            return;
        };
        if self.store.playtime().is_game_running(&game_id) {
            self.push_toast(format!("{} is already running", game.title), false, cx);
            return;
        }

        match &game.install_state {
            InstallState::Installed { .. } | InstallState::UpdateAvailable { .. } => {
                self.launch_game(game_id, cx);
            }
            InstallState::Downloading { .. } | InstallState::Queued => {
                let tid = game_id.to_string();
                if game.storefront == Storefront::Steam {
                    let _ = SteamAdapter::open_steam_uri("steam://open/downloads");
                } else {
                    self.cancel_download(tid, cx);
                }
            }
            InstallState::NotInstalled => {
                self.install_game(game_id, cx);
            }
        }
    }

    pub fn launch_game(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        let Some(game) = self.store.get_game(&game_id) else {
            return;
        };
        let launch_cfg = self.store.get_game_config(&game_id);
        let store = self.store.clone();
        let rt = self.runtime.clone();
        let title = game.title.clone();

        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    let prepared = match game.storefront {
                        Storefront::Steam => {
                            SteamAdapter::new(store.clone())
                                .prepare_launch(&game, &launch_cfg)
                                .await?
                        }
                        Storefront::Gog => {
                            GogAdapter::new(store.clone())
                                .prepare_launch(&game, &launch_cfg)
                                .await?
                        }
                        Storefront::Epic => {
                            EpicAdapter::new(store.clone())
                                .prepare_launch(&game, &launch_cfg)
                                .await?
                        }
                    };
                    launch_prepared_game(store, game, prepared, launch_cfg).await
                })
                .await;

            let _ = weak.update(cx, |this, cx| match res {
                Ok(Ok(())) => {
                    this.push_toast(format!("Launching {title}..."), false, cx);
                }
                Ok(Err(err)) => {
                    this.push_toast(format!("Launch failed: {err}"), true, cx);
                }
                Err(err) => {
                    this.push_toast(format!("Launch task error: {err}"), true, cx);
                }
            });
        })
        .detach();
    }

    pub fn install_game(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        let Some(game) = self.store.get_game(&game_id) else {
            return;
        };
        if game.storefront == Storefront::Steam {
            let store = self.store.clone();
            let rt = self.runtime.clone();
            let title = game.title.clone();
            cx.spawn(async move |weak, cx| {
                let res = rt
                    .spawn(async move {
                        SteamAdapter::new(store)
                            .install(&game, Default::default())
                            .await
                    })
                    .await;
                let _ = weak.update(cx, |this, cx| match res {
                    Ok(Ok(())) => {
                        this.push_toast(format!("Triggered Steam install for {title}"), false, cx);
                    }
                    Ok(Err(err)) => {
                        this.push_toast(format!("Steam install failed: {err}"), true, cx);
                    }
                    Err(err) => {
                        this.push_toast(format!("Task failed: {err}"), true, cx);
                    }
                });
            })
            .detach();
            return;
        }

        let _guard = self.runtime.enter();
        match self.downloads.enqueue(&game, None) {
            Ok(_) => {
                self.refresh_filtered_games();
                self.push_toast(format!("Queued download: {}", game.title), false, cx);
            }
            Err(err) => {
                self.push_toast(format!("Failed to queue download: {err}"), true, cx);
            }
        }
    }

    pub fn uninstall_game(&mut self, game_id: GameId, cx: &mut Context<Self>) {
        let Some(game) = self.store.get_game(&game_id) else {
            return;
        };
        let store = self.store.clone();
        let rt = self.runtime.clone();
        let title = game.title.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    match game.storefront {
                        Storefront::Steam => SteamAdapter::new(store).uninstall(&game).await,
                        Storefront::Gog => GogAdapter::new(store).uninstall(&game).await,
                        Storefront::Epic => EpicAdapter::new(store).uninstall(&game).await,
                    }
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.refresh_filtered_games();
                match res {
                    Ok(Ok(())) => {
                        this.modal = ActiveModal::None;
                        this.push_toast(format!("Uninstalled {title}"), false, cx);
                    }
                    Ok(Err(err)) => this.push_toast(format!("Uninstall failed: {err}"), true, cx),
                    Err(err) => this.push_toast(format!("Uninstall task error: {err}"), true, cx),
                }
            });
        })
        .detach();
    }

    pub fn pause_download(&mut self, task_id: String, cx: &mut Context<Self>) {
        let dm = self.downloads.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let _ = rt.spawn(async move { dm.pause(&task_id).await }).await;
            let _ = weak.update(cx, |this, cx| {
                this.refresh_filtered_games();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn resume_download(&mut self, task_id: String, cx: &mut Context<Self>) {
        let dm = self.downloads.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let _ = rt.spawn(async move { dm.resume(&task_id).await }).await;
            let _ = weak.update(cx, |this, cx| {
                this.refresh_filtered_games();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_download(&mut self, task_id: String, cx: &mut Context<Self>) {
        let dm = self.downloads.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let _ = rt.spawn(async move { dm.cancel(&task_id).await }).await;
            let _ = weak.update(cx, |this, cx| {
                this.refresh_filtered_games();
                this.push_toast("Download cancelled", false, cx);
            });
        })
        .detach();
    }

    pub fn toggle_favorite_game(&mut self, game_id: &GameId, cx: &mut Context<Self>) {
        if let Ok(Some(fav)) = self.store.toggle_favorite(game_id) {
            self.refresh_filtered_games();
            self.push_toast(
                if fav {
                    "Added to Favorites"
                } else {
                    "Removed from Favorites"
                },
                false,
                cx,
            );
        }
    }

    pub fn clear_image_cache(&mut self, cx: &mut Context<Self>) {
        match self.store.clear_artwork_cache() {
            Ok(count) => {
                self.refresh_filtered_games();
                self.push_toast(
                    format!("Cleared {count} cached images; re-downloading..."),
                    false,
                    cx,
                );
                self.prefetch_visible_artwork(self.store.clone(), cx);
            }
            Err(err) => {
                self.push_toast(format!("Failed to clear image cache: {err}"), true, cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_hidden_game(&mut self, game_id: &GameId, cx: &mut Context<Self>) {
        if let Ok(Some(hidden)) = self.store.toggle_hidden(game_id) {
            self.refresh_filtered_games();
            self.modal = ActiveModal::None;
            self.push_toast(
                if hidden { "Game hidden" } else { "Game unhidden" },
                false,
                cx,
            );
            cx.notify();
        }
    }

    pub fn remove_game_entry(&mut self, game_id: &GameId, cx: &mut Context<Self>) {
        let title = self
            .store
            .get_game(game_id)
            .map(|game| game.title)
            .unwrap_or_else(|| game_id.to_string());
        match self.store.remove_game(game_id) {
            Ok(true) => {
                self.modal = ActiveModal::None;
                self.refresh_filtered_games();
                self.push_toast(format!("Removed {title} from library"), false, cx);
            }
            Ok(false) => {
                self.push_toast("Game entry not found", true, cx);
            }
            Err(err) => {
                self.push_toast(format!("Failed to remove game entry: {err}"), true, cx);
            }
        }
    }

    pub fn save_steam_settings_and_sync(&mut self, cx: &mut Context<Self>) {
        let steam_path = self.settings_draft.steam_path.trim().to_string();
        let _ = self.store.update_config(|c| {
            c.steam.custom_steam_path = if steam_path.is_empty() {
                None
            } else {
                Some(steam_path.into())
            };
        });
        self.text_fields.blur();
        self.sync_storefront(Storefront::Steam, cx);
    }

    pub fn open_browser_auth_prompt(&mut self, storefront: Storefront, cx: &mut Context<Self>) {
        let url = match storefront {
            Storefront::Gog => launcher_stores::gog::GOG_OAUTH_URL,
            Storefront::Epic => launcher_stores::epic::EPIC_OAUTH_URL,
            Storefront::Steam => return,
        };
        cx.open_url(url);
        self.settings_draft.auth_code_input.clear();
        self.modal = ActiveModal::AuthPrompt(storefront);
        self.text_fields.focus(TextFieldId::AuthCode);
        cx.notify();
    }

    pub fn start_embedded_gog_login(&mut self, cx: &mut Context<Self>) {
        self.modal = ActiveModal::None;
        self.text_fields.blur();
        self.push_toast("Opening GOG sign-in window...", false, cx);

        let store = self.store.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    let code = launcher_stores::gog::login_via_embedded_window().await?;
                    GogAdapter::new(store).authenticate_with_code(&code).await
                })
                .await;

            let _ = weak.update(cx, |this, cx| match res {
                Ok(Ok(acc)) => {
                    this.push_toast(
                        format!(
                            "Signed in to GOG ({})",
                            acc.username.as_deref().unwrap_or("authenticated")
                        ),
                        false,
                        cx,
                    );
                    this.sync_storefront(Storefront::Gog, cx);
                }
                Ok(Err(err)) => {
                    this.push_toast(
                        format!("Embedded GOG sign-in failed: {err}. Opening browser sign-in..."),
                        true,
                        cx,
                    );
                    this.open_browser_auth_prompt(Storefront::Gog, cx);
                }
                Err(err) => {
                    this.push_toast(
                        format!("GOG sign-in task error: {err}. Opening browser sign-in..."),
                        true,
                        cx,
                    );
                    this.open_browser_auth_prompt(Storefront::Gog, cx);
                }
            });
        })
        .detach();
    }

    pub fn start_embedded_epic_login(&mut self, cx: &mut Context<Self>) {
        self.modal = ActiveModal::None;
        self.text_fields.blur();
        self.push_toast("Opening Epic Games sign-in window...", false, cx);

        let store = self.store.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    let code = launcher_stores::epic::login_via_embedded_window().await?;
                    EpicAdapter::new(store).authenticate_with_code(&code).await
                })
                .await;

            let _ = weak.update(cx, |this, cx| match res {
                Ok(Ok(acc)) => {
                    this.push_toast(
                        format!(
                            "Signed in to Epic Games ({})",
                            acc.username.as_deref().unwrap_or("authenticated")
                        ),
                        false,
                        cx,
                    );
                    this.sync_storefront(Storefront::Epic, cx);
                }
                Ok(Err(err)) => {
                    this.push_toast(
                        format!("Embedded Epic sign-in failed: {err}. Opening browser sign-in..."),
                        true,
                        cx,
                    );
                    this.open_browser_auth_prompt(Storefront::Epic, cx);
                }
                Err(err) => {
                    this.push_toast(
                        format!("Epic sign-in task error: {err}. Opening browser sign-in..."),
                        true,
                        cx,
                    );
                    this.open_browser_auth_prompt(Storefront::Epic, cx);
                }
            });
        })
        .detach();
    }

    pub fn submit_auth_code(&mut self, storefront: Storefront, cx: &mut Context<Self>) {
        let code = self.settings_draft.auth_code_input.trim().to_string();
        if code.is_empty() {
            self.push_toast("Authorization code cannot be empty", true, cx);
            return;
        }
        let store = self.store.clone();
        let rt = self.runtime.clone();
        self.modal = ActiveModal::None;
        self.text_fields.blur();
        self.push_toast(
            format!("Authenticating {}...", storefront.display_name()),
            false,
            cx,
        );

        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    match storefront {
                        Storefront::Gog => {
                            GogAdapter::new(store).authenticate_with_code(&code).await
                        }
                        Storefront::Epic => {
                            EpicAdapter::new(store).authenticate_with_code(&code).await
                        }
                        Storefront::Steam => anyhow::bail!("Steam does not support sign-in codes"),
                    }
                })
                .await;

            let _ = weak.update(cx, |this, cx| match res {
                Ok(Ok(acc)) => {
                    this.push_toast(
                        format!(
                            "Signed in to {} ({})",
                            storefront.display_name(),
                            acc.username.as_deref().unwrap_or("authenticated")
                        ),
                        false,
                        cx,
                    );
                    this.sync_storefront(storefront, cx);
                }
                Ok(Err(err)) => {
                    this.push_toast(format!("Auth failed: {err}"), true, cx);
                }
                Err(err) => {
                    this.push_toast(format!("Auth task error: {err}"), true, cx);
                }
            });
        })
        .detach();
    }

    pub fn sign_out_epic(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let _ = rt
                .spawn(async move { EpicAdapter::new(store).sign_out().await })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.push_toast("Signed out of Epic Games", false, cx);
            });
        })
        .detach();
    }

    pub fn refresh_cli_tool_statuses(&mut self, cx: &mut Context<Self>) {
        if self.settings_draft.cli_tools_loading {
            return;
        }
        self.settings_draft.cli_tools_loading = true;
        cx.notify();

        let paths = self.store.paths().clone();
        let cfg = self.store.config();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let statuses = rt
                .spawn_blocking(move || {
                    available_cli_tool_kinds()
                        .into_iter()
                        .map(|kind| detect_tool(kind, &paths, &cfg))
                        .collect::<Vec<_>>()
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.settings_draft.cli_tools_loading = false;
                if let Ok(list) = statuses {
                    this.settings_draft.cli_tool_statuses = Some(list);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn finish_onboarding(&mut self, message: Option<&str>, cx: &mut Context<Self>) {
        let _ = self
            .store
            .update_config(|c| c.onboarding_completed = true);
        self.modal = ActiveModal::None;
        if let Some(message) = message {
            self.push_toast(message, false, cx);
        }
        cx.notify();
    }

    pub fn install_missing_dependencies(&mut self, cx: &mut Context<Self>) {
        if self.settings_draft.installing_tool.is_some() {
            return;
        }
        self.settings_draft.installing_tool = Some("Dependencies".to_string());
        cx.notify();

        let paths = self.store.paths().clone();
        let cfg = self.store.config();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move {
                    let mut installed = Vec::new();
                    let mut failures = Vec::new();
                    for kind in available_cli_tool_kinds() {
                        if detect_tool(kind, &paths, &cfg).path.is_some() {
                            continue;
                        }
                        match install_tool_from_github(kind, &paths).await {
                            Ok(_) => installed.push(kind.display_name().to_string()),
                            Err(err) => {
                                failures.push(format!("{}: {err}", kind.display_name()))
                            }
                        }
                    }
                    (installed, failures)
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.settings_draft.installing_tool = None;
                this.refresh_cli_tool_statuses(cx);
                match res {
                    Ok((installed, failures)) if failures.is_empty() => {
                        let message = if installed.is_empty() {
                            "All dependencies are already installed".to_string()
                        } else {
                            format!("Installed dependencies: {}", installed.join(", "))
                        };
                        this.finish_onboarding(Some(&message), cx);
                    }
                    Ok((_, failures)) => {
                        this.push_toast(
                            format!("Dependency install failed: {}", failures.join("; ")),
                            true,
                            cx,
                        );
                    }
                    Err(err) => {
                        this.push_toast(format!("Dependency install error: {err}"), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_cli_tool(&mut self, kind: CliToolKind, cx: &mut Context<Self>) {
        if kind == CliToolKind::UmuRun && !launcher_runner::linux_compatibility_supported() {
            self.push_toast("umu-run is only available on Linux", true, cx);
            return;
        }
        self.settings_draft.installing_tool = Some(kind.display_name().to_string());
        cx.notify();

        let paths = self.store.paths().clone();
        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt
                .spawn(async move { install_tool_from_github(kind, &paths).await })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.settings_draft.installing_tool = None;
                match res {
                    Ok(Ok(path)) => {
                        this.push_toast(
                            format!("Installed {} to {}", kind.display_name(), path.display()),
                            false,
                            cx,
                        );
                        this.refresh_cli_tool_statuses(cx);
                    }
                    Ok(Err(err)) => {
                        this.push_toast(format!("Tool install failed: {err}"), true, cx);
                    }
                    Err(err) => {
                        this.push_toast(format!("Tool install error: {err}"), true, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn fetch_proton_ge(&mut self, cx: &mut Context<Self>) {
        if !launcher_runner::linux_compatibility_supported() {
            self.push_toast("Proton-GE is only available on Linux", true, cx);
            return;
        }
        self.settings_draft.proton_loading = true;
        cx.notify();

        let rt = self.runtime.clone();
        cx.spawn(async move |weak, cx| {
            let res = rt.spawn(async move { fetch_proton_ge_releases().await }).await;
            let _ = weak.update(cx, |this, cx| {
                this.settings_draft.proton_loading = false;
                match res {
                    Ok(Ok(list)) => {
                        this.settings_draft.proton_releases = list;
                        this.push_toast("Fetched Proton-GE releases", false, cx);
                    }
                    Ok(Err(err)) => {
                        this.push_toast(format!("Proton-GE fetch failed: {err}"), true, cx);
                    }
                    Err(err) => {
                        this.push_toast(format!("Proton-GE fetch error: {err}"), true, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn install_proton_ge(&mut self, release: ProtonGeRelease, cx: &mut Context<Self>) {
        if !launcher_runner::linux_compatibility_supported() {
            self.push_toast("Proton-GE is only available on Linux", true, cx);
            return;
        }
        let dest_dir = self.store.paths().runners_dir.clone();
        let rt = self.runtime.clone();
        let tag = release.tag_name.clone();
        if self.settings_draft.proton_install.is_some() {
            self.push_toast("A Proton-GE install is already in progress", true, cx);
            return;
        }
        self.settings_draft.proton_install = Some(ProtonInstallProgress {
            tag_name: tag.clone(),
            downloaded_bytes: 0,
            total_bytes: release.size_bytes,
            extracting: false,
        });
        self.push_toast(format!("Downloading {tag}..."), false, cx);

        cx.spawn(async move |weak, cx| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64, bool)>();
            let mut handle = rt.spawn(async move {
                install_proton_ge_release_with_progress(
                    &release,
                    &dest_dir,
                    move |downloaded, total, extracting| {
                        let _ = tx.send((downloaded, total, extracting));
                    },
                )
                .await
            });
            let res = loop {
                tokio::select! {
                    joined = &mut handle => break joined,
                    msg = rx.recv() => {
                        match msg {
                            Some((downloaded, total, extracting)) => {
                                let tag = tag.clone();
                                let _ = weak.update(cx, |this, cx| {
                                    if let Some(progress) = this.settings_draft.proton_install.as_mut()
                                        && progress.tag_name == tag
                                    {
                                        progress.downloaded_bytes = downloaded;
                                        if total > 0 {
                                            progress.total_bytes = total;
                                        }
                                        progress.extracting = extracting;
                                    }
                                    cx.notify();
                                });
                            }
                            None => break handle.await,
                        }
                    }
                }
            };
            let _ = weak.update(cx, |this, cx| {
                this.settings_draft.proton_install = None;
                match res {
                    Ok(Ok(path)) => {
                        this.refresh_runners();
                        this.push_toast(
                            format!("Installed {tag} to {}", path.display()),
                            false,
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.push_toast(format!("Proton-GE install failed: {err}"), true, cx)
                    }
                    Err(err) => {
                        this.push_toast(format!("Proton-GE task error: {err}"), true, cx)
                    }
                }
            });
        })
        .detach();
    }

    pub fn activate_shutdown_option(&mut self, opt: ShutdownOption, cx: &mut Context<Self>) {
        let Some(action) = opt.to_power_action() else {
            self.modal = ActiveModal::None;
            cx.notify();
            return;
        };

        let guard_needed = action.requires_safety_guard()
            && (self.store.playtime().is_any_running()
                || self.store.has_active_non_steam_download());
        if guard_needed {
            self.modal = ActiveModal::ShutdownConfirm(action);
            self.modal_focus_idx = 0;
            cx.notify();
            return;
        }

        self.run_power_action(action, cx);
    }

    pub fn run_power_action(&mut self, action: PowerAction, cx: &mut Context<Self>) {
        if action == PowerAction::ExitToDesktop {
            info!("Exiting Kova Launcher cleanly");
            cx.quit();
            return;
        }
        let power = self.power.clone();
        let rt = self.runtime.clone();
        self.modal = ActiveModal::None;
        cx.spawn(async move |weak, cx| {
            let res = rt.spawn(async move { power.execute(action).await }).await;
            if let Ok(Err(err)) = res {
                let _ = weak.update(cx, |this, cx| {
                    this.push_toast(format!("{} failed: {err}", action.label()), true, cx);
                });
            }
        })
        .detach();
    }

    pub fn handle_nav_action(&mut self, action: NavAction, cx: &mut Context<Self>) {
        if action == NavAction::QuickPower {
            if matches!(self.modal, ActiveModal::Onboarding) {
                return;
            }
            self.modal = if matches!(self.modal, ActiveModal::ShutdownMenu) {
                ActiveModal::None
            } else {
                self.modal_focus_idx = 0;
                ActiveModal::ShutdownMenu
            };
            cx.notify();
            return;
        }

        match self.modal.clone() {
            ActiveModal::Onboarding => {
                match action {
                    NavAction::Confirm => {
                        if self.settings_draft.installing_tool.is_some() {
                            return;
                        }
                        let all_installed = self
                            .settings_draft
                            .cli_tool_statuses
                            .as_ref()
                            .map(|statuses| statuses.iter().all(|s| s.path.is_some()))
                            .unwrap_or(false);
                        if all_installed {
                            self.finish_onboarding(
                                Some("You can change dependencies later in Settings → Storage & CLI Tools"),
                                cx,
                            );
                        } else {
                            self.install_missing_dependencies(cx);
                        }
                    }
                    NavAction::Back => self.finish_onboarding(
                        Some("You can install dependencies later in Settings → Storage & CLI Tools"),
                        cx,
                    ),
                    _ => {}
                }
                cx.notify();
                return;
            }
            ActiveModal::ShutdownMenu => {
                match action {
                    NavAction::Up | NavAction::Left => {
                        self.modal_focus_idx = self.modal_focus_idx.saturating_sub(1);
                    }
                    NavAction::Down | NavAction::Right => {
                        self.modal_focus_idx =
                            (self.modal_focus_idx + 1).min(ShutdownOption::ALL.len() - 1);
                    }
                    NavAction::Confirm => {
                        let opt = ShutdownOption::ALL[self.modal_focus_idx];
                        self.activate_shutdown_option(opt, cx);
                        return;
                    }
                    NavAction::Back => {
                        self.modal = ActiveModal::None;
                    }
                    _ => {}
                }
                cx.notify();
                return;
            }
            ActiveModal::ShutdownConfirm(power_action) => {
                match action {
                    NavAction::Left => self.modal_focus_idx = 0,
                    NavAction::Right => self.modal_focus_idx = 1,
                    NavAction::Confirm => {
                        if self.modal_focus_idx == 1 {
                            self.run_power_action(power_action, cx);
                        } else {
                            self.modal = ActiveModal::ShutdownMenu;
                            self.modal_focus_idx = 0;
                        }
                        return;
                    }
                    NavAction::Back => {
                        self.modal = ActiveModal::ShutdownMenu;
                        self.modal_focus_idx = 0;
                    }
                    _ => {}
                }
                cx.notify();
                return;
            }
            ActiveModal::GameDetail(gid) => {
                let max_idx = if self
                    .store
                    .get_game(&gid)
                    .map(|g| g.install_state.is_installed())
                    .unwrap_or(false)
                {
                    4
                } else {
                    3
                };
                match action {
                    NavAction::Left => {
                        self.modal_focus_idx = self.modal_focus_idx.saturating_sub(1);
                    }
                    NavAction::Right => {
                        self.modal_focus_idx = (self.modal_focus_idx + 1).min(max_idx);
                    }
                    NavAction::Confirm => {
                        match self.modal_focus_idx {
                            0 => self.handle_game_primary_cta(gid, cx),
                            1 => self.toggle_favorite_game(&gid, cx),
                            2 => self.toggle_hidden_game(&gid, cx),
                            3 => self.open_per_game_settings(gid, cx),
                            4 => self.uninstall_game(gid, cx),
                            _ => {}
                        }
                        return;
                    }
                    NavAction::Back => {
                        self.modal = ActiveModal::None;
                    }
                    _ => {}
                }
                cx.notify();
                return;
            }
            ActiveModal::PerGameSettings(gid) => {
                let linux_compat = launcher_runner::linux_compatibility_supported();
                let max_idx = if linux_compat { 4 } else { 1 };
                match action {
                    NavAction::Up => {
                        self.modal_focus_idx = self.modal_focus_idx.saturating_sub(1);
                        cx.notify();
                    }
                    NavAction::Down => {
                        self.modal_focus_idx = (self.modal_focus_idx + 1).min(max_idx);
                        cx.notify();
                    }
                    NavAction::Confirm => {
                        if !linux_compat {
                            if self.modal_focus_idx == 0 {
                                self.save_per_game_settings(gid, cx);
                            } else {
                                self.text_fields.blur();
                                self.modal = ActiveModal::GameDetail(gid);
                                cx.notify();
                            }
                            return;
                        }
                        match self.modal_focus_idx {
                            0 => self.cycle_per_game_runner(cx),
                            1 => {
                                self.per_game_draft.gamemode_enabled =
                                    !self.per_game_draft.gamemode_enabled;
                                cx.notify();
                            }
                            2 => {
                                self.per_game_draft.mangohud_enabled =
                                    !self.per_game_draft.mangohud_enabled;
                                cx.notify();
                            }
                            3 => self.save_per_game_settings(gid, cx),
                            _ => {
                                self.text_fields.blur();
                                self.modal = ActiveModal::GameDetail(gid);
                                cx.notify();
                            }
                        }
                    }
                    NavAction::Back => {
                        self.text_fields.blur();
                        self.modal = ActiveModal::GameDetail(gid);
                        cx.notify();
                    }
                    _ => {}
                }
                return;
            }
            ActiveModal::AuthPrompt(_) => {
                if action == NavAction::Back {
                    self.text_fields.blur();
                    self.modal = ActiveModal::None;
                    cx.notify();
                }
                return;
            }
            ActiveModal::None => {}
        }

        if self.active_tab == AppTab::Library && action == NavAction::Back {
            if self.library_filter_menu_open {
                self.library_filter_menu_open = false;
                cx.notify();
                return;
            }
            if self.library_toolbar_focus.is_some() {
                self.library_toolbar_focus = None;
                cx.notify();
                return;
            }
        }
        if self.active_tab == AppTab::Settings
            && action == NavAction::Back
            && self.settings_draft.panel_focus.is_some()
        {
            self.settings_draft.panel_focus = None;
            cx.notify();
            return;
        }

        // Top-level screen navigation
        if action == NavAction::Back
            && (self.active_tab != AppTab::Library || self.query.search.is_empty())
        {
            self.modal = ActiveModal::ShutdownMenu;
            self.modal_focus_idx = 0;
            cx.notify();
            return;
        }
        match action {
            NavAction::PrevTab => {
                self.active_tab = self.active_tab.prev();
                self.settings_draft.panel_focus = None;
                cx.notify();
            }
            NavAction::NextTab => {
                self.active_tab = self.active_tab.next();
                self.settings_draft.panel_focus = None;
                cx.notify();
            }
            _ => match self.active_tab {
                AppTab::Library => {
                    if self.library_filter_menu_open {
                        match action {
                            NavAction::Up => {
                                self.library_filter_menu_focus =
                                    self.library_filter_menu_focus.saturating_sub(1);
                                cx.notify();
                            }
                            NavAction::Down => {
                                self.library_filter_menu_focus = (self.library_filter_menu_focus
                                    + 1)
                                .min(LIBRARY_DROPDOWN_FILTERS.len() - 1);
                                cx.notify();
                            }
                            NavAction::Confirm => {
                                let filter =
                                    LIBRARY_DROPDOWN_FILTERS[self.library_filter_menu_focus];
                                self.set_filter(filter, cx);
                            }
                            NavAction::Back => {
                                self.library_filter_menu_open = false;
                                cx.notify();
                            }
                            _ => {}
                        }
                        return;
                    }

                    if let Some(item) = self.library_toolbar_focus {
                        match action {
                            NavAction::Left => {
                                self.library_toolbar_focus = Some(item.prev());
                                cx.notify();
                            }
                            NavAction::Right => {
                                self.library_toolbar_focus = Some(item.next());
                                cx.notify();
                            }
                            NavAction::Down => {
                                if !self.filtered_games.is_empty() {
                                    self.text_fields.blur();
                                    self.library_toolbar_focus = None;
                                    cx.notify();
                                }
                            }
                            NavAction::Confirm => {
                                self.activate_library_toolbar_item(item, cx);
                            }
                            NavAction::Search => {
                                self.library_toolbar_focus =
                                    Some(LibraryToolbarItem::Search);
                                self.text_fields.focus(TextFieldId::LibrarySearch);
                                cx.notify();
                            }
                            NavAction::Back => {
                                self.text_fields.blur();
                                self.library_toolbar_focus = None;
                                cx.notify();
                            }
                            _ => {}
                        }
                        return;
                    }

                    match action {
                        NavAction::Up
                            if self.nav_focus_active()
                                && (self.grid.selected().is_none()
                                    || self.grid.row_col().0 == 0) =>
                        {
                            let focus = if self.grid.selected().is_none() {
                                LibraryToolbarItem::from_filter(self.query.filter)
                            } else {
                                let (_, col) = self.grid.row_col();
                                let columns = self.grid.columns.min(self.grid.total_items).max(1);
                                LibraryToolbarItem::from_column(col, columns)
                            };
                            self.library_toolbar_focus = Some(focus);
                            cx.notify();
                        }
                        NavAction::Up
                        | NavAction::Down
                        | NavAction::Left
                        | NavAction::Right => {
                            if let Some(next_idx) = self.grid.move_by(action) {
                                let (row, _) = self.grid.row_col();
                                self.library_scroll.scroll_to_item(row);
                                let _ = next_idx;
                            }
                            cx.notify();
                        }
                        NavAction::Confirm => {
                            if let Some(idx) = self.grid.selected()
                                && let Some(game) = self.filtered_games.get(idx).cloned()
                            {
                                self.open_game_detail(game.id, cx);
                            }
                        }
                        NavAction::ContextMenu => {
                            if let Some(idx) = self.grid.selected()
                                && let Some(game) = self.filtered_games.get(idx)
                            {
                                let id = game.id.clone();
                                self.toggle_favorite_game(&id, cx);
                            }
                        }
                        NavAction::Search => {
                            self.library_toolbar_focus =
                                Some(LibraryToolbarItem::Search);
                            self.text_fields.focus(TextFieldId::LibrarySearch);
                            cx.notify();
                        }
                        NavAction::Back => {
                            if !self.query.search.is_empty() {
                                self.query.search.clear();
                                self.refresh_filtered_games();
                                cx.notify();
                            }
                        }
                        _ => {}
                    }
                }
                AppTab::Downloads => {
                    let actions = self.download_actions();
                    let count = actions.len();
                    match action {
                        NavAction::Up | NavAction::Left => {
                            self.downloads_focus_idx = self.downloads_focus_idx.saturating_sub(1);
                            cx.notify();
                        }
                        NavAction::Down | NavAction::Right => {
                            if count > 0 {
                                self.downloads_focus_idx =
                                    (self.downloads_focus_idx + 1).min(count - 1);
                            }
                            cx.notify();
                        }
                        NavAction::Confirm => {
                            if let Some(selected) = actions.into_iter().nth(self.downloads_focus_idx)
                            {
                                self.activate_download_action(selected, cx);
                                let remaining = self.download_actions().len();
                                if remaining > 0 {
                                    self.downloads_focus_idx =
                                        self.downloads_focus_idx.min(remaining - 1);
                                } else {
                                    self.downloads_focus_idx = 0;
                                }
                                cx.notify();
                            }
                        }
                        _ => {}
                    }
                }
                AppTab::Settings => {
                    let count = self.settings_panel_item_count();
                    if let Some(idx) = self.settings_draft.panel_focus {
                        match action {
                            NavAction::Up => {
                                self.settings_draft.panel_focus =
                                    Some(idx.saturating_sub(1));
                                cx.notify();
                            }
                            NavAction::Down | NavAction::Right => {
                                if count > 0 {
                                    self.settings_draft.panel_focus =
                                        Some((idx + 1).min(count - 1));
                                    cx.notify();
                                }
                            }
                            NavAction::Left | NavAction::Back => {
                                self.settings_draft.panel_focus = None;
                                cx.notify();
                            }
                            NavAction::Confirm => {
                                self.activate_settings_panel_item(idx, cx);
                                cx.notify();
                            }
                            _ => {}
                        }
                        return;
                    }

                    let categories = SettingsCategory::available();
                    if categories.is_empty() {
                        return;
                    }
                    let current = categories
                        .iter()
                        .position(|category| *category == self.settings_category)
                        .unwrap_or(0);
                    match action {
                        NavAction::Up => {
                            let idx = current.saturating_sub(1);
                            self.settings_cat_focus = idx;
                            self.settings_category = categories[idx];
                            self.settings_draft.panel_focus = None;
                            cx.notify();
                        }
                        NavAction::Down => {
                            let idx = (current + 1).min(categories.len() - 1);
                            self.settings_cat_focus = idx;
                            self.settings_category = categories[idx];
                            self.settings_draft.panel_focus = None;
                            cx.notify();
                        }
                        NavAction::Right | NavAction::Confirm => {
                            if self.nav_focus_active() && count > 0 {
                                self.settings_draft.panel_focus = Some(0);
                                cx.notify();
                            }
                        }
                        _ => {}
                    }
                }
            },
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.input_mode = InputMode::Pointer;
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;

        // Global fullscreen toggle (F11 or Alt+Enter)
        if key.eq_ignore_ascii_case("f11")
            || (mods.alt && key.eq_ignore_ascii_case("enter"))
        {
            window.toggle_fullscreen();
            let next = !self.store.config().display.fullscreen;
            let _ = self.store.update_config(|c| c.display.fullscreen = next);
            cx.notify();
            return;
        }

        if matches!(self.modal, ActiveModal::Onboarding) {
            match key {
                "enter" => self.handle_nav_action(NavAction::Confirm, cx),
                "escape" => self.handle_nav_action(NavAction::Back, cx),
                _ => {}
            }
            return;
        }

        // Ctrl+F focuses library search
        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("f") {
            self.active_tab = AppTab::Library;
            self.modal = ActiveModal::None;
            self.text_fields.focus(TextFieldId::LibrarySearch);
            cx.notify();
            return;
        }

        // Active text field editing
        if let Some(active_field) = self.text_fields.active_field {
            if key == "escape" {
                self.text_fields.blur();
                cx.notify();
                return;
            }
            if key == "enter" {
                match active_field {
                    TextFieldId::AuthCode => {
                        if let ActiveModal::AuthPrompt(sf) = self.modal {
                            self.submit_auth_code(sf, cx);
                        }
                    }
                    _ => {
                        self.text_fields.blur();
                        cx.notify();
                    }
                }
                return;
            }

            let clip = cx.read_from_clipboard().and_then(|item| item.text());
            let target: &mut String = match active_field {
                TextFieldId::LibrarySearch => &mut self.query.search,
                TextFieldId::SteamPath => &mut self.settings_draft.steam_path,
                TextFieldId::GogInstallDir => &mut self.settings_draft.gog_install_dir,
                TextFieldId::EpicInstallDir => &mut self.settings_draft.epic_install_dir,
                TextFieldId::AuthCode => &mut self.settings_draft.auth_code_input,
                TextFieldId::GameLaunchArgs => &mut self.per_game_draft.launch_args,
                TextFieldId::GameWinePrefix => &mut self.per_game_draft.wine_prefix_path,
            };

            if handle_text_key_event(target, event, clip) {
                if active_field == TextFieldId::LibrarySearch {
                    self.grid.selected_index = 0;
                    self.refresh_filtered_games();
                }
                cx.notify();
                return;
            }
        }

        // Map keyboard shortcuts to NavAction
        let mapped = match key {
            "up" => Some(NavAction::Up),
            "down" => Some(NavAction::Down),
            "left" => Some(NavAction::Left),
            "right" => Some(NavAction::Right),
            "enter" => Some(NavAction::Confirm),
            "escape" => Some(NavAction::Back),
            "tab" if mods.shift => Some(NavAction::PrevTab),
            "tab" => Some(NavAction::NextTab),
            _ => None,
        };

        if let Some(action) = mapped {
            self.keyboard_nav = true;
            self.handle_nav_action(action, cx);
        }
    }

    fn render_top_bar(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        compact: bool,
        tiny: bool,
        fullscreen: bool,
    ) -> AnyElement {
        let show_window_controls = cfg!(target_os = "windows") && !fullscreen;
        let active_downloads = self.store.active_download_count();
        let mut tabs_row = div().flex().flex_row().items_center().gap(theme.s(8.0));

        for tab in AppTab::ALL {
            let selected = self.active_tab == tab;
            let label = if tab == AppTab::Downloads && active_downloads > 0 {
                format!("{} ({active_downloads})", tab.label())
            } else {
                tab.label().to_string()
            };

            tabs_row = tabs_row.child(
                div()
                    .id(SharedString::from(format!("top-tab-{}", tab.label())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(if tiny { theme.s(0.0) } else { theme.s(8.0) })
                    .px(if compact { theme.s(11.0) } else { theme.s(18.0) })
                    .py(if compact { theme.s(7.0) } else { theme.s(9.0) })
                    .rounded(px(9999.0))
                    .cursor_pointer()
                    .bg(if selected {
                        theme.accent_blue
                    } else {
                        theme.bg_button
                    })
                    .border(px(1.6))
                    .border_color(if selected {
                        theme.accent_blue
                    } else {
                        theme.border_subtle
                    })
                    .text_size(theme.s(14.0))
                    .font_weight(if selected {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if selected {
                        gpui::rgb(0xffffff).into()
                    } else {
                        theme.text_secondary
                    })
                    .hover(|s| {
                        s.bg(if selected {
                            theme.accent_blue
                        } else {
                            theme.bg_button_hover
                        })
                        .text_color(theme.text_primary)
                    })
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.active_tab = tab;
                        this.modal = ActiveModal::None;
                        this.library_filter_menu_open = false;
                        this.text_fields.blur();
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path(tab.icon_path())
                            .size(theme.s(17.0))
                            .text_color(if selected {
                                gpui::rgb(0xffffff).into()
                            } else {
                                theme.text_secondary
                            })
                    )
                    .when(!tiny, |el| el.child(label)),
            );
        }

        let ctrl_label = if self.controller_status.connected_count > 0 {
            format!(
                "{} Controller",
                self.controller_status.connected_count
            )
        } else {
            "KB / Mouse".to_string()
        };

        let status_right = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(if compact { theme.s(8.0) } else { theme.s(14.0) })
            .when(self.syncing && !compact, |el| {
                el.child(
                    div()
                        .px(theme.s(10.0))
                        .py(theme.s(4.0))
                        .rounded(theme.s(6.0))
                        .bg(theme.accent_blue_soft)
                        .text_size(theme.s(12.0))
                        .text_color(theme.accent_blue)
                        .child("Syncing..."),
                )
            })
            .when(!compact, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme.s(6.0))
                        .px(theme.s(10.0))
                        .py(theme.s(6.0))
                        .rounded(theme.s(8.0))
                        .bg(theme.bg_elevated)
                        .child(
                            svg()
                                .flex_shrink_0()
                                .path(if self.input_mode == InputMode::Controller {
                                    "gamepad.svg"
                                } else {
                                    "keyboard-mouse.svg"
                                })
                                .size(theme.s(16.0))
                                .text_color(theme.text_secondary)
                        )
                        .child(
                            div()
                                .text_size(theme.s(12.0))
                                .text_color(theme.text_secondary)
                                .child(ctrl_label),
                        ),
                )
                .child(
                    div()
                        .text_size(theme.s(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(self.clock_label.clone()),
                )
            })
            .child(
                div()
                    .id("top-power-btn")
                    .p(theme.s(9.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_button)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(gpui::rgba(0xef444433)).border_color(theme.accent_red)
                    })
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.modal = ActiveModal::ShutdownMenu;
                        this.modal_focus_idx = 0;
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("power.svg")
                            .size(theme.s(19.0))
                            .text_color(theme.text_primary)
                    ),
            )
            .when(show_window_controls, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme.s(4.0))
                        .ml(theme.s(8.0))
                        .child(
                            div()
                                .id("window-minimize-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(theme.s(34.0))
                                .h(theme.s(30.0))
                                .rounded(theme.s(7.0))
                                .cursor_pointer()
                                .window_control_area(WindowControlArea::Min)
                                .hover(|s| s.bg(theme.bg_button_hover))
                                .child(
                                    div()
                                        .w(theme.s(10.0))
                                        .h(px(1.5))
                                        .bg(theme.text_secondary),
                                ),
                        )
                        .child(
                            div()
                                .id("window-maximize-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(theme.s(34.0))
                                .h(theme.s(30.0))
                                .rounded(theme.s(7.0))
                                .cursor_pointer()
                                .window_control_area(WindowControlArea::Max)
                                .hover(|s| s.bg(theme.bg_button_hover))
                                .child(
                                    div()
                                        .w(theme.s(9.0))
                                        .h(theme.s(9.0))
                                        .border(px(1.5))
                                        .border_color(theme.text_secondary)
                                        .rounded(px(1.0)),
                                ),
                        )
                        .child(
                            div()
                                .id("window-close-btn")
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(theme.s(34.0))
                                .h(theme.s(30.0))
                                .rounded(theme.s(7.0))
                                .cursor_pointer()
                                .window_control_area(WindowControlArea::Close)
                                .hover(|s| s.bg(theme.accent_red))
                                .child(
                                    svg()
                                        .flex_shrink_0()
                                        .path("icon-close.svg")
                                        .size(theme.s(13.0))
                                        .text_color(theme.text_secondary),
                                ),
                        ),
                )
            });

        let brand = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(theme.s(10.0))
            .child(
                svg()
                    .flex_shrink_0()
                    .path("kova-logo.svg")
                    .size(theme.s(30.0))
                    .text_color(theme.accent_blue)
            )
            .when(!compact, |el| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(theme.s(6.0))
                        .child(
                            div()
                                .font_family("Sora")
                                .text_size(theme.s(17.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child("Kova"),
                        )
                        .child(
                            div()
                                .font_family("Sora")
                                .text_size(theme.s(17.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.accent_blue)
                                .child("Launcher"),
                        ),
                )
            });

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(if compact { theme.s(12.0) } else { theme.s(24.0) })
            .py(if compact { theme.s(8.0) } else { theme.s(12.0) })
            .bg(theme.bg_surface)
            .group_hover("game-card", |s| s.bg(theme.bg_surface_hover))
            .border_b(px(1.6))
            .border_color(theme.border_subtle)
            .child(
                div()
                    .id("topbar-drag-left")
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .when(cfg!(target_os = "windows") && !fullscreen, |el| {
                        el.window_control_area(WindowControlArea::Drag)
                    })
                    .child(brand),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .child(tabs_row),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .when(cfg!(target_os = "windows") && !fullscreen, |el| {
                        el.child(
                            div()
                                .id("topbar-drag-right")
                                .flex_1()
                                .h(theme.s(30.0))
                                .window_control_area(WindowControlArea::Drag),
                        )
                    })
                    .child(status_right),
            )
            .into_any_element()
    }

    fn render_bottom_bar(&self, cx: &mut Context<Self>, theme: &Theme, compact: bool) -> AnyElement {
        let cfg = self.store.config();
        let brand = self
            .controller_status
            .brand
            .resolve(cfg.display.glyph_style);

        let hints: Vec<(&str, &str)> = match (&self.modal, self.active_tab, self.input_mode) {
            (ActiveModal::ShutdownMenu, _, InputMode::Controller) => vec![
                (brand.confirm_label(), "Select"),
                (brand.back_label(), "Close"),
            ],
            (ActiveModal::GameDetail(_), _, InputMode::Controller) => vec![
                (brand.confirm_label(), "Activate"),
                (brand.back_label(), "Back"),
            ],
            (ActiveModal::None, AppTab::Library, InputMode::Controller) => vec![
                (brand.confirm_label(), "Open / Launch"),
                (brand.search_label(), "Search"),
                (brand.context_label(), "Favorite"),
                (brand.prev_tab_label(), "Prev Tab"),
                (brand.next_tab_label(), "Next Tab"),
                (brand.menu_label(), "Power"),
            ],
            (ActiveModal::None, _, InputMode::Controller) => vec![
                (brand.confirm_label(), "Select"),
                (brand.prev_tab_label(), "Prev Tab"),
                (brand.next_tab_label(), "Next Tab"),
                (brand.menu_label(), "Power"),
            ],
            _ => vec![
                ("Click / Enter", "Open"),
                ("Tab", "Switch Tabs"),
                ("Ctrl+F", "Search"),
                ("F11", "Fullscreen"),
                ("Esc", "Back / Power"),
            ],
        };

        let hints: Vec<(&str, &str)> = if compact {
            hints.into_iter().take(2).collect()
        } else {
            hints
        };
        let mut bar_items = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(if compact { theme.s(10.0) } else { theme.s(18.0) });
        for (key, desc) in hints {
            bar_items = bar_items.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(6.0))
                    .child(
                        div()
                            .px(theme.s(8.0))
                            .py(theme.s(3.0))
                            .rounded(theme.s(5.0))
                            .bg(theme.bg_elevated)
                            .border(px(1.6))
                            .border_color(theme.border_subtle)
                            .text_size(theme.s(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(key.to_string()),
                    )
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .text_color(theme.text_secondary)
                            .child(desc.to_string()),
                    ),
            );
        }

        let summary = self
            .grid
            .selected()
            .and_then(|idx| self.filtered_games.get(idx))
            .map(|g| g.title.clone())
            .unwrap_or_else(|| "No game selected".to_string());

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(if compact { theme.s(12.0) } else { theme.s(24.0) })
            .py(if compact { theme.s(7.0) } else { theme.s(10.0) })
            .bg(theme.bg_surface)
            .group_hover("game-card", |s| s.bg(theme.bg_surface_hover))
            .border_t(px(1.6))
            .border_color(theme.border_subtle)
            .child(bar_items)
            .when(!compact, |el| {
                el.child(
                    div()
                        .id("bottom-power-shortcut")
                        .cursor_pointer()
                        .text_size(theme.s(12.0))
                        .text_color(theme.text_muted)
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            this.modal = ActiveModal::ShutdownMenu;
                            cx.notify();
                        }))
                        .child(summary),
                )
            })
            .into_any_element()
    }
}

impl Render for LauncherApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = self.store.config();
        let theme = Theme::new(
            cfg.display.ui_scale,
            cfg.display.accent_color,
            cfg.display.theme,
        );

        let active_detail_id = match &self.modal {
            ActiveModal::GameDetail(gid) | ActiveModal::PerGameSettings(gid) => {
                Some(gid.clone())
            }
            _ => None,
        };
        let is_game_detail = active_detail_id.is_some();
        let viewport_size = window.viewport_size();
        let viewport_w = f32::from(viewport_size.width);
        let body = if let Some(gid) = &active_detail_id {
            self.render_game_detail_modal(gid, viewport_size.width, viewport_size.height, cx, &theme)
        } else {
            match self.active_tab {
                AppTab::Library => self.render_library_screen(window, cx, &theme),
                AppTab::Downloads => self.render_downloads_screen(window, cx, &theme),
                AppTab::Settings => self.render_settings_screen(window, cx, &theme),
            }
        };

        let modal_overlay: Option<AnyElement> = match &self.modal {
            ActiveModal::None | ActiveModal::GameDetail(_) => None,
            ActiveModal::Onboarding => Some(self.render_onboarding_screen(cx, &theme)),
            ActiveModal::PerGameSettings(gid) => {
                Some(self.render_per_game_settings_modal(gid, cx, &theme))
            }
            ActiveModal::ShutdownMenu => Some(self.render_shutdown_modal(cx, &theme)),
            ActiveModal::ShutdownConfirm(action) => {
                Some(self.render_shutdown_confirm_modal(*action, cx, &theme))
            }
            ActiveModal::AuthPrompt(sf) => Some(self.render_auth_prompt_modal(*sf, cx, &theme)),
        };

        let mut root = div()
            .id("launcher-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(|this, _ev, _w, cx| {
                if this.input_mode != InputMode::Pointer || this.keyboard_nav {
                    this.input_mode = InputMode::Pointer;
                    this.keyboard_nav = false;
                    this.library_toolbar_focus = None;
                    this.settings_draft.panel_focus = None;
                    cx.notify();
                }
            }))
            .size_full()
            .font_family(crate::theme::UI_FONT_FAMILY)
            .flex()
            .flex_col()
            .relative()
            .bg(theme.bg_base)
            .group_hover("game-card", |s| s.bg(theme.bg_base_hover))
            .text_color(theme.text_primary)
            .child(self.render_top_bar(
                cx,
                &theme,
                viewport_w < 760.0 * theme.scale,
                viewport_w < 560.0 * theme.scale,
                window.is_fullscreen(),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(1.0))
                    .when(!is_game_detail, |el| {
                        if self.active_tab == AppTab::Library {
                            el.px(theme.s(20.0)).pt(theme.s(20.0)).pb(px(0.0))
                        } else {
                            el.p(theme.s(20.0))
                        }
                    })
                    .child(body),
            )
            .child(self.render_bottom_bar(cx, &theme, viewport_w < 760.0 * theme.scale));

        if let Some(overlay) = modal_overlay {
            root = root.child(overlay);
        }

        if let Some(toast) = &self.toast {
            root = root.child(
                div()
                    .absolute()
                    .bottom(theme.s(58.0))
                    .right(theme.s(24.0))
                    .px(theme.s(18.0))
                    .py(theme.s(10.0))
                    .rounded(px(9999.0))
                    .bg(if toast.is_error {
                        theme.accent_red
                    } else {
                        theme.accent_blue
                    })
                    .border(px(1.6))
                    .border_color(if toast.is_error {
                        theme.accent_red
                    } else {
                        theme.accent_blue
                    })
                    .text_size(theme.s(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(0xffffff))
                    .child(toast.text.clone()),
            );
        }

        root
    }
}

fn current_clock_label() -> String {
    jiff::Zoned::now().strftime("%H:%M").to_string()
}

fn available_cli_tool_kinds() -> Vec<CliToolKind> {
    let mut kinds = vec![CliToolKind::Gogdl, CliToolKind::Legendary];
    if launcher_runner::linux_compatibility_supported() {
        kinds.push(CliToolKind::UmuRun);
    }
    kinds
}

use gpui::prelude::FluentBuilder as _;
