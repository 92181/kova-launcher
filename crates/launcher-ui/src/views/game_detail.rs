use crate::app::LauncherApp;
use crate::state::ActiveModal;
use crate::text_input::TextFieldId;
use crate::theme::Theme;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, svg,
};
use launcher_core::{GameId, InstallState, Storefront};
use launcher_input::InputMode;

impl LauncherApp {
    pub fn render_game_detail_modal(
        &self,
        game_id: &GameId,
        viewport_w: gpui::Pixels,
        viewport_h: gpui::Pixels,
        cx: &mut Context<Self>,
        theme: &Theme,
    ) -> AnyElement {
        let Some(game) = self.store.get_game(game_id) else {
            return div().into_any_element();
        };

        let is_running = self.store.playtime().is_game_running(game_id);
        let (cta_label, cta_bg) = if is_running {
            ("Running", theme.accent_amber)
        } else {
            match &game.install_state {
                InstallState::Installed { .. } => ("Play", theme.accent_green),
                InstallState::UpdateAvailable { .. } => ("Update / Play", theme.accent_blue),
                InstallState::Downloading { .. } | InstallState::Queued => {
                    ("Cancel Download", theme.accent_red)
                }
                InstallState::NotInstalled => ("Install", theme.accent_blue),
            }
        };

        let artwork_path = game
            .hero_local_path
            .as_ref()
            .filter(|p| p.exists())
            .cloned()
            .or_else(|| {
                game.cover_local_path
                    .as_ref()
                    .filter(|p| p.exists())
                    .cloned()
            });
        let poster_path = game
            .cover_local_path
            .as_ref()
            .filter(|p| p.exists())
            .cloned();

        let backdrop_image: AnyElement = if let Some(path) = &artwork_path {
            img(path.clone())
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                .opacity(0.24)
                .into_any_element()
        } else {
            svg()
                .flex_shrink_0()
                .absolute()
                .top_0()
                .left_0()
                .path("fallback-hero.svg")
                .w(px(f32::from(viewport_w).max(1.0)))
                .h(px(f32::from(viewport_h).max(1.0)))
                .text_color(theme.text_primary)
                .opacity(0.24)
                .into_any_element()
        };

        let backdrop = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .size_full()
            .overflow_hidden()
            .child(backdrop_image)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme.bg_scrim)
            );

        let poster_image: AnyElement = if let Some(path) = &poster_path {
            img(path.clone())
                .size_full()
                .rounded(theme.s(18.0))
                .overflow_hidden()
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        } else {
            svg()
                .flex_shrink_0()
                .path("fallback-cover.svg")
                .w(theme.s(280.0))
                .h(theme.s(395.0))
                .rounded(theme.s(18.0))
                .overflow_hidden()
                .text_color(theme.text_primary)
                .into_any_element()
        };

        let focus_idx = self.modal_focus_idx;
        let show_focus = self.input_mode == InputMode::Controller;

        let gid_cta = game.id.clone();
        let gid_fav = game.id.clone();
        let gid_hide = game.id.clone();
        let gid_cfg = game.id.clone();
        let gid_uninst = game.id.clone();

        let can_uninstall = game.install_state.is_installed();
        let fav_label = if game.is_favorite {
            "Unfavorite"
        } else {
            "Favorite"
        };
        let hide_label = if game.is_hidden { "Unhide" } else { "Hide" };
        let hide_icon = if game.is_hidden {
            "icon-eye.svg"
        } else {
            "icon-eye-off.svg"
        };
        let cta_icon = if is_running {
            "power.svg"
        } else {
            match &game.install_state {
                InstallState::Installed { .. } => "icon-play.svg",
                InstallState::UpdateAvailable { .. } => "icon-sync.svg",
                InstallState::Downloading { .. } | InstallState::Queued => "icon-close.svg",
                InstallState::NotInstalled => "icon-downloads.svg",
            }
        };

        let mut actions_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(theme.s(12.0))
            .child(
                div()
                    .id("detail-primary-cta")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(theme.s(7.0))
                    .px(theme.s(18.0))
                    .py(theme.s(10.0))
                    .rounded(px(9999.0))
                    .bg(cta_bg)
                    .border(px(1.6))
                    .border_color(if show_focus && focus_idx == 0 {
                        theme.border_focus
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .cursor_pointer()
                    .text_size(theme.s(14.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::rgb(0xffffff))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.handle_game_primary_cta(gid_cta.clone(), cx);
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path(cta_icon)
                            .size(theme.s(16.0))
                            .text_color(gpui::rgb(0xffffff))
                    )
                    .child(cta_label),
            )
            .child(
                div()
                    .id("detail-fav-btn")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(theme.s(7.0))
                    .px(theme.s(18.0))
                    .py(theme.s(10.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_glass)
                    .border(px(1.6))
                    .border_color(if show_focus && focus_idx == 1 {
                        theme.border_focus
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .text_size(theme.s(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.toggle_favorite_game(&gid_fav, cx);
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-heart.svg")
                            .size(theme.s(16.0))
                            .text_color(theme.accent_red)
                    )
                    .child(fav_label),
            )
            .child(
                div()
                    .id("detail-hide-btn")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(theme.s(7.0))
                    .px(theme.s(18.0))
                    .py(theme.s(10.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_glass)
                    .border(px(1.6))
                    .border_color(if show_focus && focus_idx == 2 {
                        theme.border_focus
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .text_size(theme.s(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.toggle_hidden_game(&gid_hide, cx);
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path(hide_icon)
                            .size(theme.s(16.0))
                            .text_color(theme.text_secondary)
                    )
                    .child(hide_label),
            )
            .child(
                div()
                    .id("detail-settings-btn")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(theme.s(7.0))
                    .px(theme.s(18.0))
                    .py(theme.s(10.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_glass)
                    .border(px(1.6))
                    .border_color(if show_focus && focus_idx == 3 {
                        theme.border_focus
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .text_size(theme.s(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.open_per_game_settings(gid_cfg.clone(), cx);
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-settings.svg")
                            .size(theme.s(16.0))
                            .text_color(theme.text_secondary)
                    )
                    .child("Game Settings"),
            );

        if can_uninstall {
            actions_row = actions_row.child(
                div()
                    .id("detail-uninstall-btn")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(theme.s(7.0))
                    .px(theme.s(18.0))
                    .py(theme.s(10.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_glass)
                    .border(px(1.6))
                    .border_color(if show_focus && focus_idx == 4 {
                        theme.border_focus
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .text_size(theme.s(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.accent_red)
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.uninstall_game(gid_uninst.clone(), cx);
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-trash.svg")
                            .size(theme.s(16.0))
                            .text_color(theme.accent_red)
                    )
                    .child("Uninstall"),
            );
        }

        let install_info = match &game.install_state {
            InstallState::Installed {
                install_path,
                size_bytes,
                ..
            } => format!(
                "Installed ({}) — {}",
                crate::state::format_bytes(*size_bytes),
                install_path.display()
            ),
            InstallState::Downloading {
                downloaded_bytes,
                total_bytes,
                ..
            } => format!(
                "Downloading: {} / {}",
                crate::state::format_bytes(*downloaded_bytes),
                crate::state::format_bytes(*total_bytes)
            ),
            InstallState::Queued => "Queued for download".to_string(),
            InstallState::UpdateAvailable { .. } => "Update available".to_string(),
            InstallState::NotInstalled => "Not installed".to_string(),
        };

        div()
            .id("game-detail-screen")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(theme.bg_base)
            .child(backdrop)
            .child(
                div()
                    .id("game-detail-scroll")
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(theme.s(26.0))
                            .p(theme.s(32.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .id("detail-close-btn")
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(theme.s(8.0))
                                            .px(theme.s(18.0))
                                            .py(theme.s(9.0))
                                            .rounded(px(9999.0))
                                            .bg(theme.bg_glass)
                                            .border(px(1.6))
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .text_size(theme.s(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .hover(|s| s.bg(theme.bg_button_hover))
                                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                                this.modal = ActiveModal::None;
                                                cx.notify();
                                            }))
                                            .child(
                                                svg()
                                                    .flex_shrink_0()
                                                    .path("icon-close.svg")
                                                    .size(theme.s(15.0))
                                                    .text_color(theme.text_primary)
                                            )
                                            .child("Back to Library")
                                    )
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_start()
                                    .gap(theme.s(28.0))
                                    .child(
                                        div()
                                            .w(theme.s(280.0))
                                            .h(theme.s(395.0))
                                            .flex_none()
                                            .rounded(theme.s(18.0))
                                            .overflow_hidden()
                                            .border(px(1.6))
                                            .border_color(theme.border_subtle)
                                            .bg(theme.bg_card)
                                            .child(poster_image)
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .gap(theme.s(14.0))
                                            .child(
                                                div()
                                                    .text_size(theme.s(12.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(theme.accent_blue)
                                                    .child(format!(
                                                        "{}  •  App ID {}",
                                                        game.storefront.display_name(),
                                                        game.store_app_id
                                                    ))
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme.s(38.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(theme.text_primary)
                                                    .child(game.title.clone())
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme.s(14.0))
                                                    .text_color(theme.text_secondary)
                                                    .child(format!(
                                                        "{}  •  {}",
                                                        game.formatted_playtime(),
                                                        install_info
                                                    ))
                                            )
                                            .child(actions_row)
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(theme.s(10.0))
                                                    .p(theme.s(20.0))
                                                    .rounded(theme.s(16.0))
                                                    .bg(theme.bg_glass)
                                                    .border(px(1.6))
                                                    .border_color(theme.border_subtle)
                                                    .child(
                                                        div()
                                                            .text_size(theme.s(12.0))
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(theme.accent_blue)
                                                            .child("ABOUT THIS GAME")
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(theme.s(14.0))
                                                            .text_color(theme.text_secondary)
                                                            .child(
                                                                game.description
                                                                    .clone()
                                                                    .unwrap_or_else(|| {
                                                                        "No description available for this title."
                                                                            .to_string()
                                                                    })
                                                            )
                                                    )
                                            )
                                    )
                            )
                    )
            )
            .child(
                div()
                    .flex_none()
                    .px(theme.s(32.0))
                    .pb(theme.s(24.0))
                    .pt(theme.s(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_start()
                            .gap(theme.s(16.0))
                            .p(theme.s(16.0))
                            .rounded(theme.s(16.0))
                            .bg(theme.bg_glass)
                            .border(px(1.6))
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .flex_1()
                                    .child(stat_block(
                                        "Playtime",
                                        game.formatted_playtime(),
                                        theme,
                                    ))
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .child(stat_block(
                                        "Storefront",
                                        game.storefront.display_name().to_string(),
                                        theme,
                                    ))
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .child(stat_block("Status", install_info, theme))
                            )
                    )
            )
            .into_any_element()
    }

    pub fn render_per_game_settings_modal(
        &self,
        game_id: &GameId,
        cx: &mut Context<Self>,
        theme: &Theme,
    ) -> AnyElement {
        let Some(game) = self.store.get_game(game_id) else {
            return div().into_any_element();
        };

        let runners = &self.settings_draft.discovered_runners;
        let selected_runner_label = self
            .per_game_draft
            .runner_id
            .as_deref()
            .and_then(|id| runners.iter().find(|r| r.id == id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "Use Global Default".to_string());

        let linux_compat = launcher_runner::linux_compatibility_supported();
        let args_focused = self.text_fields.is_active(TextFieldId::GameLaunchArgs);
        let prefix_focused = self.text_fields.is_active(TextFieldId::GameWinePrefix);
        let gid_save = game_id.clone();
        let gid_back = game_id.clone();
        let gid_remove = game_id.clone();

        div()
            .id("per-game-settings-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .bg(theme.bg_overlay)
            .flex()
            .items_center()
            .justify_center()
            .p(theme.s(32.0))
            .child(
                div()
                    .w(theme.s(740.0))
                    .max_w_full()
                    .max_h_full()
                    .rounded(theme.s(24.0))
                    .overflow_hidden()
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(theme.s(14.0))
                            .px(theme.s(24.0))
                            .py(theme.s(20.0))
                            .border_b(px(1.6))
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .p(theme.s(11.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.accent_blue_soft)
                                    .border(px(1.6))
                                    .border_color(theme.accent_blue)
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("icon-settings.svg")
                                            .size(theme.s(22.0))
                                            .text_color(theme.accent_blue)
                                    )
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(theme.s(2.0))
                                    .child(
                                        div()
                                            .text_size(theme.s(22.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.text_primary)
                                            .child("Game Settings")
                                    )
                                    .child(
                                        div()
                                            .text_size(theme.s(13.0))
                                            .text_color(theme.text_secondary)
                                            .child(game.title.clone())
                                    )
                            )
                    )
                    .child(
                        div()
                            .id("per-game-settings-scroll")
                            .flex()
                            .flex_col()
                            .gap(theme.s(14.0))
                            .p(theme.s(24.0))
                            .overflow_y_scroll()
                            .when(linux_compat, |el| {
                                el.child(section_label(
                                    "COMPATIBILITY",
                                    "icon-compatibility.svg",
                                    theme,
                                ))
                                .child(setting_row_button(
                                    "icon-display.svg",
                                    "Proton / Wine Runner",
                                    "Choose the runner used for this game",
                                    &selected_runner_label,
                                    "cycle-game-runner",
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.cycle_per_game_runner(cx);
                                    }),
                                    theme,
                                ))
                                .child(setting_row_button(
                                    "icon-play.svg",
                                    "GameMode",
                                    "Enable Feral GameMode performance optimizations",
                                    if self.per_game_draft.gamemode_enabled {
                                        "Enabled"
                                    } else {
                                        "Disabled"
                                    },
                                    "toggle-game-gamemode",
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.per_game_draft.gamemode_enabled =
                                            !this.per_game_draft.gamemode_enabled;
                                        cx.notify();
                                    }),
                                    theme,
                                ))
                                .child(setting_row_button(
                                    "icon-display.svg",
                                    "MangoHud",
                                    "Show a performance overlay while playing",
                                    if self.per_game_draft.mangohud_enabled {
                                        "Enabled"
                                    } else {
                                        "Disabled"
                                    },
                                    "toggle-game-mangohud",
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.per_game_draft.mangohud_enabled =
                                            !this.per_game_draft.mangohud_enabled;
                                        cx.notify();
                                    }),
                                    theme,
                                ))
                            })
                            .child(section_label("LAUNCH OPTIONS", "icon-play.svg", theme))
                            .child(setting_text_row(
                                "icon-play.svg",
                                "Launch Arguments",
                                &self.per_game_draft.launch_args,
                                "e.g. -novid -fullscreen",
                                args_focused,
                                "edit-game-args",
                                cx.listener(|this, _ev, _w, cx| {
                                    this.text_fields.focus(TextFieldId::GameLaunchArgs);
                                    cx.notify();
                                }),
                                theme,
                            ))
                            .when(linux_compat, |el| {
                                el.child(setting_text_row(
                                    "icon-drive.svg",
                                    "Wine Prefix Path",
                                    &self.per_game_draft.wine_prefix_path,
                                    "Leave blank for automatic per-game prefix",
                                    prefix_focused,
                                    "edit-game-prefix",
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.text_fields.focus(TextFieldId::GameWinePrefix);
                                        cx.notify();
                                    }),
                                    theme,
                                ))
                            })
                            .when(game.storefront == Storefront::Gog, |el| {
                                el.child(section_label("CLOUD SAVES", "icon-cloud.svg", theme))
                                    .child(setting_row_button(
                                        "icon-cloud.svg",
                                        "GOG Cloud Save Sync",
                                        "Keep saves in sync through GOG Cloud",
                                        if self.per_game_draft.cloud_save_sync {
                                            "Enabled"
                                        } else {
                                            "Disabled"
                                        },
                                        "toggle-game-cloud-saves",
                                        cx.listener(|this, _ev, _w, cx| {
                                            this.per_game_draft.cloud_save_sync =
                                                !this.per_game_draft.cloud_save_sync;
                                            cx.notify();
                                        }),
                                        theme,
                                    ))
                            })
                            .child(section_label("LIBRARY", "icon-library.svg", theme))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(theme.s(12.0))
                                    .p(theme.s(14.0))
                                    .rounded(theme.s(16.0))
                                    .bg(theme.bg_elevated)
                                    .border(px(1.6))
                                    .border_color(theme.border_subtle)
                                    .child(setting_icon_box("icon-trash.svg", theme))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .gap(theme.s(2.0))
                                            .child(
                                                div()
                                                    .text_size(theme.s(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("Remove Entry"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme.s(11.0))
                                                    .text_color(theme.text_secondary)
                                                    .child(
                                                        "Remove this entry from the library without uninstalling it",
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("remove-game-entry")
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(theme.s(6.0))
                                            .px(theme.s(14.0))
                                            .py(theme.s(7.0))
                                            .rounded(px(9999.0))
                                            .bg(theme.bg_button)
                                            .border(px(1.6))
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .text_size(theme.s(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.accent_red)
                                            .hover(|s| {
                                                s.bg(gpui::rgba(0xef444433))
                                                    .border_color(theme.accent_red)
                                            })
                                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                                this.input_mode = InputMode::Pointer;
                                                this.remove_game_entry(&gid_remove, cx);
                                            }))
                                            .child(
                                                svg()
                                                    .flex_shrink_0()
                                                    .path("icon-trash.svg")
                                                    .size(theme.s(14.0))
                                                    .text_color(theme.accent_red),
                                            )
                                            .child("Remove"),
                                    ),
                            )
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(theme.s(12.0))
                            .px(theme.s(24.0))
                            .py(theme.s(18.0))
                            .border_t(px(1.6))
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .id("game-cfg-cancel")
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(theme.s(8.0))
                                    .px(theme.s(20.0))
                                    .py(theme.s(10.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.bg_button)
                                    .border(px(1.6))
                                    .border_color(theme.border_subtle)
                                    .cursor_pointer()
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .hover(|s| s.bg(theme.bg_button_hover).border_color(theme.accent_blue))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        this.text_fields.blur();
                                        this.modal = ActiveModal::GameDetail(gid_back.clone());
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("icon-close.svg")
                                            .size(theme.s(15.0))
                                            .text_color(theme.text_secondary)
                                    )
                                    .child("Back")
                            )
                            .child(
                                div()
                                    .id("game-cfg-save")
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(theme.s(8.0))
                                    .px(theme.s(22.0))
                                    .py(theme.s(10.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.accent_blue)
                                    .border(px(1.6))
                                    .border_color(theme.accent_blue)
                                    .cursor_pointer()
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(0xffffff))
                                    .hover(|s| s.border_color(theme.accent_blue))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        this.save_per_game_settings(gid_save.clone(), cx);
                                    }))
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("icon-check.svg")
                                            .size(theme.s(15.0))
                                            .text_color(gpui::rgb(0xffffff))
                                    )
                                    .child("Save")
                            )
                    )
            )
            .into_any_element()
    }
}

fn stat_block(label: &str, value: String, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(theme.s(2.0))
        .child(
            div()
                .text_size(theme.s(11.0))
                .text_color(theme.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(theme.s(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(value),
        )
        .into_any_element()
}

fn section_label(label: &str, icon: &str, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(theme.s(8.0))
        .pt(theme.s(4.0))
        .child(
            svg()
                .flex_shrink_0()
                .path(icon)
                .size(theme.s(15.0))
                .text_color(theme.accent_blue)
        )
        .child(
            div()
                .text_size(theme.s(11.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.accent_blue)
                .child(label.to_string()),
        )
        .into_any_element()
}

fn setting_icon_box(icon: &str, theme: &Theme) -> AnyElement {
    div()
        .p(theme.s(9.0))
        .rounded(theme.s(12.0))
        .bg(theme.bg_card)
        .border(px(1.6))
        .border_color(theme.border_subtle)
        .child(
            svg()
                .flex_shrink_0()
                .path(icon)
                .size(theme.s(17.0))
                .text_color(theme.accent_blue)
        )
        .into_any_element()
}

fn setting_row_button(
    icon: &str,
    label: &str,
    description: &str,
    value: &str,
    id: &str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    theme: &Theme,
) -> AnyElement {
    let enabled = value == "Enabled";
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(theme.s(12.0))
        .p(theme.s(14.0))
        .rounded(theme.s(16.0))
        .bg(theme.bg_elevated)
        .border(px(1.6))
        .border_color(theme.border_subtle)
        .child(setting_icon_box(icon, theme))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(theme.s(2.0))
                .child(
                    div()
                        .text_size(theme.s(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(theme.s(11.0))
                        .text_color(theme.text_secondary)
                        .child(description.to_string()),
                ),
        )
        .child(
            div()
                .id(SharedString::from(id.to_string()))
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(6.0))
                .px(theme.s(14.0))
                .py(theme.s(7.0))
                .rounded(px(9999.0))
                .bg(if enabled {
                    theme.accent_blue
                } else {
                    theme.bg_card
                })
                .border(px(1.6))
                .border_color(if enabled {
                    theme.accent_blue
                } else {
                    theme.border_subtle
                })
                .cursor_pointer()
                .text_size(theme.s(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if enabled {
                    gpui::rgb(0xffffff).into()
                } else {
                    theme.accent_blue
                })
                .hover(|s| s.border_color(theme.accent_blue))
                .on_click(on_click)
                .when(enabled, |el| {
                    el.child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-check.svg")
                            .size(theme.s(14.0))
                            .text_color(gpui::rgb(0xffffff)),
                    )
                })
                .child(value.to_string()),
        )
        .into_any_element()
}

fn setting_text_row(
    icon: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    focused: bool,
    id: &str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    theme: &Theme,
) -> AnyElement {
    let display = if value.is_empty() {
        if focused {
            "|".to_string()
        } else {
            placeholder.to_string()
        }
    } else if focused {
        format!("{value}|")
    } else {
        value.to_string()
    };

    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(theme.s(12.0))
        .p(theme.s(14.0))
        .rounded(theme.s(16.0))
        .bg(theme.bg_elevated)
        .border(px(1.6))
        .border_color(theme.border_subtle)
        .child(setting_icon_box(icon, theme))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(theme.s(6.0))
                .child(
                    div()
                        .text_size(theme.s(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_secondary)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .id(SharedString::from(id.to_string()))
                        .px(theme.s(12.0))
                        .py(theme.s(10.0))
                        .rounded(theme.s(12.0))
                        .bg(theme.bg_button)
                        .border(px(1.6))
                        .border_color(if focused {
                            theme.border_focus
                        } else {
                            theme.border_subtle
                        })
                        .cursor_pointer()
                        .text_size(theme.s(13.0))
                        .text_color(if value.is_empty() && !focused {
                            theme.text_muted
                        } else {
                            theme.text_primary
                        })
                        .on_click(on_click)
                        .child(display),
                ),
        )
        .into_any_element()
}

use gpui::prelude::FluentBuilder as _;
