use crate::app::LauncherApp;
use crate::state::{SettingsCategory, format_bytes};
use crate::text_input::TextFieldId;
use crate::theme::{Theme, accent_rgb};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use launcher_core::{AccentColor, AuthState, Storefront, ThemeMode, UiScale};
use launcher_input::InputMode;

impl LauncherApp {
    pub fn render_settings_screen(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        theme: &Theme,
    ) -> AnyElement {
        let compact = f32::from(window.viewport_size().width) < 780.0 * theme.scale;
        let categories = SettingsCategory::available();
        let active_category = if self.settings_category.is_available() {
            self.settings_category
        } else {
            SettingsCategory::AccountsSync
        };
        let mut sidebar = div()
            .flex()
            .gap(theme.s(8.0))
            .p(if compact { theme.s(10.0) } else { theme.s(16.0) })
            .rounded(if compact { theme.s(14.0) } else { theme.s(18.0) })
            .bg(theme.bg_surface)
            .border(px(1.6))
            .border_color(theme.border_subtle);
        sidebar = if compact {
            sidebar.w_full().flex_row().items_center()
        } else {
            sidebar.w(theme.s(250.0)).flex_col()
        };
        if !compact {
            sidebar = sidebar.child(
                div()
                    .px(theme.s(12.0))
                    .pb(theme.s(6.0))
                    .text_size(theme.s(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.accent_blue)
                    .child("SETTINGS"),
            );
        }

        for (idx, cat) in categories.iter().enumerate() {
            let selected = *cat == active_category;
            let cat_copy = *cat;
            let show_focus =
                self.nav_focus_active() && self.settings_cat_focus == idx;
            let mut item = div()
                    .id(SharedString::from(format!("settings-cat-{}", cat.label())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(10.0))
                    .px(if compact { theme.s(11.0) } else { theme.s(14.0) })
                    .py(if compact { theme.s(9.0) } else { theme.s(12.0) })
                    .rounded(px(9999.0))
                    .cursor_pointer()
                    .bg(if selected {
                        theme.accent_blue
                    } else {
                        theme.bg_button
                    })
                    .border(px(1.6))
                    .border_color(if show_focus {
                        theme.border_focus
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
                    })
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.keyboard_nav = false;
                        this.settings_category = cat_copy;
                        this.settings_cat_focus = idx;
                        this.settings_draft.panel_focus = None;
                        if cat_copy == SettingsCategory::StorageCli {
                            this.refresh_cli_tool_statuses(cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path(cat.icon_path())
                            .size(theme.s(17.0))
                            .text_color(if selected {
                                gpui::rgb(0xffffff).into()
                            } else {
                                theme.text_secondary
                            })
                    );
            if !compact {
                item = item.child(cat.label());
            }
            sidebar = sidebar.child(item);
        }

        if !compact {
            sidebar = sidebar.child(div().flex_1()).child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(theme.s(2.0))
                    .px(theme.s(8.0))
                    .pt(theme.s(12.0))
                    .child(
                        div()
                            .text_size(theme.s(11.0))
                            .text_color(theme.text_secondary)
                            .child("© 2026 Kova Launcher"),
                    )
                    .child(
                        div()
                            .text_size(theme.s(10.0))
                            .text_color(theme.text_muted)
                            .child("MIT License"),
                    ),
            );
        }

        let panel: AnyElement = match active_category {
            SettingsCategory::AccountsSync => self.render_settings_accounts(cx, theme),
            SettingsCategory::Appearance => self.render_settings_appearance(cx, theme),
            SettingsCategory::StorageCli => self.render_settings_storage(cx, theme),
            SettingsCategory::Compatibility => self.render_settings_compatibility(cx, theme),
            SettingsCategory::DisplayInput => self.render_settings_display(cx, theme),
        };

        let (cat_title, cat_subtitle) = match active_category {
            SettingsCategory::AccountsSync => (
                "Accounts & Library Sync",
                "Connect storefront accounts and keep libraries up to date",
            ),
            SettingsCategory::Appearance => (
                "Appearance",
                "Customize the launcher accent color and visual style",
            ),
            SettingsCategory::StorageCli => (
                "Storage & CLI Tools",
                "Install paths, download queue, CLI dependencies, and image cache",
            ),
            SettingsCategory::Compatibility => (
                "Compatibility",
                "Wine / Proton runners, wrappers, and per-game defaults",
            ),
            SettingsCategory::DisplayInput => (
                "Display & Input",
                "Window mode, scaling, controller glyphs, and startup behavior",
            ),
        };

        let mut screen = div()
            .flex()
            .flex_1()
            .min_h(px(0.0))
            .gap(theme.s(16.0));
        screen = if compact {
            screen.flex_col()
        } else {
            screen.flex_row()
        };
        let mut right_panel = div()
            .id("settings-right-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .p(if compact { theme.s(16.0) } else { theme.s(24.0) })
            .rounded(theme.s(18.0))
            .bg(theme.bg_surface)
            .border(px(1.6))
            .border_color(theme.border_subtle)
            .gap(theme.s(20.0));

        right_panel = right_panel
            .child(settings_header(
                active_category.icon_path(),
                cat_title,
                cat_subtitle,
                theme,
            ))
            .child(panel);

        screen
            .child(sidebar)
            .child(right_panel)
            .into_any_element()
    }

    fn render_settings_accounts(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let steam_acc = self.store.get_account(Storefront::Steam);
        let gog_acc = self.store.get_account(Storefront::Gog);
        let epic_acc = self.store.get_account(Storefront::Epic);
        let gog_embedded = launcher_stores::gog::embedded_login_available();
        let epic_embedded = launcher_stores::epic::embedded_login_available();
        let focus = self.settings_controller_focus();

        div()
            .flex()
            .flex_col()
            .gap(theme.s(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(theme.s(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.accent_blue)
                            .child("LIBRARY SYNC"),
                    )
                    .child(action_btn(
                        focus == Some(0),
                        "sync-all-btn",
                        if self.syncing {
                            "Syncing..."
                        } else {
                            "Sync All Libraries"
                        },
                        theme.accent_blue,
                        cx.listener(|this, _ev, _w, cx| {
                            this.sync_all_libraries(cx);
                        }),
                        theme,
                    )),
            )
            // Steam card
            .child(
                section_card("store-steam.svg", "Steam", auth_badge(&steam_acc.auth_state, steam_acc.username.as_deref()), theme)
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .text_color(theme.text_secondary)
                            .child("Local Steam games are discovered automatically. Set a custom Steam path if Steam is installed elsewhere."),
                    )
                    .child(editable_field(
                        "Custom Steam Path (Optional)",
                        &self.settings_draft.steam_path,
                        "Auto-detected if left blank",
                        self.text_fields.is_active(TextFieldId::SteamPath),
                        "field-steam-path",
                        cx.listener(|this, _ev, _w, cx| {
                            this.text_fields.focus(TextFieldId::SteamPath);
                            cx.notify();
                        }),
                        theme,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(theme.s(10.0))
                            .child(action_btn(
                                focus == Some(1),
                                "save-steam-btn",
                                "Sync Steam",
                                theme.accent_blue,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.save_steam_settings_and_sync(cx);
                                }),
                                theme,
                            )),
                    ),
            )
            // GOG card
            .child(
                section_card("store-gog.svg", "GOG", auth_badge(&gog_acc.auth_state, gog_acc.username.as_deref()), theme)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(theme.s(10.0))
                            .child(action_btn(
                                focus == Some(2),
                                "gog-login-btn",
                                if gog_embedded {
                                    "Sign In"
                                } else {
                                    "Sign In via Browser"
                                },
                                theme.accent_blue,
                                cx.listener(move |this, _ev, _w, cx| {
                                    if gog_embedded {
                                        this.start_embedded_gog_login(cx);
                                    } else {
                                        this.open_browser_auth_prompt(Storefront::Gog, cx);
                                    }
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(3),
                                "gog-sync-btn",
                                "Sync GOG",
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.sync_storefront(Storefront::Gog, cx);
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(4),
                                "gog-logout-btn",
                                "Sign Out",
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    let gog = launcher_stores::GogAdapter::new(this.store.clone());
                                    let _ = gog.sign_out();
                                    this.push_toast("Signed out of GOG", false, cx);
                                }),
                                theme,
                            )),
                    ),
            )
            // Epic card
            .child(
                section_card("store-epic.svg", "Epic Games", auth_badge(&epic_acc.auth_state, epic_acc.username.as_deref()), theme)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(theme.s(10.0))
                            .child(action_btn(
                                focus == Some(5),
                                "epic-login-btn",
                                if epic_embedded {
                                    "Sign In"
                                } else {
                                    "Sign In via Browser"
                                },
                                theme.accent_blue,
                                cx.listener(move |this, _ev, _w, cx| {
                                    if epic_embedded {
                                        this.start_embedded_epic_login(cx);
                                    } else {
                                        this.open_browser_auth_prompt(Storefront::Epic, cx);
                                    }
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(6),
                                "epic-sync-btn",
                                "Sync Epic",
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.sync_storefront(Storefront::Epic, cx);
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(7),
                                "epic-logout-btn",
                                "Sign Out",
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.sign_out_epic(cx);
                                }),
                                theme,
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_settings_storage(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let cfg = self.store.config();
        let focus = self.settings_controller_focus();

        let mut cli_card = section_card(
            "icon-sliders.svg",
            "CLI Dependency Manager",
            "Auto-detected or Installed".into(),
            theme,
        );
        match &self.settings_draft.cli_tool_statuses {
            Some(statuses) => {
                for (tool_idx, status) in statuses.iter().cloned().enumerate() {
                    let focused = focus == Some(2 + tool_idx);
                    cli_card =
                        cli_card.child(self.render_cli_tool_row(status, focused, cx, theme));
                }
            }
            None => {
                cli_card = cli_card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme.s(10.0))
                        .p(theme.s(14.0))
                        .rounded(theme.s(12.0))
                        .bg(theme.bg_card)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .child(
                            svg()
                                .flex_shrink_0()
                                .path("icon-sync.svg")
                                .size(theme.s(16.0))
                                .text_color(theme.accent_blue),
                        )
                        .child(
                            div()
                                .text_size(theme.s(13.0))
                                .text_color(theme.text_secondary)
                                .child("Detecting installed CLI tools..."),
                        ),
                );
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(theme.s(16.0))
            .child(
                section_card("icon-drive.svg", "Install Paths & Queue", "Configured Directories".into(), theme)
                    .child(editable_field(
                        "GOG Default Install Directory",
                        &self.settings_draft.gog_install_dir,
                        "/path/to/Games/GOG",
                        self.text_fields.is_active(TextFieldId::GogInstallDir),
                        "field-gog-dir",
                        cx.listener(|this, _ev, _w, cx| {
                            this.text_fields.focus(TextFieldId::GogInstallDir);
                            cx.notify();
                        }),
                        theme,
                    ))
                    .child(editable_field(
                        "Epic Default Install Directory",
                        &self.settings_draft.epic_install_dir,
                        "/path/to/Games/Epic",
                        self.text_fields.is_active(TextFieldId::EpicInstallDir),
                        "field-epic-dir",
                        cx.listener(|this, _ev, _w, cx| {
                            this.text_fields.focus(TextFieldId::EpicInstallDir);
                            cx.notify();
                        }),
                        theme,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(theme.s(14.0))
                                    .text_color(theme.text_primary)
                                    .child(format!(
                                        "Max Concurrent Downloads: {}",
                                        cfg.downloads.max_concurrent_downloads
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(theme.s(8.0))
                                    .child(action_btn(
                                        focus == Some(0),
                                        "conc-cycle-btn",
                                        "Cycle (1-4)",
                                        theme.bg_card,
                                        cx.listener(|this, _ev, _w, cx| {
                                            let _ = this.store.update_config(|c| {
                                                c.downloads.max_concurrent_downloads =
                                                    (c.downloads.max_concurrent_downloads % 4) + 1;
                                            });
                                            cx.notify();
                                        }),
                                        theme,
                                    ))
                                    .child(action_btn(
                                        focus == Some(1),
                                        "save-paths-btn",
                                        "Save Paths",
                                        theme.accent_blue,
                                        cx.listener(|this, _ev, _w, cx| {
                                            let gog_dir = this.settings_draft.gog_install_dir.clone();
                                            let epic_dir = this.settings_draft.epic_install_dir.clone();
                                            let _ = this.store.update_config(|c| {
                                                if !gog_dir.trim().is_empty() {
                                                    c.gog.default_install_dir = gog_dir.into();
                                                }
                                                if !epic_dir.trim().is_empty() {
                                                    c.epic.default_install_dir = epic_dir.into();
                                                }
                                            });
                                            this.push_toast("Saved storage paths", false, cx);
                                        }),
                                        theme,
                                    )),
                            ),
                    ),
            )
            .child(cli_card)
            .child(
                section_card("icon-library.svg", "Artwork Cache", "Covers & Hero Images".into(), theme)
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .text_color(theme.text_secondary)
                            .child("Cached artwork is stored locally. Clear it to force a fresh download of every cover and hero image."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(action_btn(
                                focus == Some(2 + self.settings_cli_tool_kinds().len()),
                                "clear-image-cache-btn",
                                "Clear Image Cache",
                                theme.accent_red,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.clear_image_cache(cx);
                                }),
                                theme,
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_cli_tool_row(
        &self,
        status: launcher_stores::CliToolStatus,
        focused: bool,
        cx: &mut Context<Self>,
        theme: &Theme,
    ) -> AnyElement {
        let kind = status.kind;
        let path_text = status
            .path
            .as_ref()
            .map(|p| format!("{}", p.display()))
            .unwrap_or_else(|| "Not found".to_string());
        let ver_text = status.version.unwrap_or_default();
        let is_installing = self
            .settings_draft
            .installing_tool
            .as_deref()
            == Some(kind.display_name());

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .p(theme.s(14.0))
            .rounded(theme.s(12.0))
            .bg(theme.bg_card)
            .border(px(1.6))
            .border_color(theme.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.s(2.0))
                    .child(
                        div()
                            .text_size(theme.s(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format!("{} {}", kind.display_name(), ver_text)),
                    )
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .text_color(if status.path.is_some() {
                                theme.accent_green
                            } else {
                                theme.text_muted
                            })
                            .child(path_text),
                    ),
            )
            .child(action_btn(
                focused,
                &format!("install-tool-{:?}", kind),
                if is_installing {
                    "Installing..."
                } else {
                    "Install / Update"
                },
                theme.accent_blue,
                cx.listener(move |this, _ev, _w, cx| {
                    this.install_cli_tool(kind, cx);
                }),
                theme,
            ))
            .into_any_element()
    }

    fn render_settings_compatibility(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let cfg = self.store.config();
        let focus = self.settings_controller_focus();
        let runners = &self.settings_draft.discovered_runners;
        let default_label = cfg
            .compatibility
            .default_runner_id
            .as_deref()
            .and_then(|id| runners.iter().find(|r| r.id == id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "Auto / System Native".to_string());

        let mut runners_list = div().flex().flex_col().gap(theme.s(6.0));
        for r in runners {
            runners_list = runners_list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .p(theme.s(12.0))
                    .rounded(theme.s(12.0))
                    .bg(theme.bg_card)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(theme.s(13.0))
                            .text_color(theme.text_primary)
                            .child(r.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .text_color(theme.text_secondary)
                            .child(r.source.clone()),
                    ),
            );
        }

        let runners_dir = self.store.paths().runners_dir.clone();
        let mut releases_list = div().flex().flex_col().gap(theme.s(8.0));
        for (rel_idx, rel) in self.settings_draft.proton_releases.iter().enumerate() {
            let rel_clone = rel.clone();
            let release_focused = focus == Some(5 + rel_idx);
            let is_installed = runners_dir.join(&rel.tag_name).join("proton").exists();
            let installing = self
                .settings_draft
                .proton_install
                .as_ref()
                .filter(|p| p.tag_name == rel.tag_name);

            let mut card = div()
                .flex()
                .flex_col()
                .gap(theme.s(10.0))
                .p(theme.s(12.0))
                .rounded(theme.s(12.0))
                .bg(theme.bg_card)
                .border(px(1.6))
                .border_color(if release_focused {
                    theme.border_focus
                } else {
                    theme.border_subtle
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(theme.s(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(rel.tag_name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(theme.s(11.0))
                                        .text_color(theme.text_muted)
                                        .child(format_bytes(rel.size_bytes)),
                                ),
                        )
                        .child(if is_installed {
                            div()
                                .px(theme.s(14.0))
                                .py(theme.s(7.0))
                                .rounded(px(9999.0))
                                .bg(theme.bg_elevated)
                                .border(px(1.6))
                                .border_color(theme.accent_green)
                                .text_size(theme.s(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.accent_green)
                                .child("Installed")
                                .into_any_element()
                        } else if installing.is_some() {
                            div()
                                .px(theme.s(14.0))
                                .py(theme.s(7.0))
                                .rounded(px(9999.0))
                                .bg(theme.bg_elevated)
                                .border(px(1.6))
                                .border_color(theme.border_subtle)
                                .text_size(theme.s(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.accent_blue)
                                .child("Installing...")
                                .into_any_element()
                        } else {
                            action_btn(
                                release_focused,
                                &format!("install-ge-{}", rel.tag_name),
                                "Download & Install",
                                theme.accent_blue,
                                cx.listener(move |this, _ev, _w, cx| {
                                    this.install_proton_ge(rel_clone.clone(), cx);
                                }),
                                theme,
                            )
                        }),
                );

            if let Some(progress) = installing {
                let ratio = if progress.total_bytes > 0 {
                    (progress.downloaded_bytes as f32 / progress.total_bytes as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let pct = (ratio * 100.0).round() as u32;
                let status = if progress.extracting {
                    format!(
                        "Extracting... {} / {}",
                        format_bytes(progress.downloaded_bytes),
                        format_bytes(progress.total_bytes)
                    )
                } else {
                    format!(
                        "{pct}% • {} / {}",
                        format_bytes(progress.downloaded_bytes),
                        format_bytes(progress.total_bytes)
                    )
                };
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.s(6.0))
                        .child(
                            div()
                                .text_size(theme.s(11.0))
                                .text_color(theme.text_secondary)
                                .child(status),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(theme.s(8.0))
                                .rounded(px(9999.0))
                                .bg(theme.bg_elevated)
                                .border(px(1.6))
                                .border_color(theme.border_subtle)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(ratio))
                                        .rounded(px(9999.0))
                                        .bg(theme.accent_blue),
                                ),
                        ),
                );
            }

            releases_list = releases_list.child(card);
        }

        div()
            .flex()
            .flex_col()
            .gap(theme.s(16.0))
            .child(
                section_card("icon-sliders.svg", "Default Runner & Wrappers", default_label.clone(), theme)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(theme.s(10.0))
                            .child(action_btn(
                                focus == Some(0),
                                "cycle-default-runner",
                                &format!("Default Runner: {default_label}"),
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.cycle_default_runner(cx);
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(1),
                                "toggle-default-gamemode",
                                if cfg.compatibility.default_gamemode {
                                    "GameMode: On"
                                } else {
                                    "GameMode: Off"
                                },
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    let _ = this.store.update_config(|c| {
                                        c.compatibility.default_gamemode =
                                            !c.compatibility.default_gamemode;
                                    });
                                    cx.notify();
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(2),
                                "toggle-default-mangohud",
                                if cfg.compatibility.default_mangohud {
                                    "MangoHud: On"
                                } else {
                                    "MangoHud: Off"
                                },
                                theme.bg_card,
                                cx.listener(|this, _ev, _w, cx| {
                                    let _ = this.store.update_config(|c| {
                                        c.compatibility.default_mangohud =
                                            !c.compatibility.default_mangohud;
                                    });
                                    cx.notify();
                                }),
                                theme,
                            ))
                            .child(action_btn(
                                focus == Some(3),
                                "rescan-runners",
                                "Rescan Runners",
                                theme.accent_blue,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.refresh_runners();
                                    this.push_toast("Rescanned Proton / Wine runners", false, cx);
                                }),
                                theme,
                            )),
                    )
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child("Compatibility Layers"),
                    )
                    .child(runners_list),
            )
            .child(
                section_card("icon-downloads.svg", "Proton-GE Release Fetcher", "GloriousEggroll/proton-ge-custom".into(), theme)
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .text_color(theme.text_secondary)
                            .child("Fetch and install Proton-GE compatibility runners from GitHub releases."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(action_btn(
                                focus == Some(4),
                                "fetch-proton-ge",
                                if self.settings_draft.proton_loading {
                                    "Loading Releases..."
                                } else {
                                    "Fetch Latest Proton-GE Releases"
                                },
                                theme.accent_blue,
                                cx.listener(|this, _ev, _w, cx| {
                                    this.fetch_proton_ge(cx);
                                }),
                                theme,
                            )),
                    )
                    .child(releases_list),
            )
            .into_any_element()
    }

    fn render_settings_appearance(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let cfg = self.store.config();
        let focus = self.settings_controller_focus();
        let accent_count = AccentColor::ALL.len();
        let theme_count = ThemeMode::ALL.len();
        let mut swatches = div().flex().flex_row().flex_wrap().gap(theme.s(10.0));

        for (idx, color) in AccentColor::ALL.into_iter().enumerate() {
            let selected = color == cfg.display.accent_color;
            let rgb = accent_rgb(color);
            let accent_focused = focus == Some(idx);
            swatches = swatches.child(
                div()
                    .id(SharedString::from(format!("accent-{}", color.label())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(8.0))
                    .px(theme.s(14.0))
                    .py(theme.s(9.0))
                    .rounded(px(9999.0))
                    .bg(if selected {
                        theme.bg_button_hover
                    } else {
                        theme.bg_button
                    })
                    .border(px(1.6))
                    .border_color(if accent_focused {
                        theme.border_focus
                    } else if selected {
                        rgb
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        let _ = this.store.update_config(|c| {
                            c.display.accent_color = color;
                        });
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(theme.s(18.0))
                            .rounded(px(9999.0))
                            .bg(rgb),
                    )
                    .child(
                        div()
                            .text_size(theme.s(13.0))
                            .font_weight(if selected {
                                FontWeight::BOLD
                            } else {
                                FontWeight::SEMIBOLD
                            })
                            .text_color(theme.text_primary)
                            .child(color.label()),
                    ),
            );
        }

        let mut themes = div().flex().flex_row().flex_wrap().gap(theme.s(10.0));

        for (idx, mode) in ThemeMode::ALL.into_iter().enumerate() {
            let selected = mode == cfg.display.theme;
            let preview = Theme::new(cfg.display.ui_scale, cfg.display.accent_color, mode);
            let theme_focused = focus == Some(accent_count + idx);
            themes = themes.child(
                div()
                    .id(SharedString::from(format!("theme-{}", mode.label())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(8.0))
                    .px(theme.s(14.0))
                    .py(theme.s(9.0))
                    .rounded(px(9999.0))
                    .bg(if selected {
                        theme.bg_button_hover
                    } else {
                        theme.bg_button
                    })
                    .border(px(1.6))
                    .border_color(if theme_focused {
                        theme.border_focus
                    } else if selected {
                        theme.accent_blue
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme.accent_blue))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        let _ = this.store.update_config(|c| {
                            c.display.theme = mode;
                        });
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(theme.s(36.0))
                            .h(theme.s(18.0))
                            .rounded(theme.s(9.0))
                            .bg(preview.bg_base)
                            .border(px(1.6))
                            .border_color(preview.border_subtle)
                            .child(
                                div()
                                    .w(theme.s(12.0))
                                    .h(theme.s(6.0))
                                    .rounded(px(9999.0))
                                    .bg(preview.accent_blue),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme.s(13.0))
                            .font_weight(if selected {
                                FontWeight::BOLD
                            } else {
                                FontWeight::SEMIBOLD
                            })
                            .text_color(theme.text_primary)
                            .child(mode.label()),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(theme.s(16.0))
            .child(
                section_card(
                    "icon-palette.svg",
                    "Accent Color",
                    "Interface Highlight".into(),
                    theme,
                )
                .child(
                    div()
                        .text_size(theme.s(12.0))
                        .text_color(theme.text_secondary)
                        .child(
                            "Choose the highlight color used for tabs, buttons, links, and selections.",
                        ),
                )
                .child(swatches),
            )
            .child(
                section_card(
                    "icon-moon.svg",
                    "Main Theme",
                    "Color Scheme".into(),
                    theme,
                )
                .child(
                    div()
                        .text_size(theme.s(12.0))
                        .text_color(theme.text_secondary)
                        .child("Choose the base color scheme for the launcher."),
                )
                .child(themes),
            )
            .child(
                section_card(
                    "icon-library.svg",
                    "Game Cards",
                    "Library Appearance".into(),
                    theme,
                )
                .child(display_setting_row(
                    "icon-eye.svg",
                    "Gamecard Badges",
                    "Show storefront icons and favorite stars on game cards",
                    action_btn(
                        focus == Some(accent_count + theme_count),
                        "gamecard-badges-btn",
                        if cfg.display.gamecard_badges {
                            "Enabled"
                        } else {
                            "Disabled"
                        },
                        if cfg.display.gamecard_badges {
                            theme.accent_blue
                        } else {
                            theme.bg_card
                        },
                        cx.listener(|this, _ev, _w, cx| {
                            let _ = this.store.update_config(|c| {
                                c.display.gamecard_badges = !c.display.gamecard_badges;
                            });
                            cx.notify();
                        }),
                        theme,
                    ),
                    theme,
                ))
                .child(display_setting_row(
                    "icon-library.svg",
                    "Gamecard Title",
                    "Show the game title on game cards",
                    action_btn(
                        focus == Some(accent_count + theme_count + 1),
                        "gamecard-title-btn",
                        if cfg.display.gamecard_title {
                            "Enabled"
                        } else {
                            "Disabled"
                        },
                        if cfg.display.gamecard_title {
                            theme.accent_blue
                        } else {
                            theme.bg_card
                        },
                        cx.listener(|this, _ev, _w, cx| {
                            let _ = this.store.update_config(|c| {
                                c.display.gamecard_title = !c.display.gamecard_title;
                            });
                            cx.notify();
                        }),
                        theme,
                    ),
                    theme,
                )),
            )
            .into_any_element()
    }

    fn render_settings_display(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let cfg = self.store.config();
        let focus = self.settings_controller_focus();
        let scales = UiScale::ALL.len();

        div()
            .flex()
            .flex_col()
            .gap(theme.s(16.0))
            .child(
                section_card(
                    "icon-display.svg",
                    "Window & Scaling",
                    "Console & Desktop Modes".into(),
                    theme,
                )
                .child(display_setting_row(
                    "icon-display.svg",
                    "Display Mode",
                    "Fullscreen or windowed (F11 / Alt+Enter)",
                    action_btn(
                        focus == Some(0),
                        "toggle-fullscreen-btn",
                        if cfg.display.fullscreen {
                            "Fullscreen"
                        } else {
                            "Windowed"
                        },
                        theme.accent_blue,
                        cx.listener(|this, _ev, window, cx| {
                            window.toggle_fullscreen();
                            let next = !this.store.config().display.fullscreen;
                            let _ = this.store.update_config(|c| {
                                c.display.fullscreen = next;
                            });
                            cx.notify();
                        }),
                        theme,
                    ),
                    theme,
                ))
                .child(display_setting_row(
                    "icon-sliders.svg",
                    "UI Scale",
                    "Change the size of interface elements",
                    {
                        let mut options = div().flex().flex_row().items_center().gap(theme.s(6.0));
                        for (idx, scale) in UiScale::ALL.into_iter().enumerate() {
                            let selected = scale == cfg.display.ui_scale;
                            let scale_focused = focus == Some(1 + idx);
                            options = options.child(
                                div()
                                    .id(SharedString::from(format!("ui-scale-{}", scale.label())))
                                    .px(theme.s(16.0))
                                    .py(theme.s(8.0))
                                    .rounded(px(9999.0))
                                    .bg(if selected {
                                        theme.accent_blue
                                    } else {
                                        theme.bg_button
                                    })
                                    .border(px(1.6))
                                    .border_color(if scale_focused {
                                        theme.border_focus
                                    } else if selected {
                                        theme.accent_blue
                                    } else {
                                        theme.border_subtle
                                    })
                                    .cursor_pointer()
                                    .text_size(theme.s(13.0))
                                    .font_weight(if selected {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::SEMIBOLD
                                    })
                                    .text_color(gpui::rgb(0xffffff))
                                    .hover(|s| s.border_color(theme.accent_blue))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        let _ = this.store.update_config(|c| {
                                            c.display.ui_scale = scale;
                                        });
                                        cx.notify();
                                    }))
                                    .child(scale.label()),
                            );
                        }
                        options.into_any_element()
                    },
                    theme,
                )),
            )
            .child(
                section_card(
                    "gamepad.svg",
                    "Controller & Startup",
                    "Gamepad & Sync".into(),
                    theme,
                )
                .child(display_setting_row(
                    "gamepad.svg",
                    "Controller Glyph Style",
                    "Button labels shown in control hints",
                    action_btn(
                        focus == Some(scales + 1),
                        "cycle-glyph-style",
                        cfg.display.glyph_style.label(),
                        theme.bg_card,
                        cx.listener(|this, _ev, _w, cx| {
                            let _ = this.store.update_config(|c| {
                                c.display.glyph_style = c.display.glyph_style.next();
                            });
                            cx.notify();
                        }),
                        theme,
                    ),
                    theme,
                ))
                .child(display_setting_row(
                    "icon-sync.svg",
                    "Auto-sync Libraries",
                    "Refresh storefront libraries when the launcher starts",
                    action_btn(
                        focus == Some(scales + 2),
                        "toggle-auto-sync",
                        if cfg.display.auto_sync_on_startup {
                            "Enabled"
                        } else {
                            "Disabled"
                        },
                        if cfg.display.auto_sync_on_startup {
                            theme.accent_blue
                        } else {
                            theme.bg_card
                        },
                        cx.listener(|this, _ev, _w, cx| {
                            let _ = this.store.update_config(|c| {
                                c.display.auto_sync_on_startup =
                                    !c.display.auto_sync_on_startup;
                            });
                            cx.notify();
                        }),
                        theme,
                    ),
                    theme,
                )),
            )
            .into_any_element()
    }
}

fn display_setting_row(
    icon: &str,
    title: &str,
    description: &str,
    control: AnyElement,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(theme.s(12.0))
        .p(theme.s(14.0))
        .rounded(theme.s(16.0))
        .bg(theme.bg_card)
        .border(px(1.6))
        .border_color(theme.border_subtle)
        .child(
            div()
                .p(theme.s(9.0))
                .rounded(theme.s(12.0))
                .bg(theme.bg_elevated)
                .border(px(1.6))
                .border_color(theme.border_subtle)
                .child(
                    svg()
                        .flex_shrink_0()
                        .path(icon)
                        .size(theme.s(17.0))
                        .text_color(theme.accent_blue),
                ),
        )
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
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(theme.s(11.0))
                        .text_color(theme.text_secondary)
                        .child(description.to_string()),
                ),
        )
        .child(control)
        .into_any_element()
}

fn settings_header(
    icon: &str,
    title: &str,
    subtitle: &str,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(theme.s(14.0))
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
                        .path(icon)
                        .size(theme.s(22.0))
                        .text_color(theme.accent_blue),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.s(3.0))
                .child(
                    div()
                        .text_size(theme.s(22.0))
                        .line_height(theme.s(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(theme.s(13.0))
                        .line_height(theme.s(15.0))
                        .text_color(theme.text_secondary)
                        .child(subtitle.to_string()),
                ),
        )
        .into_any_element()
}

fn section_card(icon: &str, title: &str, badge: String, theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.s(14.0))
        .p(theme.s(18.0))
        .rounded(theme.s(18.0))
        .bg(theme.bg_elevated)
        .border(px(1.6))
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(theme.s(12.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme.s(10.0))
                        .child(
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
                                        .text_color(theme.accent_blue),
                                ),
                        )
                        .child(
                            div()
                                .text_size(theme.s(17.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(title.to_string()),
                        ),
                )
                .child(
                    div()
                        .px(theme.s(10.0))
                        .py(theme.s(4.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_card)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .text_size(theme.s(11.0))
                        .text_color(theme.text_secondary)
                        .child(badge),
                ),
        )
}

fn auth_badge(state: &AuthState, username: Option<&str>) -> String {
    match state {
        AuthState::Authenticated => match username {
            Some(u) => format!("Signed in as {u}"),
            None => "Authenticated".to_string(),
        },
        AuthState::SignedOut => "Signed out".to_string(),
        AuthState::Error(e) => format!("Error: {e}"),
    }
}

fn action_btn(
    focused: bool,
    id: &str,
    label: &str,
    bg: gpui::Rgba,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    theme: &Theme,
) -> AnyElement {
    let base_bg = if bg == theme.bg_card {
        theme.bg_button
    } else {
        bg
    };
    let is_danger = base_bg == theme.accent_red;
    let hover_bg = if is_danger {
        gpui::rgba(0xef444433)
    } else {
        theme.bg_button_hover
    };
    let hover_border = if is_danger {
        theme.accent_red
    } else {
        theme.accent_blue
    };
    div()
        .id(SharedString::from(id.to_string()))
        .px(theme.s(16.0))
        .py(theme.s(8.0))
        .rounded(px(9999.0))
        .bg(base_bg)
        .border(px(1.6))
        .border_color(if focused {
            theme.border_focus
        } else {
            theme.border_subtle
        })
        .cursor_pointer()
        .text_size(theme.s(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_click(on_click)
        .child(label.to_string())
        .into_any_element()
}

fn editable_field(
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
        .flex_col()
        .gap(theme.s(4.0))
        .child(
            div()
                .text_size(theme.s(12.0))
                .text_color(theme.text_secondary)
                .child(label.to_string()),
        )
        .child(
            div()
                .id(SharedString::from(id.to_string()))
                .px(theme.s(14.0))
                .py(theme.s(10.0))
                .rounded(theme.s(12.0))
                .bg(theme.bg_card)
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
        )
        .into_any_element()
}
