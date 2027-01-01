use crate::app::LauncherApp;
use crate::theme::Theme;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, svg,
};

impl LauncherApp {
    pub fn render_onboarding_screen(&self, cx: &mut Context<Self>, theme: &Theme) -> AnyElement {
        let installing = self.settings_draft.installing_tool.is_some();
        let statuses = self.settings_draft.cli_tool_statuses.as_ref();
        let all_installed = statuses
            .map(|list| !list.is_empty() && list.iter().all(|status| status.path.is_some()))
            .unwrap_or(false);

        let mut dependencies = div().flex().flex_col().gap(theme.s(8.0)).w_full();
        if let Some(list) = statuses {
            for status in list {
                let installed = status.path.is_some();
                dependencies = dependencies.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(theme.s(14.0))
                        .py(theme.s(10.0))
                        .rounded(theme.s(12.0))
                        .bg(theme.bg_card)
                        .child(
                            div()
                                .text_size(theme.s(14.0))
                                .text_color(theme.text_primary)
                                .child(status.kind.display_name()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(theme.s(6.0))
                                .child(
                                    div()
                                        .w(theme.s(8.0))
                                        .h(theme.s(8.0))
                                        .rounded(px(9999.0))
                                        .bg(if installed {
                                            theme.accent_green
                                        } else {
                                            theme.text_muted
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(theme.s(12.0))
                                        .text_color(if installed {
                                            theme.accent_green
                                        } else {
                                            theme.text_secondary
                                        })
                                        .child(if installed {
                                            "Installed"
                                        } else {
                                            "Not installed"
                                        }),
                                ),
                        ),
                );
            }
        } else {
            dependencies = dependencies.child(
                div()
                    .text_size(theme.s(13.0))
                    .text_color(theme.text_secondary)
                    .child("Checking installed dependencies..."),
            );
        }

        let install_label = if installing {
            "Installing..."
        } else if all_installed {
            "Continue"
        } else {
            "Install Dependencies"
        };

        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p(theme.s(24.0))
            .bg(theme.bg_base)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.s(18.0))
                    .w_full()
                    .max_w(px(620.0))
                    .p(theme.s(28.0))
                    .rounded(theme.s(24.0))
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(theme.s(12.0))
                            .child(
                                svg()
                                    .flex_shrink_0()
                                    .path("kova-logo.svg")
                                    .size(theme.s(36.0))
                                    .text_color(theme.accent_blue),
                            )
                            .child(
                                div()
                                    .text_size(theme.s(24.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text_primary)
                                    .child("Welcome to Kova Launcher"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme.s(14.0))
                            .text_color(theme.text_secondary)
                            .child(
                                "Install the helper tools Kova uses for GOG, Epic, and Proton. You can change these later in Settings → Storage & CLI Tools.",
                            ),
                    )
                    .child(dependencies)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(theme.s(10.0))
                            .child(
                                div()
                                    .id("onboarding-skip-btn")
                                    .px(theme.s(18.0))
                                    .py(theme.s(10.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.bg_button)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_button_hover))
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_secondary)
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.finish_onboarding(
                                            Some(
                                                "You can install dependencies later in Settings → Storage & CLI Tools",
                                            ),
                                            cx,
                                        );
                                    }))
                                    .child("Skip for Now"),
                            )
                            .child(
                                div()
                                    .id("onboarding-install-btn")
                                    .px(theme.s(20.0))
                                    .py(theme.s(10.0))
                                    .rounded(px(9999.0))
                                    .bg(theme.accent_blue)
                                    .cursor_pointer()
                                    .when(installing, |el| el.opacity(0.6))
                                    .hover(|s| s.opacity(0.9))
                                    .text_size(theme.s(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(0xffffff))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        if installing {
                                            return;
                                        }
                                        if all_installed {
                                            this.finish_onboarding(
                                                Some(
                                                    "You can change dependencies later in Settings → Storage & CLI Tools",
                                                ),
                                                cx,
                                            );
                                        } else {
                                            this.install_missing_dependencies(cx);
                                        }
                                    }))
                                    .child(install_label),
                            ),
                    ),
            )
            .into_any_element()
    }
}
