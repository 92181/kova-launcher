use crate::app::LauncherApp;
use crate::state::{ format_bytes, format_eta, format_speed };
use crate::theme::Theme;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement,
    Context,
    FontWeight,
    InteractiveElement,
    IntoElement,
    ParentElement,
    SharedString,
    StatefulInteractiveElement,
    Styled,
    Window,
    div,
    px,
    svg,
};
use launcher_core::{ DownloadStatus, DownloadTask, Storefront };
use launcher_stores::query_disk_space;

impl LauncherApp {
    pub fn render_downloads_screen(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        theme: &Theme
    ) -> AnyElement {
        let tasks = self.store.list_download_tasks();
        let active_or_queued: Vec<DownloadTask> = tasks
            .iter()
            .filter(|t| !matches!(t.status, DownloadStatus::Completed))
            .cloned()
            .collect();
        let completed: Vec<DownloadTask> = tasks
            .iter()
            .filter(|t| matches!(t.status, DownloadStatus::Completed))
            .cloned()
            .collect();

        let cfg = self.store.config();
        let mut disk_paths = vec![
            cfg.gog.default_install_dir.clone(),
            cfg.epic.default_install_dir.clone()
        ];
        let steam = launcher_stores::SteamAdapter::new(self.store.clone());
        disk_paths.extend(steam.discover_library_folders());
        let disk_info = query_disk_space(&disk_paths);

        let controller_focus = if self.nav_focus_active() {
            Some(self.downloads_focus_idx)
        } else {
            None
        };
        let mut action_index = 0usize;
        let mut content = div()
            .id("downloads-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .gap(theme.s(18.0));

        content = content.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(12.0))
                .child(
                    div()
                        .p(theme.s(10.0))
                        .rounded(px(9999.0))
                        .bg(theme.accent_blue_soft)
                        .border(px(1.6))
                        .border_color(theme.accent_blue)
                        .child(
                            svg()
                                .flex_shrink_0()
                                .path("icon-downloads.svg")
                                .size(theme.s(22.0))
                                .text_color(theme.accent_blue)
                        )
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.s(3.0))
                        .child(
                            div()
                                .text_size(theme.s(24.0))
                                .line_height(theme.s(26.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child("Downloads")
                        )
                        .child(
                            div()
                                .text_size(theme.s(13.0))
                                .line_height(theme.s(15.0))
                                .text_color(theme.text_secondary)
                                .child("Track active installs and launch completed history")
                        )
                )
        );

        content = content.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(10.0))
                .child(
                    div()
                        .text_size(theme.s(17.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child("Active & Queued")
                )
                .child(
                    div()
                        .px(theme.s(9.0))
                        .py(theme.s(2.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_card)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .text_size(theme.s(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_secondary)
                        .child(active_or_queued.len().to_string())
                )
        );

        if active_or_queued.is_empty() {
            content = content.child(
                div()
                    .p(theme.s(24.0))
                    .rounded(theme.s(16.0))
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .text_size(theme.s(14.0))
                    .text_color(theme.text_secondary)
                    .child(
                        "No active downloads. Install any game from the Library to track progress here."
                    )
            );
        } else {
            for task in &active_or_queued {
                let action_count = if task.is_read_only { 1 } else { 2 };
                let start = action_index;
                let is_focused = controller_focus
                    .is_some_and(|focus| focus >= start && focus < start + action_count);
                let open_focused = task.is_read_only && controller_focus == Some(start);
                let toggle_focused = !task.is_read_only && controller_focus == Some(start);
                let cancel_focused = !task.is_read_only && controller_focus == Some(start + 1);
                action_index += action_count;
                content = content.child(self.render_download_card(
                    task,
                    is_focused,
                    open_focused,
                    toggle_focused,
                    cancel_focused,
                    cx,
                    theme,
                ));
            }
        }

        content = content.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(10.0))
                .pt(theme.s(8.0))
                .child(
                    div()
                        .text_size(theme.s(17.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child("Completed / Recent History")
                )
                .child(
                    div()
                        .px(theme.s(9.0))
                        .py(theme.s(2.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_card)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .text_size(theme.s(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_secondary)
                        .child(completed.len().to_string())
                )
        );

        if completed.is_empty() {
            content = content.child(
                div()
                    .p(theme.s(22.0))
                    .rounded(theme.s(16.0))
                    .bg(theme.bg_surface)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .text_size(theme.s(13.0))
                    .text_color(theme.text_muted)
                    .child("Completed installs will appear here for one-click launch.")
            );
        } else {
            for task in &completed {
                let gid = task.game_id.clone();
                let tid = task.task_id.clone();
                let launch_focused = controller_focus == Some(action_index);
                let clear_focused = controller_focus == Some(action_index + 1);
                let card_focused = launch_focused || clear_focused;
                action_index += 2;
                content = content.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .p(theme.s(16.0))
                        .rounded(theme.s(16.0))
                        .bg(theme.bg_surface)
                        .border(px(1.6))
                        .border_color(if card_focused {
                            theme.border_focus
                        } else {
                            theme.border_subtle
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(theme.s(2.0))
                                .child(
                                    div()
                                        .text_size(theme.s(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(task.title.clone())
                                )
                                .child(
                                    div()
                                        .text_size(theme.s(12.0))
                                        .text_color(theme.accent_green)
                                        .child(
                                            format!(
                                                "{} • Completed ({})",
                                                task.storefront.display_name(),
                                                format_bytes(
                                                    task.total_bytes.max(task.downloaded_bytes)
                                                )
                                            )
                                        )
                                )
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(theme.s(8.0))
                                .child(
                                    div()
                                        .id(
                                            SharedString::from(
                                                format!("dl-launch-{}", task.task_id)
                                            )
                                        )
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(theme.s(6.0))
                                        .px(theme.s(14.0))
                                        .py(theme.s(7.0))
                                        .rounded(px(9999.0))
                                        .bg(theme.accent_green)
                                        .cursor_pointer()
                                        .text_size(theme.s(13.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(gpui::rgb(0xffffff))
                                        .when(launch_focused, |el| {
                                            el.shadow(focus_shadow(theme))
                                        })
                                        .on_click(
                                            cx.listener(move |this, _ev, _w, cx| {
                                                this.launch_game(gid.clone(), cx);
                                            })
                                        )
                                        .child(
                                            svg()
                                                .flex_shrink_0()
                                                .path("icon-play.svg")
                                                .size(theme.s(15.0))
                                                .text_color(gpui::rgb(0xffffff))
                                        )
                                        .child("Launch")
                                )
                                .child(
                                    div()
                                        .id(
                                            SharedString::from(format!("dl-clear-{}", task.task_id))
                                        )
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(theme.s(6.0))
                                        .px(theme.s(12.0))
                                        .py(theme.s(7.0))
                                        .rounded(px(9999.0))
                                        .bg(theme.bg_button)
                                        .cursor_pointer()
                                        .text_size(theme.s(13.0))
                                        .text_color(theme.text_secondary)
                                        .when(clear_focused, |el| {
                                            el.shadow(focus_shadow(theme))
                                        })
                                        .on_click(
                                            cx.listener(move |this, _ev, _w, cx| {
                                                let _ = this.store.remove_download_task(&tid);
                                                cx.notify();
                                            })
                                        )
                                        .child(
                                            svg()
                                                .flex_shrink_0()
                                                .path("icon-close.svg")
                                                .size(theme.s(14.0))
                                                .text_color(theme.text_secondary)
                                        )
                                        .child("Clear")
                                )
                        )
                );
            }
        }

        // Disk space footer
        let mut disk_chips = div().flex().flex_row().flex_wrap().gap(theme.s(10.0));
        for d in disk_info {
            disk_chips = disk_chips.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.s(2.0))
                    .px(theme.s(14.0))
                    .py(theme.s(9.0))
                    .rounded(theme.s(12.0))
                    .bg(theme.bg_elevated)
                    .border(px(1.6))
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(theme.s(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format!("{}", d.path.display()))
                    )
                    .child(
                        div()
                            .text_size(theme.s(11.0))
                            .text_color(theme.text_secondary)
                            .child(
                                format!(
                                    "{} free / {}",
                                    format_bytes(d.available_bytes),
                                    format_bytes(d.total_bytes)
                                )
                            )
                    )
            );
        }

        let disk_row = div()
            .flex()
            .flex_col()
            .gap(theme.s(10.0))
            .p(theme.s(16.0))
            .rounded(theme.s(16.0))
            .bg(theme.bg_surface)
            .border(px(1.6))
            .border_color(theme.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(8.0))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-drive.svg")
                            .size(theme.s(17.0))
                            .text_color(theme.accent_blue)
                    )
                    .child(
                        div()
                            .text_size(theme.s(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child("Storage")
                    )
            )
            .child(disk_chips);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(theme.s(14.0))
            .child(content)
            .child(disk_row)
            .into_any_element()
    }

    fn render_download_card(
        &self,
        task: &DownloadTask,
        is_focused: bool,
        open_focused: bool,
        toggle_focused: bool,
        cancel_focused: bool,
        cx: &mut Context<Self>,
        theme: &Theme
    ) -> AnyElement {
        let ratio = task.progress_ratio();
        let pct = (ratio * 100.0).round() as u32;
        let status_text = match &task.status {
            DownloadStatus::Queued => "Queued".to_string(),
            DownloadStatus::Active =>
                format!(
                    "{pct}% • {} / {} • {} • ETA {}",
                    format_bytes(task.downloaded_bytes),
                    format_bytes(task.total_bytes),
                    format_speed(task.speed_bps),
                    format_eta(task.eta_seconds)
                ),
            DownloadStatus::Paused =>
                format!(
                    "Paused ({pct}%) • {} / {}",
                    format_bytes(task.downloaded_bytes),
                    format_bytes(task.total_bytes)
                ),
            DownloadStatus::Failed(err) => format!("Failed: {err}"),
            DownloadStatus::Completed => "Completed".to_string(),
        };

        let mut controls = div().flex().flex_row().items_center().gap(theme.s(8.0));
        if task.is_read_only {
            controls = controls.child(
                div()
                    .id(SharedString::from(format!("dl-steam-open-{}", task.task_id)))
                    .px(theme.s(14.0))
                    .py(theme.s(6.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_button)
                    .cursor_pointer()
                    .text_size(theme.s(12.0))
                    .text_color(theme.accent_blue)
                    .when(open_focused, |el| el.shadow(focus_shadow(theme)))
                    .on_click(
                        cx.listener(|this, _ev, _w, cx| {
                            let _ =
                                launcher_stores::SteamAdapter::open_steam_uri(
                                    "steam://open/downloads"
                                );
                            this.push_toast("Opened Steam Downloads", false, cx);
                        })
                    )
                    .child("Open in Steam")
            );
        } else {
            let tid_pause = task.task_id.clone();
            let tid_cancel = task.task_id.clone();
            let is_paused = matches!(
                task.status,
                DownloadStatus::Paused | DownloadStatus::Failed(_)
            );
            controls = controls
                .child(
                    div()
                        .id(SharedString::from(format!("dl-toggle-{}", task.task_id)))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme.s(6.0))
                        .px(theme.s(12.0))
                        .py(theme.s(6.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_button)
                        .cursor_pointer()
                        .text_size(theme.s(12.0))
                        .text_color(theme.text_primary)
                        .when(toggle_focused, |el| el.shadow(focus_shadow(theme)))
                        .on_click(
                            cx.listener(move |this, _ev, _w, cx| {
                                if is_paused {
                                    this.resume_download(tid_pause.clone(), cx);
                                } else {
                                    this.pause_download(tid_pause.clone(), cx);
                                }
                            })
                        )
                        .child(
                            svg()
                                .flex_shrink_0()
                                .path(if is_paused { "icon-play.svg" } else { "icon-pause.svg" })
                                .size(theme.s(14.0))
                                .text_color(theme.text_primary)
                        )
                        .child(if is_paused { "Resume" } else { "Pause" })
                )
                .child(
                    div()
                        .id(SharedString::from(format!("dl-cancel-{}", task.task_id)))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme.s(6.0))
                        .px(theme.s(12.0))
                        .py(theme.s(6.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_button)
                        .cursor_pointer()
                        .text_size(theme.s(12.0))
                        .text_color(theme.accent_red)
                        .when(cancel_focused, |el| el.shadow(focus_shadow(theme)))
                        .on_click(
                            cx.listener(move |this, _ev, _w, cx| {
                                this.cancel_download(tid_cancel.clone(), cx);
                            })
                        )
                        .child(
                            svg()
                                .flex_shrink_0()
                                .path("icon-close.svg")
                                .size(theme.s(14.0))
                                .text_color(theme.accent_red)
                        )
                        .child("Cancel")
                );
        }

        div()
            .flex()
            .flex_col()
            .gap(theme.s(12.0))
            .p(theme.s(18.0))
            .rounded(theme.s(16.0))
            .bg(theme.bg_surface)
            .border_2()
            .border_color(if is_focused { theme.border_focus } else { theme.border_subtle })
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
                            .gap(theme.s(3.0))
                            .child(
                                div()
                                    .text_size(theme.s(17.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text_primary)
                                    .child(task.title.clone())
                            )
                            .child(
                                div()
                                    .text_size(theme.s(12.0))
                                    .text_color(theme.text_secondary)
                                    .child(
                                        format!(
                                            "{} • {}",
                                            if task.storefront == Storefront::Steam {
                                                "Steam (Client Managed)"
                                            } else {
                                                task.storefront.display_name()
                                            },
                                            status_text
                                        )
                                    )
                            )
                    )
                    .child(controls)
            )
            .child(
                div()
                    .w_full()
                    .h(theme.s(10.0))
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
                            .bg(theme.accent_blue)
                    )
            )
            .into_any_element()
    }
}

fn focus_shadow(theme: &Theme) -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow::new(px(0.0), px(0.0), theme.border_focus.into())
        .spread_radius(px(2.5))]
}
