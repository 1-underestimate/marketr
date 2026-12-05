//! The navigation rail on the left: the button that shows or hides the
//! names, the file tree entry, New Tab, then one entry per view (a setting
//! can leave the views out), and the guide alone at the bottom.
//!
//! A view's button goes to the view where it is open; Alt+click or a right
//! click opens the menu of where it goes; it can be dragged onto a pane; a
//! dot under its icon says the view is open in this section
//! (`open_where`).

use gpui_kit::component::{
    ActiveTheme as _, Icon,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use crate::commands::Command;
use crate::nav::NavEntry;
use crate::ui;

impl Shell {
    /// The navigation rail: the button that shows or hides the names, the
    /// file tree entry, New Tab, then one entry per view. The view in the
    /// focused pane is orange, and New Tab while an empty tab is focused;
    /// Files is filled grey while the tree shows.
    pub(super) fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = self.nav;
        let focused = self.sections.active().panes.focused_kind();
        let border = cx.theme().border;
        let divider = || {
            div()
                .flex_none()
                .w_full()
                .h(px(ui::HAIRLINE))
                .px(px(ui::NAV_DIVIDER_INSET))
                .my(px(ui::NAV_ENTRY_GAP))
                .child(div().size_full().bg(border))
        };
        // Icon only in both states, so it never moves under the pointer.
        let toggle = Button::new("toggle-nav")
            .ghost()
            .w(px(ui::NAV_ENTRY_SIZE))
            .h(px(ui::NAV_ENTRY_SIZE))
            .rounded(px(ui::NAV_ENTRY_RADIUS))
            .icon(Icon::default().path(nav.toggle_icon()))
            .tooltip(nav.toggle_tooltip())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_nav(cx)));

        // The list gives way first when the window is short, so the guide
        // at the bottom always shows; what does not fit scrolls.
        let mut list = v_flex()
            .id("nav-list")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .items_start()
            .gap(px(ui::NAV_ENTRY_GAP));
        let open_here = self.kinds_open_here();
        for entry in NavEntry::listed(self.rail_views) {
            let on = entry.is_on(focused, self.file_tree_visible);
            let open = matches!(entry, NavEntry::View(kind) if open_here.contains(&kind));
            list = list.child(self.render_nav_entry(entry, on, open, cx));
            // The panel toggles above the line; New Tab and the views below.
            if entry == NavEntry::Files {
                list = list.child(divider());
            }
        }
        let guide = NavEntry::Guide;
        let guide_on = guide.is_on(focused, self.file_tree_visible);
        // While it widens or narrows, the rail keeps its wide layout and its
        // edge uncovers or covers the names; the icons never move.
        let open = self.rail_gliding();
        let rail = v_flex()
            .w(px(ui::nav_width(nav.is_expanded() || open.is_some())))
            .h_full()
            .flex_none()
            .items_start()
            .px(ui::nav_padding_x())
            .py(px(ui::NAV_PADDING_Y))
            .gap(px(ui::NAV_ENTRY_GAP))
            .child(toggle)
            .child(list)
            .child(self.render_nav_entry(guide, guide_on, false, cx))
            // Where a view goes, on Alt+click or a right click.
            .children(self.render_rail_menu());
        match open {
            Some(open) => {
                let (narrow, wide) = (ui::nav_width(false), ui::nav_width(true));
                div()
                    .flex_none()
                    .h_full()
                    .overflow_hidden()
                    .w(px(narrow + (wide - narrow) * open))
                    .child(rail)
                    .into_any_element()
            }
            None => rail.into_any_element(),
        }
    }

    /// One rail entry: a square icon button when collapsed, a full-width
    /// row with the name when expanded. Its icon sits at the same place in
    /// both. `open`: its view is open in the section (a dot under the icon).
    fn render_nav_entry(&self, entry: NavEntry, on: bool, open: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (primary, fill, fg) = (theme.primary, theme.secondary, theme.foreground);
        let content = h_flex()
            .w_full()
            .min_w_0()
            .gap(px(ui::NAV_LABEL_GAP))
            .items_center()
            .child(
                Icon::default()
                    .path(entry.icon_path())
                    .w(px(ui::NAV_ICON_SIZE))
                    .h(px(ui::NAV_ICON_SIZE)),
            )
            .when(self.rail_names(), |this| {
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(entry.title()),
                )
            });
        // Named by what it stands for, so it keeps its state when the views
        // leave the rail.
        let id = match entry {
            NavEntry::Files => SharedString::from("nav-files"),
            NavEntry::NewTab => SharedString::from("nav-new-tab"),
            NavEntry::View(kind) => SharedString::from(format!("nav-view-{}", kind.id())),
            NavEntry::Guide => SharedString::from("nav-guide"),
        };
        let button = Button::new(id)
            .w_full()
            .h(px(ui::NAV_ENTRY_SIZE))
            .px(ui::nav_icon_inset())
            .rounded(px(ui::NAV_ENTRY_RADIUS))
            .accessibility_label(entry.title())
            .child(content)
            .when(self.nav.shows_tooltips(), |button| {
                let command = match entry {
                    NavEntry::Files => Some(Command::ToggleFileTree),
                    NavEntry::NewTab => Some(Command::NewTab),
                    NavEntry::View(_) => None,
                    NavEntry::Guide => Some(Command::Guide),
                };
                match command {
                    Some(command) => button.tooltip_with_action(
                        entry.title(),
                        actions::action(command).as_ref(),
                        None,
                    ),
                    None => button.tooltip(entry.title()),
                }
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| match entry {
                NavEntry::Files => this.toggle_file_tree(cx),
                NavEntry::NewTab => this.new_tab(window, cx),
                NavEntry::View(kind) => this.rail_click(kind, event, window, cx),
                NavEntry::Guide => this.open_guide(None, cx),
            }));
        // A view's button: the menu of where it goes on a right click, a
        // drag onto a pane, and the dot while it is open here.
        let button = match entry {
            NavEntry::View(kind) => {
                let mut button = button
                    .relative()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.open_rail_menu(kind, event.position, window, cx)
                        }),
                    )
                    .when(open, |button| button.child(self.rail_dot(on, cx)));
                Shell::rail_drag(&mut button, kind);
                button
            }
            _ => button,
        };
        match (entry, on) {
            // The view shown in the focused pane is marked orange (the guide
            // too), and New Tab while the focused pane is an empty tab.
            (NavEntry::View(_) | NavEntry::NewTab | NavEntry::Guide, true) => button.custom(
                ButtonCustomVariant::new(cx)
                    .color(primary)
                    .foreground(primary)
                    .hover(primary.opacity(ui::ACTIVE_ENTRY_HOVER_ALPHA))
                    .active(primary.opacity(ui::ACTIVE_ENTRY_PRESS_ALPHA)),
            ),
            // A shown file tree is a switch that is on: grey, not orange,
            // which stays for focus.
            (NavEntry::Files, true) => button.ghost().bg(fill).text_color(fg),
            _ => button.ghost(),
        }
    }
}
