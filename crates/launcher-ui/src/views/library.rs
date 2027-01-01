use crate::app::LauncherApp;
use crate::state::{ActiveModal, LIBRARY_DROPDOWN_FILTERS, LibraryToolbarItem};
use crate::text_input::TextFieldId;
use crate::theme::Theme;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement,
    Context,
    FontWeight,
    InteractiveElement,
    IntoElement,
    ObjectFit,
    ParentElement,
    SharedString,
    StatefulInteractiveElement,
    Styled,
    StyledImage,
    Window,
    deferred,
    div,
    img,
    px,
    svg,
};
use launcher_core::{ GameRecord, LibraryFilter, Storefront };
use launcher_input::InputMode;

impl LauncherApp {
    pub fn render_library_screen(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        theme: &Theme
    ) -> AnyElement {
        let viewport_w = f32::from(window.viewport_size().width);
        let cols = compute_grid_columns(viewport_w, theme.scale);
        let total = self.filtered_games.len();
        self.grid.set_layout(total, cols);

        let content_w = (viewport_w - 44.0 * theme.scale).max(120.0);
        let gaps = 16.0 * theme.scale * (cols.saturating_sub(1) as f32);
        let card_w = ((content_w - gaps) / cols as f32).max(120.0);
        let card_height = px(card_w * 482.0 / 342.0);

        let filter_bar = self.render_filter_bar(cx, theme, viewport_w < 760.0 * theme.scale);
        let grid_body = self.render_game_grid(cx, theme, cols, px(card_w), card_height);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(theme.s(14.0))
            .child(filter_bar)
            .child(grid_body)
            .into_any_element()
    }

    fn render_filter_bar(&self, cx: &mut Context<Self>, theme: &Theme, compact: bool) -> AnyElement {
        let active_filter = self.query.filter;
        let search_focused = self.text_fields.is_active(TextFieldId::LibrarySearch);
        let nav_focus = self.nav_focus_active();
        let toolbar_focus = if nav_focus {
            self.library_toolbar_focus
        } else {
            None
        };

        let mut tabs_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(theme.s(8.0))
            .when(compact, |el| el.w_full());
        for filter in [
            LibraryFilter::All,
            LibraryFilter::Installed,
            LibraryFilter::Favorites,
        ] {
            let selected = filter == active_filter;
            let focused = toolbar_focus == Some(LibraryToolbarItem::from_filter(filter));
            tabs_row = tabs_row.child(
                div()
                    .id(SharedString::from(format!("filter-{}", filter.label())))
                    .when(compact, |el| el.flex().flex_row().flex_1().items_center().justify_center())
                    .px(if compact { theme.s(10.0) } else { theme.s(14.0) })
                    .py(theme.s(7.0))
                    .rounded(px(9999.0))
                    .border(px(1.6))
                    .border_color(if focused {
                        theme.border_focus
                    } else if selected {
                        theme.accent_blue
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .bg(if selected { theme.accent_blue } else { theme.bg_button })
                    .text_color(
                        if selected {
                            gpui::rgb(0xffffff).into()
                        } else {
                            theme.text_secondary
                        }
                    )
                    .text_size(theme.s(14.0))
                    .font_weight(if selected { FontWeight::BOLD } else { FontWeight::MEDIUM })
                    .hover(|s| {
                        s.bg(if selected { theme.accent_blue } else { theme.bg_button_hover })
                    })
                    .on_click(
                        cx.listener(move |this, _ev, _w, cx| {
                            this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                            this.library_toolbar_focus = None;
                            this.set_filter(filter, cx);
                        })
                    )
                    .child(filter.label())
            );
        }

        let dropdown_filters = LIBRARY_DROPDOWN_FILTERS;
        let dropdown_selected = dropdown_filters
            .into_iter()
            .find(|f| *f == active_filter);
        let dropdown_label = dropdown_selected
            .map(|f| f.label())
            .unwrap_or("Store / Status");
        let dropdown_active = dropdown_selected.is_some() || self.library_filter_menu_open;
        let dropdown_focused = toolbar_focus == Some(LibraryToolbarItem::Dropdown);

        let mut dropdown = div()
            .relative()
            .when(compact, |el| el.flex_1())
            .child(
                div()
                    .id("library-filter-dropdown")
                    .flex()
                    .flex_row()
                    .items_center()
                    .when(compact, |el| el.w_full().justify_center())
                    .gap(theme.s(8.0))
                    .px(theme.s(14.0))
                    .py(theme.s(7.0))
                    .rounded(px(9999.0))
                    .border(px(1.6))
                    .border_color(if dropdown_focused {
                        theme.border_focus
                    } else if dropdown_selected.is_some() {
                        theme.accent_blue
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .bg(if dropdown_active {
                        theme.bg_button_hover
                    } else {
                        theme.bg_button
                    })
                    .text_size(theme.s(14.0))
                    .font_weight(if dropdown_active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if dropdown_active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    })
                    .hover(|s| s.bg(theme.bg_button_hover))
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                        this.library_toolbar_focus = None;
                        let opening = !this.library_filter_menu_open;
                        this.library_filter_menu_open = opening;
                        if opening {
                            this.library_filter_menu_focus = LIBRARY_DROPDOWN_FILTERS
                                .iter()
                                .position(|filter| *filter == this.query.filter)
                                .unwrap_or(0);
                        }
                        cx.notify();
                    }))
                    .child(dropdown_label)
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("dropdown-arrow.svg")
                            .size(theme.s(14.0))
                            .text_color(if dropdown_active {
                                theme.text_primary
                            } else {
                                theme.text_secondary
                            })
                    ),
            );

        if self.library_filter_menu_open {
            let mut menu = div()
                .absolute()
                .top_full()
                .left_0()
                .mt(theme.s(6.0))
                .w(theme.s(210.0))
                .flex()
                .flex_col()
                .gap(theme.s(4.0))
                .p(theme.s(6.0))
                .rounded(theme.s(12.0))
                .bg(theme.bg_elevated)
                .border(px(1.6))
                .border_color(theme.border_subtle)
                .occlude();
            for (menu_idx, filter) in dropdown_filters.into_iter().enumerate() {
                let selected = filter == active_filter;
                let menu_focused =
                    nav_focus && self.library_filter_menu_focus == menu_idx;
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!(
                            "filter-menu-{}",
                            filter.label()
                        )))
                        .px(theme.s(12.0))
                        .py(theme.s(8.0))
                        .rounded(theme.s(8.0))
                        .border(px(1.6))
                        .border_color(if menu_focused {
                            theme.border_focus
                        } else {
                            gpui::rgba(0x00000000)
                        })
                        .cursor_pointer()
                        .bg(if selected {
                            theme.accent_blue
                        } else {
                            gpui::rgba(0x00000000)
                        })
                        .text_size(theme.s(13.0))
                        .font_weight(if selected {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if selected {
                            gpui::rgb(0xffffff).into()
                        } else {
                            theme.text_primary
                        })
                        .hover(|s| s.bg(theme.bg_button_hover))
                        .on_click(cx.listener(move |this, _ev, _w, cx| {
                            this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                            this.library_toolbar_focus = None;
                            this.set_filter(filter, cx);
                        }))
                        .child(filter.label()),
                );
            }
            dropdown = dropdown.child(deferred(menu));
        }
        let search_key = if self.input_mode == InputMode::Controller {
            self.controller_status
                .brand
                .resolve(self.store.config().display.glyph_style)
                .search_label()
                .to_string()
        } else {
            "Ctrl+F".to_string()
        };

        let search_text = if self.query.search.is_empty() {
            "|".to_string()
        } else if search_focused {
            format!("{}|", self.query.search)
        } else {
            self.query.search.clone()
        };

        let show_search_hint = self.query.search.is_empty() && !search_focused;
        let search_content = if show_search_hint {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(8.0))
                .child(
                    svg()
                        .flex_shrink_0()
                        .path("icon-search.svg")
                        .size(theme.s(15.0))
                        .text_color(theme.text_secondary)
                )
                .child(
                    div()
                        .px(theme.s(7.0))
                        .py(theme.s(2.0))
                        .rounded(theme.s(5.0))
                        .bg(theme.bg_surface)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .text_size(theme.s(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child(search_key)
                )
                .child(
                    div()
                        .text_size(theme.s(13.0))
                        .text_color(theme.text_secondary)
                        .child("Search Games...")
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(theme.s(8.0))
                .child(
                    svg()
                        .flex_shrink_0()
                        .path("icon-search.svg")
                        .size(theme.s(15.0))
                        .text_color(theme.text_secondary)
                )
                .child(
                    div()
                        .text_size(theme.s(14.0))
                        .text_color(theme.text_primary)
                        .child(search_text)
                )
                .into_any_element()
        };

        let search_toolbar_focused = toolbar_focus == Some(LibraryToolbarItem::Search);
        let search_box = div()
            .id("library-search-box")
            .when(compact, |el| el.w_full())
            .when(!compact, |el| el.w(theme.s(280.0)))
            .px(theme.s(12.0))
            .py(theme.s(7.0))
            .rounded(px(9999.0))
            .bg(theme.bg_button)
            .border(px(1.6))
            .border_color(if nav_focus
                && (search_focused || search_toolbar_focused)
            {
                theme.border_focus
            } else {
                theme.border_subtle
            })
            .cursor_pointer()
            .on_click(
                cx.listener(|this, _ev, _w, cx| {
                    this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                    this.library_toolbar_focus = None;
                    this.text_fields.focus(TextFieldId::LibrarySearch);
                    cx.notify();
                })
            )
            .child(search_content);

        let sort_focused = toolbar_focus == Some(LibraryToolbarItem::Sort);
        let sort_btn = div()
            .id("library-sort-btn")
            .when(compact, |el| el.flex().flex_row().flex_1().items_center().justify_center())
            .px(theme.s(14.0))
            .py(theme.s(7.0))
            .rounded(px(9999.0))
            .bg(theme.bg_button)
            .border(px(1.6))
            .border_color(if sort_focused {
                theme.border_focus
            } else {
                theme.border_subtle
            })
            .cursor_pointer()
            .hover(|s| s.bg(theme.bg_button_hover))
            .on_click(
                cx.listener(|this, _ev, _w, cx| {
                    this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                    this.library_toolbar_focus = None;
                    this.cycle_sort(cx);
                })
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(7.0))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-sort.svg")
                            .size(theme.s(15.0))
                            .text_color(theme.text_secondary)
                    )
                    .child(
                        div()
                            .text_size(theme.s(14.0))
                            .text_color(theme.text_primary)
                            .child(format!("Sort: {}", self.query.sort.label()))
                    )
            );

        let sync_focused = toolbar_focus == Some(LibraryToolbarItem::Sync);
        let sync_btn = div()
            .id("library-sync-btn")
            .when(compact, |el| el.flex().flex_row().flex_1().items_center().justify_center())
            .px(theme.s(14.0))
            .py(theme.s(7.0))
            .rounded(px(9999.0))
            .bg(theme.bg_button)
            .border(px(1.6))
            .border_color(if sync_focused {
                theme.border_focus
            } else {
                theme.border_subtle
            })
            .cursor_pointer()
            .hover(|s| s.bg(theme.bg_button_hover))
            .on_click(
                cx.listener(|this, _ev, _w, cx| {
                    this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                    this.library_toolbar_focus = None;
                    this.sync_all_libraries(cx);
                })
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme.s(7.0))
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-sync.svg")
                            .size(theme.s(15.0))
                            .text_color(if self.syncing {
                                theme.accent_blue
                            } else {
                                theme.text_secondary
                            })
                    )
                    .child(
                        div()
                            .text_size(theme.s(14.0))
                            .text_color(if self.syncing {
                                theme.accent_blue
                            } else {
                                theme.text_primary
                            })
                            .child(if self.syncing { "Syncing..." } else { "Sync" })
                    )
            );

        if compact {
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(theme.s(10.0))
                .child(tabs_row)
                .child(search_box)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .w_full()
                        .items_center()
                        .gap(theme.s(8.0))
                        .child(dropdown)
                        .child(sort_btn)
                        .child(sync_btn),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(theme.s(10.0))
                .child(tabs_row.child(dropdown))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(theme.s(8.0))
                        .child(search_box)
                        .child(sort_btn)
                        .child(sync_btn),
                )
                .into_any_element()
        }
    }

    fn render_game_grid(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        cols: usize,
        card_width: gpui::Pixels,
        card_height: gpui::Pixels,
    ) -> AnyElement {
        if self.filtered_games.is_empty() {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(theme.s(12.0))
                .child(
                    div()
                        .text_size(theme.s(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child("No games match this view")
                )
                .child(
                    div()
                        .text_size(theme.s(14.0))
                        .text_color(theme.text_secondary)
                        .child(
                            "Configure Steam, GOG, or Epic in Settings, or press Sync to scan local libraries."
                        )
                )
                .into_any_element();
        }

        let selected_idx = self.grid.selected();
        let show_focus_ring = matches!(self.modal, ActiveModal::None);
        let cfg = self.store.config();
        let show_badges = cfg.display.gamecard_badges;
        let show_title = cfg.display.gamecard_title;

        let mut rows_container = div()
            .id("library-grid-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.library_scroll)
            .gap(theme.s(16.0))
            .pr(theme.s(4.0));

        for (row_idx, chunk) in self.filtered_games.chunks(cols).enumerate() {
            let mut row = div()
                .id(SharedString::from(format!("grid-row-{row_idx}")))
                .flex()
                .flex_row()
                .w_full()
                .gap(theme.s(16.0));

            for (offset, game) in chunk.iter().enumerate() {
                let item_idx = row_idx * cols + offset;
                let is_focused = show_focus_ring && selected_idx == Some(item_idx);
                row = row.child(
                    self.render_game_card(
                        game,
                        item_idx,
                        is_focused,
                        card_width,
                        card_height,
                        show_badges,
                        show_title,
                        cx,
                        theme,
                    )
                );
            }

            // Fill trailing empty cells so the last row stays aligned
            for _ in chunk.len()..cols {
                row = row.child(div().flex_1());
            }

            rows_container = rows_container.child(row);
        }

        rows_container.into_any_element()
    }

    fn render_game_card(
        &self,
        game: &GameRecord,
        idx: usize,
        is_focused: bool,
        card_width: gpui::Pixels,
        card_height: gpui::Pixels,
        show_badges: bool,
        show_title: bool,
        cx: &mut Context<Self>,
        theme: &Theme
    ) -> AnyElement {
        let is_installed = game.install_state.is_installed();
        let game_id = game.id.clone();

        let cover_element: AnyElement = if
            let Some(local_path) = &game.cover_local_path &&
            local_path.exists()
        {
            img(local_path.clone())
                .size_full()
                .rounded(theme.s(16.0))
                .overflow_hidden()
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        } else {
            svg()
                .flex_shrink_0()
                .path("fallback-cover.svg")
                .flex_none()
                .w(card_width)
                .h(card_height)
                .rounded(theme.s(16.0))
                .overflow_hidden()
                .text_color(theme.text_primary)
                .into_any_element()
        };

        let store_icon_path = match game.storefront {
            Storefront::Steam => "store-steam.svg",
            Storefront::Gog => "store-gog.svg",
            Storefront::Epic => "store-epic.svg",
        };

        let store_tag: AnyElement = div()
            .flex()
            .items_center()
            .justify_center()
            .p(theme.s(6.0))
            .rounded(px(9999.0))
            .bg(theme.bg_glass)
            .border(px(1.6))
            .border_color(theme.border_subtle)
            .child(
                svg()
                    .flex_shrink_0()
                    .path(store_icon_path)
                    .size(theme.s(15.0))
                    .text_color(theme.text_primary),
            )
            .into_any_element();

        let overlay_bottom: AnyElement = if show_badges {
            div()
                .absolute()
                .bottom(theme.s(8.0))
                .right(theme.s(8.0))
                .child(store_tag)
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let title_overlay: AnyElement = if show_title {
            let reserved = if show_badges {
                theme.s(52.0)
            } else {
                theme.s(20.0)
            };
            let max_width = (card_width - reserved).max(theme.s(80.0));
            div()
                .absolute()
                .left(theme.s(8.0))
                .bottom(theme.s(8.0))
                .child(
                    div()
                        .max_w(max_width)
                        .px(theme.s(9.0))
                        .py(theme.s(5.0))
                        .rounded(px(9999.0))
                        .bg(theme.bg_glass)
                        .border(px(1.6))
                        .border_color(theme.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .truncate()
                                .text_size(theme.s(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(game.title.clone()),
                        ),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let cover_dim: AnyElement = if theme.is_light && !is_installed && !is_focused {
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .rounded(theme.s(16.0))
                .bg(gpui::rgba(0x00000047))
                .group_hover("game-card", |s| s.bg(gpui::rgba(0x00000000)))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let mut card = div()
            .id(SharedString::from(format!("game-card-{}-{}", game.storefront, game.store_app_id)))
            .flex()
            .flex_col()
            .flex_1()
            .min_w(card_width)
            .min_h(px(0.0))
            .h(card_height)
            .rounded(theme.s(16.0))
            .overflow_hidden()
            .relative()
            .cursor_pointer()
            .group("game-card")
            .bg(if is_focused {
                theme.bg_card_hover
            } else {
                theme.bg_card
            })
            .opacity(if is_installed || is_focused || theme.is_light {
                1.0
            } else {
                0.72
            })
            .hover(|s| s.opacity(1.0))
            .on_click(
                cx.listener(move |this, _ev, _w, cx| {
                    this.input_mode = InputMode::Pointer;
                            this.keyboard_nav = false;
                    this.grid.selected_index = idx;
                    this.open_game_detail(game_id.clone(), cx);
                })
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .rounded(theme.s(16.0))
                    .overflow_hidden()
                    .child(cover_element)
                    .child(title_overlay)
                    .child(cover_dim)
                    .child(overlay_bottom)
            )
            .child(
                div()
                    .id(SharedString::from(format!(
                        "game-card-outline-{}-{}",
                        game.storefront, game.store_app_id
                    )))
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .rounded(theme.s(16.0))
                    .border_2()
                    .border_color(if is_focused {
                        theme.accent_blue
                    } else {
                        theme.border_subtle
                    })
                    .group_hover("game-card", |s| s.border_color(theme.accent_blue))
                    .cursor_pointer()
            );

        if game.is_favorite && show_badges {
            card = card.child(
                div()
                    .absolute()
                    .top(theme.s(8.0))
                    .right(theme.s(8.0))
                    .p(theme.s(6.0))
                    .rounded(px(9999.0))
                    .bg(theme.bg_glass_strong)
                    .child(
                        svg()
                            .flex_shrink_0()
                            .path("icon-star.svg")
                            .size(theme.s(14.0))
                            .text_color(theme.accent_amber)
                    )
            );
        }

        card.into_any_element()
    }
}

pub fn compute_grid_columns(viewport_width: f32, scale: f32) -> usize {
    let usable = (viewport_width - 44.0 * scale).max(120.0);
    let target_card_w = 195.0 * scale;
    let cols = (usable / target_card_w).floor() as usize;
    cols.clamp(1, 8)
}
