use crate::app::LauncherApp;
use crate::state::{ActiveModal, ShutdownOption};
use crate::text_input::TextFieldId;
use crate::theme::Theme;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, svg,
};
use launcher_core::Storefront;
use launcher_input::InputMode;
use launcher_runner::PowerAction;

impl LauncherApp {
    pub fn render_shutdown_modal(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let caps = self.power_caps;
        let show_focus = true;

        let mut list = div()
            .flex()
            .flex_col()
            .gap(theme.s(8.0))
            .w_full();

        for (idx, opt) in ShutdownOption::ALL.iter().enumerate() {
            let enabled = match opt {
                ShutdownOption::Sleep => caps.can_sleep,
                ShutdownOption::Restart => caps.can_restart,
                ShutdownOption::Shutdown => caps.can_shutdown,
                ShutdownOption::ExitToDesktop | ShutdownOption::Cancel => true,
            };
            let focused = show_focus && self.modal_focus_idx == idx;
            let opt_copy = *opt;
            let destructive = matches!(opt, ShutdownOption::Shutdown | ShutdownOption::Restart);

            let text_color = if !enabled {
                theme.text_muted
            } else if destructive {
                theme.accent_red
            } else {
                theme.text_primary
            };
            let icon_color = if !enabled {
                theme.text_muted
            } else if destructive {
                theme.accent_red
            } else if matches!(opt, ShutdownOption::Cancel) {
                theme.text_secondary
            } else {
                theme.text_primary
            };
            let icon_path = match opt {
                ShutdownOption::ExitToDesktop => "icon-exit.svg",
                ShutdownOption::Sleep => "icon-moon.svg",
                ShutdownOption::Restart => "icon-restart.svg",
                ShutdownOption::Shutdown => "power.svg",
                ShutdownOption::Cancel => "icon-close.svg",
            };
            let description = match opt {
                ShutdownOption::ExitToDesktop => "Close the launcher and return to desktop",
                ShutdownOption::Sleep => "Suspend the system",
                ShutdownOption::Restart => "Reboot the system",
                ShutdownOption::Shutdown => "Power off the system",
                ShutdownOption::Cancel => "Return to the launcher",
            };

            let mut item = div()
                .id(SharedString::from(format!("shutdown-opt-{idx}")))
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(12.0))
                .px(theme.s(16.0))
                .py(theme.s(12.0))
                .rounded(theme.s(16.0))
                .bg(theme.bg_button)
                .border(px(1.6))
                .border_color(if focused {
                    theme.border_focus
                } else {
                    theme.border_subtle
                })
                .opacity(if enabled { 1.0 } else { 0.45 })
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
                                .path(icon_path)
                                .size(theme.s(18.0))
                                .text_color(icon_color),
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
                                .text_size(theme.s(15.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(text_color)
                                .child(opt.label()),
                        )
                        .child(
                            div()
                                .text_size(theme.s(11.0))
                                .text_color(theme.text_secondary)
                                .child(description),
                        ),
                );

            if !enabled {
                item = item.child(
                    div()
                        .px(theme.s(10.0))
                        .py(theme.s(4.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_elevated)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .text_size(theme.s(11.0))
                        .text_color(theme.text_muted)
                        .child("Unavailable"),
                );
            } else {
                item = item
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.bg_button_hover).border_color(theme.accent_blue))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                        this.activate_shutdown_option(opt_copy, cx);
                    }));
            }

            list = list.child(item);
        }

        div()
            .id("shutdown-backdrop")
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
            .occlude()
            .child(
                div()
                    .w(theme.s(460.0))
                    .max_w_full()
                    .p(theme.s(24.0))
                    .rounded(theme.s(24.0))
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(theme.s(18.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(theme.s(12.0))
                            .child(
                                div()
                                    .p(theme.s(11.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.bg_card)
                                    .border(px(1.6))
                                    .border_color(theme.border_subtle)
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("power.svg")
                                            .size(theme.s(22.0))
                                            .text_color(theme.accent_red),
                                    ),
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
                                            .child("Power Menu"),
                                    )
                                    .child(
                                        div()
                                            .text_size(theme.s(13.0))
                                            .text_color(theme.text_secondary)
                                            .child("Choose what to do next"),
                                    ),
                            ),
                    )
                    .child(list),
            )
            .into_any_element()
    }

    pub fn render_shutdown_confirm_modal(
        &self,
        action: PowerAction,
        cx: &mut Context<Self>,
        theme: &Theme,
    ) -> AnyElement {
        let running_games = self.store.playtime().active_sessions().len();
        let active_dl = self.store.has_active_non_steam_download();

        let reason = match (running_games > 0, active_dl) {
            (true, true) => {
                "A game is currently running and a download is in progress."
            }
            (true, false) => "A game session is currently running.",
            (false, true) => "A non-Steam download is currently active.",
            (false, false) => "Are you sure you want to continue?",
        };

        let show_focus = true;

        div()
            .id("shutdown-confirm-backdrop")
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
            .occlude()
            .child(
                div()
                    .w(theme.s(500.0))
                    .max_w_full()
                    .p(theme.s(24.0))
                    .rounded(theme.s(24.0))
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.accent_amber)
                    .flex()
                    .flex_col()
                    .gap(theme.s(18.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(theme.s(12.0))
                            .child(
                                div()
                                    .p(theme.s(11.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.bg_card)
                                    .border(px(1.6))
                                    .border_color(theme.border_subtle)
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("power.svg")
                                            .size(theme.s(22.0))
                                            .text_color(theme.accent_amber),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(theme.s(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.accent_amber)
                                    .child(format!("Confirm {}", action.label())),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme.s(14.0))
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "{reason} Proceeding may interrupt progress or lose unsaved game data."
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(theme.s(12.0))
                            .child(
                                div()
                                    .id("confirm-power-cancel")
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(theme.s(8.0))
                                    .px(theme.s(18.0))
                                    .py(theme.s(10.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.bg_button)
                                    .border(px(1.6))
                                    .border_color(if show_focus && self.modal_focus_idx == 0 {
                                        theme.border_focus
                                    } else {
                                        theme.border_subtle
                                    })
                                    .cursor_pointer()
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .hover(|s| s.bg(theme.bg_button_hover).border_color(theme.accent_blue))
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.modal = ActiveModal::ShutdownMenu;
                                        this.modal_focus_idx = 0;
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("icon-close.svg")
                                            .size(theme.s(15.0))
                                            .text_color(theme.text_secondary),
                                    )
                                    .child("Cancel"),
                            )
                            .child(
                                div()
                                    .id("confirm-power-proceed")
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(theme.s(8.0))
                                    .px(theme.s(20.0))
                                    .py(theme.s(10.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.accent_red)
                                    .border(px(1.6))
                                    .border_color(if show_focus && self.modal_focus_idx == 1 {
                                        theme.border_focus
                                    } else {
                                        theme.accent_red
                                    })
                                    .cursor_pointer()
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(0xffffff))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        this.run_power_action(action, cx);
                                    }))
                                    .child(
                                        svg()
                                            .flex_shrink_0()
                                            .path("power.svg")
                                            .size(theme.s(15.0))
                                            .text_color(gpui::rgb(0xffffff)),
                                    )
                                    .child(action.label()),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub fn render_auth_prompt_modal(
        &self,
        storefront: Storefront,
        cx: &mut Context<Self>,
        theme: &Theme,
    ) -> AnyElement {
        let code_focused = self.text_fields.is_active(TextFieldId::AuthCode);
        let instructions = match storefront {
            Storefront::Gog => {
                "Sign in on the opened GOG page, then paste either the full redirect URL or the `code=` parameter below (Ctrl+V)."
            }
            Storefront::Epic => {
                "Sign in on the opened Epic page, copy the `authorizationCode` value, and paste it below (Ctrl+V)."
            }
            Storefront::Steam => "",
        };

        let display_val = if self.settings_draft.auth_code_input.is_empty() {
            if code_focused {
                "|".to_string()
            } else {
                "Click and paste authorization code (Ctrl+V)...".to_string()
            }
        } else if code_focused {
            format!("{}|", self.settings_draft.auth_code_input)
        } else {
            self.settings_draft.auth_code_input.clone()
        };

        div()
            .id("auth-prompt-backdrop")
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
                    .w(theme.s(560.0))
                    .max_w_full()
                    .p(theme.s(24.0))
                    .rounded(theme.s(14.0))
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(theme.s(16.0))
                    .child(
                        div()
                            .text_size(theme.s(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(format!("{} Sign-In", storefront.display_name())),
                    )
                    .child(
                        div()
                            .text_size(theme.s(13.0))
                            .text_color(theme.text_secondary)
                            .child(instructions),
                    )
                    .child(
                        div()
                            .id("auth-code-input-box")
                            .p(theme.s(12.0))
                            .rounded(theme.s(8.0))
                            .bg(theme.bg_button)
                            .border(px(1.6))
                            .border_color(if code_focused {
                                theme.border_focus
                            } else {
                                theme.border_subtle
                            })
                            .cursor_pointer()
                            .text_size(theme.s(13.0))
                            .text_color(if self.settings_draft.auth_code_input.is_empty() {
                                theme.text_muted
                            } else {
                                theme.text_primary
                            })
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.text_fields.focus(TextFieldId::AuthCode);
                                cx.notify();
                            }))
                            .child(display_val),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(theme.s(12.0))
                            .child(
                                div()
                                    .id("auth-cancel-btn")
                                    .px(theme.s(16.0))
                                    .py(theme.s(10.0))
                                    .rounded(theme.s(8.0))
                                    .bg(theme.bg_button)
                                    .cursor_pointer()
                                    .text_size(theme.s(14.0))
                                    .text_color(theme.text_secondary)
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.text_fields.blur();
                                        this.modal = ActiveModal::None;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            )
                            .child(
                                div()
                                    .id("auth-submit-btn")
                                    .px(theme.s(20.0))
                                    .py(theme.s(10.0))
                                    .rounded(theme.s(8.0))
                                    .bg(theme.accent_blue)
                                    .cursor_pointer()
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(0xffffff))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        this.submit_auth_code(storefront, cx);
                                    }))
                                    .child("Authenticate"),
                            ),
                    ),
            )
            .into_any_element()
    }
}
