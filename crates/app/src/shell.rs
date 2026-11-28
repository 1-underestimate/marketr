//! The window frame: title bar with menus, navigation rail, file tree, the
//! section row above the active section's tiling panes, and status bar. Pane
//! bodies are placeholders (see `views`). Sizes and colours come from `ui`.

use std::collections::{HashMap, HashSet};

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, GlobalState, Icon, Sizable as _, TitleBar,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    h_flex,
    list::ListItem,
    menu::AppMenuBar,
    resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
    status_bar::StatusBar,
    tooltip::Tooltip,
    tree::{TreeItem, TreeState, tree},
    v_flex,
};
use gpui_kit::base::ElementExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::branding::{APP_NAME, APP_VERSION};
use crate::nav::{Nav, NavEntry};
use crate::panes::{Node, PaneKind, Space, SplitAxis};
use crate::sections::{MAX_SECTIONS, Sections};
use crate::ui;
use crate::views;

actions!(
    shell,
    [
        OpenNotes,
        OpenStoryboard,
        OpenAssets,
        OpenCalendar,
        OpenPostEditor,
        OpenBrowser,
        OpenSocial,
        OpenAnalytics,
        OpenConverter,
        ClosePane,
        ToggleFileTree,
        ToggleNavigation,
        NextSection,
        PreviousSection,
        NewSection,
        CloseSection,
        SwitchToSection1,
        SwitchToSection2,
        SwitchToSection3,
        SwitchToSection4,
        SwitchToSection5,
        SwitchToSection6,
        SwitchToSection7,
        SwitchToSection8,
        SwitchToSection9,
        About,
        Quit,
    ]
);

/// What the cursor carries while a pane's tab is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DraggedTab {
    section: u32,
    pane: u32,
    kind: PaneKind,
}

impl DraggedTab {
    /// Whether the drag comes from anywhere but `pane` of `section`.
    fn is_other_pane(&self, section: u32, pane: u32) -> bool {
        self.section != section || self.pane != pane
    }
}

/// One tab in the section row.
struct SectionTab {
    /// Shown position, from 1 (Alt+number reaches it).
    number: usize,
    /// The section's stable id.
    section: u32,
    name: String,
    active: bool,
    /// Whether a tab dropped here would find room.
    accepts_tabs: bool,
}

/// The chip under the cursor while a tab is dragged.
struct TabPreview {
    kind: PaneKind,
}

impl Render for TabPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let primary = cx.theme().primary;
        let card = ui::card(cx);
        // The focused tab's glow, on opaque stops so the fade stays even.
        let glow = linear_gradient(
            180.,
            linear_color_stop(card.blend(primary.opacity(ui::TAB_GLOW_ALPHA)), 0.),
            linear_color_stop(card, ui::GLOW_END),
        );
        // GPUI paints it where the tab was grabbed, so it looks picked up.
        h_flex()
            .h(px(ui::PREVIEW_HEIGHT))
            .px(px(ui::PREVIEW_PADDING_X))
            .gap(px(ui::TAB_GAP))
            .items_center()
            .rounded(px(ui::PREVIEW_RADIUS))
            .bg(glow)
            .border(px(ui::CARD_BORDER))
            .border_color(primary)
            .opacity(ui::PREVIEW_OPACITY)
            .text_size(px(ui::TAB_TEXT_SIZE))
            .text_color(cx.theme().foreground)
            .child(
                Icon::default()
                    .path(self.kind.icon_path())
                    .small()
                    .text_color(primary),
            )
            .child(self.kind.title())
    }
}

pub struct Shell {
    sections: Sections,
    /// Whether the file tree card shows beside the panes.
    file_tree_visible: bool,
    /// Whether the navigation rail shows names.
    nav: Nav,
    /// Size of the pane area, measured as it is painted; decides split
    /// directions and whether a pane is big enough to split.
    pane_area: (f32, f32),
    /// Split sizes per (section id, split id). Kept here so a section keeps
    /// its sizes while another one is shown.
    split_states: HashMap<(u32, u32), Entity<ResizableState>>,
    /// File tree width. Kept here so it survives hiding the tree.
    body_state: Entity<ResizableState>,
    app_menu_bar: Entity<AppMenuBar>,
    file_tree: Entity<TreeState>,
}

impl Shell {
    pub fn new(_window: &mut Window, nav_expanded: bool, cx: &mut Context<Self>) -> Self {
        let nav = Nav::new(nav_expanded);
        let app_menu_bar = AppMenuBar::new(cx);
        install_menus(&app_menu_bar, nav, cx);

        let file_tree = cx.new(|cx| TreeState::new(cx));
        file_tree.update(cx, |state, cx| state.set_items(sample_workspace(), cx));

        Self {
            sections: Sections::defaults(),
            file_tree_visible: true,
            nav,
            pane_area: ui::initial_pane_area(nav_expanded),
            split_states: HashMap::new(),
            body_state: cx.new(|_| ResizableState::default()),
            app_menu_bar,
            file_tree,
        }
    }

    /// Where the panes of section `index` are drawn: the measured pane area,
    /// the gap around each card and each split's current share, so a new
    /// pane splits what the user really sees.
    fn space(&self, index: usize, cx: &App) -> Space {
        let mut space = Space {
            gap: ui::GAP,
            ..Space::even(self.pane_area)
        };
        let Some(section) = self.sections.items().get(index) else {
            return space;
        };
        for split in section.panes.split_ids() {
            let Some(state) = self.split_states.get(&(section.id, split)) else {
                continue;
            };
            if let [first, second] = state.read(cx).sizes().as_slice() {
                let (first, second) = (f32::from(*first), f32::from(*second));
                if first + second > 0. {
                    space.ratios.insert(split, first / (first + second));
                }
            }
        }
        space
    }

    pub fn open(&mut self, kind: PaneKind, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        self.sections.active_mut().panes.open_in(kind, &space);
        cx.notify();
    }

    pub fn close_focused(&mut self, cx: &mut Context<Self>) {
        let panes = &mut self.sections.active_mut().panes;
        let focused = panes.focused();
        panes.close(focused);
        cx.notify();
    }

    pub fn toggle_file_tree(&mut self, cx: &mut Context<Self>) {
        self.file_tree_visible = !self.file_tree_visible;
        cx.notify();
    }

    /// Shows or hides the names in the navigation rail. The pane area is
    /// measured again on the next frame, so splits follow the new width.
    pub fn toggle_nav(&mut self, cx: &mut Context<Self>) {
        self.nav.toggle();
        // The View menu names what the next toggle does.
        install_menus(&self.app_menu_bar, self.nav, cx);
        cx.notify();
    }

    pub fn switch_section(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.sections.active_index() != index && self.sections.switch_to(index) {
            cx.notify();
        }
    }

    pub fn next_section(&mut self, cx: &mut Context<Self>) {
        self.sections.next();
        cx.notify();
    }

    pub fn previous_section(&mut self, cx: &mut Context<Self>) {
        self.sections.previous();
        cx.notify();
    }

    pub fn new_section(&mut self, cx: &mut Context<Self>) {
        if self.sections.add().is_some() {
            cx.notify();
        }
    }

    pub fn close_section(&mut self, cx: &mut Context<Self>) {
        if self.sections.remove(self.sections.active_index()) {
            cx.notify();
        }
    }

    /// Panes only render for the active section, so pane events act there.
    fn focus_pane(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        let active = self.sections.active_mut();
        if active.id == section && active.panes.focused() != pane && active.panes.focus(pane) {
            cx.notify();
        }
    }

    fn close_pane(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        let active = self.sections.active_mut();
        if active.id == section && active.panes.close(pane) {
            cx.notify();
        }
    }

    /// A pane tab dropped on a section tab moves its pane there, unless that
    /// section is full.
    fn drop_on_section(&mut self, drag: &DraggedTab, target: u32, cx: &mut Context<Self>) {
        let (Some(from), Some(to)) = (
            self.sections.index_of(drag.section),
            self.sections.index_of(target),
        ) else {
            return;
        };
        let space = self.space(to, cx);
        if self.sections.move_pane(from, drag.pane, to, &space) {
            cx.notify();
        }
    }

    /// A tab dropped on another pane of its section swaps the two panes.
    fn drop_on_pane(&mut self, drag: &DraggedTab, section: u32, pane: u32, cx: &mut Context<Self>) {
        if drag.section != section {
            // The section was switched from the keyboard during the drag.
            self.drop_on_section(drag, section, cx);
            return;
        }
        let active = self.sections.active_mut();
        if active.id == section && active.panes.swap(drag.pane, pane) {
            cx.notify();
        }
    }

    /// Creates split states for the active section and drops the states of
    /// splits that no longer exist in any section.
    fn sync_split_states(&mut self, cx: &mut Context<Self>) {
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let id = section.id;
                section.panes.split_ids().into_iter().map(move |split| (id, split))
            })
            .collect();
        self.split_states.retain(|key, _| live.contains(key));

        let active = self.sections.active();
        for split in active.panes.split_ids() {
            self.split_states
                .entry((active.id, split))
                .or_insert_with(|| cx.new(|_| ResizableState::default()));
        }
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        TitleBar::new()
            .h(px(ui::TITLE_BAR_HEIGHT))
            .bg(ui::canvas(cx))
            .border_b_0()
            // Sized by its content: the menu bar fills its parent's width.
            .child(h_flex().min_w_0().items_center().child(self.app_menu_bar.clone()))
            .child(
                div()
                    .flex_none()
                    .px(px(ui::TITLE_BAR_GAP))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(APP_NAME),
            )
    }

    /// One filled chip per section, then a "+" to add one. When the row is
    /// full, chips shrink to their minimum and the rest is clipped, so the
    /// row never widens the window; the "+" sits outside the clip and stays
    /// in reach.
    fn render_section_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.sections.active_index();
        let mut tabs = h_flex()
            .min_w_0()
            .h_full()
            // Room for the outer chips' drop rings inside the clip.
            .px(ui::section_drop_ring_reach())
            .gap(px(ui::SECTION_TAB_GAP))
            .items_center()
            .overflow_hidden();
        for (index, section) in self.sections.items().iter().enumerate() {
            tabs = tabs.child(self.render_section_tab(
                SectionTab {
                    number: index + 1,
                    section: section.id,
                    name: section.name.clone(),
                    active: index == active,
                    accepts_tabs: self.sections.can_receive(index),
                },
                cx,
            ));
        }

        let full = self.sections.len() >= MAX_SECTIONS;
        let muted = cx.theme().muted_foreground;
        let add = Button::new("add-section")
            .ghost()
            .xsmall()
            .rounded(px(ui::PILL_RADIUS))
            .icon(Icon::default().path("icons/plus.svg"))
            .tooltip("New section")
            .disabled(full)
            // The least of the row at rest; the ghost hover brightens it.
            .when(!full, |this| this.text_color(muted))
            .on_click(cx.listener(|this, _, _, cx| this.new_section(cx)));

        h_flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .h(px(ui::SECTION_ROW_HEIGHT))
            // The first chip lines up with the left edge of the pane cards.
            .pl(ui::section_row_padding())
            .items_center()
            .child(tabs)
            .child(div().flex_none().flex().items_center().child(add))
    }

    /// A section chip: number badge and name in a filled pill. The current
    /// section is orange with dark text and an inverted badge; the others
    /// are grey with muted text that brightens under the pointer.
    fn render_section_tab(&self, tab: SectionTab, cx: &mut Context<Self>) -> impl IntoElement {
        let SectionTab {
            number,
            section,
            name,
            active,
            accepts_tabs,
        } = tab;
        let theme = cx.theme();
        let group = SharedString::from(format!("section-tab-{section}"));
        let (bg, fg, weight, badge_bg, badge_fg) = if active {
            (
                theme.primary,
                theme.primary_foreground,
                FontWeight::SEMIBOLD,
                theme.primary_foreground,
                theme.primary,
            )
        } else {
            (
                theme.secondary,
                theme.muted_foreground,
                FontWeight::MEDIUM,
                ui::card(cx),
                theme.muted_foreground,
            )
        };
        let (hover_bg, press_bg, hover_fg) = (
            theme.secondary_hover,
            theme.secondary_active,
            theme.foreground,
        );
        let tip = SharedString::from(name.clone());

        let badge = div()
            .flex_none()
            .size(px(ui::SECTION_BADGE_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(badge_bg)
            .text_color(badge_fg)
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .when(!active, |this| {
                this.group_hover(group.clone(), move |style| style.text_color(hover_fg))
            })
            .child(number.to_string());

        let label = h_flex()
            .min_w_0()
            .h_full()
            .pl(ui::section_tab_padding_left())
            .pr(px(ui::SECTION_TAB_PADDING_RIGHT))
            .gap(px(ui::SECTION_TAB_LABEL_GAP))
            .items_center()
            .child(badge)
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(name),
            );

        let reach = ui::section_drop_ring_reach();
        div()
            .id(("section", section))
            .group(group)
            .relative()
            .flex()
            .flex_shrink_1()
            .min_w(px(ui::SECTION_TAB_MIN_WIDTH))
            .max_w(px(ui::SECTION_TAB_MAX_WIDTH))
            .h(px(ui::SECTION_TAB_HEIGHT))
            .rounded(px(ui::PILL_RADIUS))
            .bg(bg)
            .text_sm()
            .font_weight(weight)
            .text_color(fg)
            .when(!active, |this| {
                this.hover(move |style| style.bg(hover_bg).text_color(hover_fg))
                    .active(move |style| style.bg(press_bg))
            })
            .child(label)
            // Lit only where a drop would land: not the tab's own section,
            // not a full one. A ring just outside the chip, so it reads on
            // the orange chip as well as the grey ones.
            .child(
                drop_veil(
                    move |drag| drag.section != section && accepts_tabs,
                    |cx| cx.theme().drop_target.into(),
                )
                .top(-reach)
                .bottom(-reach)
                .left(-reach)
                .right(-reach)
                .rounded(px(ui::PILL_RADIUS))
                .border(px(ui::SECTION_DROP_RING_WIDTH)),
            )
            // Names the section even when its chip has shrunk to the number.
            .tooltip(move |window, cx| {
                Tooltip::new(tip.clone())
                    .when_some(switch_to_section(number), |tooltip, action| {
                        tooltip.action(action.as_ref(), None)
                    })
                    .build(window, cx)
            })
            // Switch on press, like a browser tab. Found by id at press time,
            // since positions shift when a section closes. Only the left
            // button: a middle click closes pane tabs, never sections.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if let Some(index) = this.sections.index_of(section) {
                        this.switch_section(index, cx);
                    }
                }),
            )
            .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                this.drop_on_section(drag, section, cx)
            }))
    }

    /// The navigation rail: the button that shows or hides the names, the
    /// file tree entry, then one entry per view. The view in the focused
    /// pane is orange; Files is filled grey while the tree shows.
    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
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

        let mut rail = v_flex()
            .w(px(ui::nav_width(nav.is_expanded())))
            .h_full()
            .flex_none()
            .items_start()
            .px(ui::nav_padding_x())
            .py(px(ui::NAV_PADDING_Y))
            .gap(px(ui::NAV_ENTRY_GAP))
            .child(toggle);
        for (index, entry) in NavEntry::all().enumerate() {
            let on = entry.is_on(focused, self.file_tree_visible);
            rail = rail.child(self.render_nav_entry(index, entry, on, cx));
            // The panel toggles above the line, the views below it.
            if entry == NavEntry::Files {
                rail = rail.child(divider());
            }
        }
        rail
    }

    /// One rail entry: a square icon button when collapsed, a full-width
    /// row with the name when expanded. Its icon sits at the same place in
    /// both.
    fn render_nav_entry(
        &self,
        index: usize,
        entry: NavEntry,
        on: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
            .when(self.nav.is_expanded(), |this| {
                this.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(entry.title()),
                )
            });
        let button = Button::new(SharedString::from(format!("nav-{index}")))
            .w_full()
            .h(px(ui::NAV_ENTRY_SIZE))
            .px(ui::nav_icon_inset())
            .rounded(px(ui::NAV_ENTRY_RADIUS))
            .accessibility_label(entry.title())
            .child(content)
            .when(self.nav.shows_tooltips(), |button| match entry {
                NavEntry::Files => button.tooltip_with_action(entry.title(), &ToggleFileTree, None),
                NavEntry::View(_) => button.tooltip(entry.title()),
            })
            .on_click(cx.listener(move |this, _, _, cx| match entry {
                NavEntry::Files => this.toggle_file_tree(cx),
                NavEntry::View(kind) => this.open(kind, cx),
            }));
        match (entry, on) {
            // The view shown in the focused pane is marked orange.
            (NavEntry::View(_), true) => button.custom(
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

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let card = v_flex()
            .size_full()
            .rounded(px(ui::CARD_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(theme.border)
            .bg(ui::card(cx))
            .text_color(theme.sidebar_foreground)
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_none()
                    .h(px(ui::SIDEBAR_HEADER_HEIGHT))
                    .px(px(ui::SIDEBAR_HEADER_PADDING_X))
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child("WORKSPACE"),
            )
            .child(
                tree(&self.file_tree, |ix, entry, selected, _window, _cx| {
                    // Sample data has empty folders; a name without an extension is one.
                    let is_folder = entry.is_folder() || !entry.item().id.contains('.');
                    let icon = if !is_folder {
                        "icons/file.svg"
                    } else if entry.is_expanded() {
                        "icons/folder-open.svg"
                    } else {
                        "icons/folder.svg"
                    };
                    ListItem::new(ix)
                        .w_full()
                        .rounded(px(ui::ROW_RADIUS))
                        .selected(selected)
                        .pl(px(ui::TREE_INDENT) * entry.depth() + px(ui::TREE_ROW_INSET))
                        .child(
                            h_flex()
                                .gap(px(ui::TREE_ICON_GAP))
                                .text_sm()
                                .child(Icon::default().path(icon).small())
                                .child(entry.item().label.clone()),
                        )
                })
                .flex_1()
                .px(px(ui::SIDEBAR_PADDING))
                .pb(px(ui::SIDEBAR_PADDING)),
            );
        div().size_full().p(ui::half_gap()).child(card)
    }

    fn render_node(
        &self,
        section: u32,
        node: &Node,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            Node::Leaf { id, kind } => self.render_pane(section, *id, *kind, scale, cx),
            Node::Split {
                id,
                axis,
                first,
                second,
            } => {
                // Ids carry the section, so split state never leaks between sections.
                let group_id = SharedString::from(format!("split-{section}-{id}"));
                let group = match axis {
                    SplitAxis::Horizontal => h_resizable(group_id),
                    SplitAxis::Vertical => v_resizable(group_id),
                }
                .with_handle_appearance(ui::gap_handle())
                .when_some(self.split_states.get(&(section, *id)), |group, state| {
                    group.with_state(state)
                });
                group
                    .child(resizable_panel().child(self.render_node(section, first, scale, cx)))
                    .child(resizable_panel().child(self.render_node(section, second, scale, cx)))
                    .into_any_element()
            }
        }
    }

    /// A pane: a rounded card with a browser-like tab on top.
    fn render_pane(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.sections.active().panes.focused() == id;
        let border = if focused {
            cx.theme().primary.opacity(ui::FOCUS_BORDER_ALPHA)
        } else {
            cx.theme().border
        };

        let body = div()
            .flex_1()
            .min_h_0()
            // Children clip to a rectangle, so anything flush with the card's
            // corners has to round them itself.
            .rounded_b(ui::card_inner_radius())
            .overflow_hidden()
            .child(views::render(kind, cx));

        let card = v_flex()
            .size_full()
            .rounded(px(ui::CARD_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(border)
            .bg(ui::card(cx))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.focus_pane(section, id, cx)),
            )
            .drag_over::<DraggedTab>(move |style, drag, _, cx| {
                if drag.is_other_pane(section, id) {
                    style.border_color(cx.theme().drag_border)
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                this.drop_on_pane(drag, section, id, cx)
            }))
            .child(self.render_tab_strip(section, id, kind, focused, scale, cx))
            .child(body)
            // Lights the card from the top where a drop would land; the
            // content below stays clear.
            .child(
                drop_veil(
                    move |drag| drag.is_other_pane(section, id),
                    ui::pane_drop_glow,
                )
                .rounded(ui::card_inner_radius()),
            );

        div()
            .size_full()
            .p(ui::half_gap())
            .child(card)
            .into_any_element()
    }

    fn render_tab_strip(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        focused: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .flex_none()
            .h(px(ui::TAB_STRIP_HEIGHT))
            .px(px(ui::TAB_STRIP_PADDING_X))
            .items_end()
            .rounded_t(ui::card_inner_radius())
            .bg(ui::strip(cx))
            .child(self.render_tab(section, id, kind, focused, scale, cx))
    }

    /// The pane's tab: icon, title and close button. Every pane's tab flows
    /// into its card, like the current tab in a browser; the focused pane's
    /// is lit orange, the others stay plain with muted text until the
    /// pointer is on them.
    fn render_tab(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        focused: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let card = ui::card(cx);
        let group = SharedString::from(format!("tab-{section}-{id}"));
        let (fg, finish) = if focused {
            (theme.foreground, ui::TabFinish::focused(cx))
        } else {
            (theme.muted_foreground, ui::TabFinish::plain())
        };
        let hover_fg = theme.foreground;
        let primary = theme.primary;
        let close_opacity = if focused {
            ui::CLOSE_FOCUSED_OPACITY
        } else {
            ui::CLOSE_IDLE_OPACITY
        };

        let close = div()
            .flex_none()
            .opacity(close_opacity)
            .group_hover(group.clone(), |style| {
                style.opacity(ui::CLOSE_HOVER_OPACITY)
            })
            // A press on the close button neither starts a drag nor focuses
            // the pane first.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new(SharedString::from(format!("close-{section}-{id}")))
                    .ghost()
                    .xsmall()
                    .rounded(px(ui::PILL_RADIUS))
                    .icon(Icon::default().path("icons/x.svg"))
                    .tooltip("Close pane (Ctrl+W)")
                    .on_click(cx.listener(move |this, _, _, cx| this.close_pane(section, id, cx))),
            );

        let label = h_flex()
            .min_w_0()
            .h_full()
            .pl(px(ui::TAB_PADDING_LEFT))
            .pr(px(ui::TAB_PADDING_RIGHT))
            .gap(px(ui::TAB_GAP))
            .items_center()
            .child(
                Icon::default()
                    .path(kind.icon_path())
                    .small()
                    .flex_none()
                    // Unfocused, it takes the tab's text colour and
                    // brightens with it under the pointer.
                    .when(focused, |icon| icon.text_color(primary)),
            )
            .child(
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(focused, |this| this.font_weight(FontWeight::MEDIUM))
                    .child(kind.title()),
            )
            .child(close);

        div()
            .id(group.clone())
            .group(group)
            .relative()
            .flex()
            // Shrinks with a narrow pane: the title ellipsizes and the close
            // button stays in view.
            .flex_shrink_1()
            .min_w_0()
            .max_w(px(ui::TAB_MAX_WIDTH))
            .h(px(ui::TAB_HEIGHT))
            .rounded_t(px(ui::TAB_RADIUS))
            .text_size(px(ui::TAB_TEXT_SIZE))
            .text_color(fg)
            .bg(card)
            .children(ui::current_tab_layers(
                card,
                ui::TAB_RADIUS,
                ui::TAB_FOOT,
                finish,
                scale,
            ))
            .when(!focused, |this| {
                this.hover(move |style| style.text_color(hover_fg))
            })
            .child(label)
            // Welcome is a placeholder; it has nowhere to go and nothing to
            // close.
            .when(kind != PaneKind::Welcome, |this| {
                this.on_drag(
                    DraggedTab {
                        section,
                        pane: id,
                        kind,
                    },
                    |drag, _, _, cx| cx.new(|_| TabPreview { kind: drag.kind }),
                )
                // A middle click closes this pane, like its close button.
                // GPUI drags and the card's focus only follow the left
                // button, so neither happens first, and the pane is found
                // by its id, not by focus.
                .on_aux_click(cx.listener(
                    move |this, event: &ClickEvent, _, cx| {
                        if event.is_middle_click() {
                            this.close_pane(section, id, cx);
                        }
                    },
                ))
            })
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let section = self.sections.active();
        let panes = match section.panes.leaf_count() {
            1 => "1 pane".to_string(),
            count => format!("{count} panes"),
        };
        StatusBar::new()
            .h(px(ui::STATUS_BAR_HEIGHT))
            .bg(ui::canvas(cx))
            .border_t_0()
            .left(
                h_flex()
                    .items_center()
                    .gap(px(ui::STATUS_GAP))
                    .child(
                        div()
                            .w(px(ui::STATUS_DOT))
                            .h(px(ui::STATUS_DOT))
                            .rounded_full()
                            .bg(cx.theme().primary),
                    )
                    .child(
                        div()
                            .text_xs()
                            .child(format!("{} · {panes}", section.name)),
                    ),
            )
            .right(
                h_flex()
                    .items_center()
                    .gap(px(ui::STATUS_GAP * 2.))
                    .text_xs()
                    .child(section.panes.focused_kind().title())
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("v{APP_VERSION}")),
                    ),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_split_states(cx);

        let scale = window.scale_factor();
        let active = self.sections.active();
        let shell = cx.entity().downgrade();
        let pane_tree = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.render_node(active.id, active.panes.root(), scale, cx))
            // Measured rather than computed: the file tree can be resized,
            // the rail changes width, and the section row takes its share
            // first.
            .on_prepaint(move |bounds, _, cx| {
                let area = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                // A minimized window reports nothing useful; keep the last size.
                if area.0 > 0. && area.1 > 0. {
                    let _ = shell.update(cx, |shell, _| shell.pane_area = area);
                }
            });
        // The section row on top, the panes under it. The file tree stays
        // full height beside both.
        let pane_column = v_flex()
            .size_full()
            .min_w_0()
            .p(ui::half_gap())
            .child(self.render_section_row(cx))
            .child(pane_tree)
            .into_any_element();
        let body = if self.file_tree_visible {
            h_resizable("body")
                .with_state(&self.body_state)
                .with_handle_appearance(ui::gap_handle())
                .child(
                    resizable_panel()
                        .size(px(ui::SIDEBAR_WIDTH))
                        .size_range(px(ui::SIDEBAR_MIN_WIDTH)..px(ui::SIDEBAR_MAX_WIDTH))
                        .child(self.render_sidebar(cx)),
                )
                .child(resizable_panel().child(pane_column))
                .into_any_element()
        } else {
            pane_column
        };

        v_flex()
            .size_full()
            .bg(ui::canvas(cx))
            .text_color(cx.theme().foreground)
            .child(self.render_title_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.render_nav(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .p(ui::half_gap())
                            .child(body),
                    ),
            )
            .child(self.render_status_bar(cx))
    }
}

/// A see-through cover over a drop zone. While a dragged tab for which `lit`
/// holds is over it, it fills with `fill` and takes the drag border colour;
/// it lets every press through. Absolute, so its border never moves the
/// layout; round it to fit the zone.
fn drop_veil(
    lit: impl Fn(&DraggedTab) -> bool + 'static,
    fill: impl Fn(&App) -> Background + 'static,
) -> Div {
    div()
        .absolute()
        .inset_0()
        .drag_over::<DraggedTab>(move |style, drag, _, cx| {
            if lit(drag) {
                style.bg(fill(cx)).border_color(cx.theme().drag_border)
            } else {
                style
            }
        })
}

/// The action that shows section `number` (from 1), for its Alt+number hint.
fn switch_to_section(number: usize) -> Option<Box<dyn Action>> {
    let action: Box<dyn Action> = match number {
        1 => Box::new(SwitchToSection1),
        2 => Box::new(SwitchToSection2),
        3 => Box::new(SwitchToSection3),
        4 => Box::new(SwitchToSection4),
        5 => Box::new(SwitchToSection5),
        6 => Box::new(SwitchToSection6),
        7 => Box::new(SwitchToSection7),
        8 => Box::new(SwitchToSection8),
        9 => Box::new(SwitchToSection9),
        _ => return None,
    };
    Some(action)
}

/// Routes menu and keyboard actions to the shell, whatever has focus.
pub fn register_actions(shell: &Entity<Shell>, cx: &mut App) {
    fn on<A: Action>(
        shell: &Entity<Shell>,
        cx: &mut App,
        run: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    ) {
        let shell = shell.clone();
        cx.on_action(move |_: &A, cx: &mut App| {
            shell.update(cx, |shell, cx| run(shell, cx));
        });
    }
    on::<OpenNotes>(shell, cx, |s, cx| s.open(PaneKind::Notes, cx));
    on::<OpenStoryboard>(shell, cx, |s, cx| s.open(PaneKind::Storyboard, cx));
    on::<OpenAssets>(shell, cx, |s, cx| s.open(PaneKind::Assets, cx));
    on::<OpenCalendar>(shell, cx, |s, cx| s.open(PaneKind::Calendar, cx));
    on::<OpenPostEditor>(shell, cx, |s, cx| s.open(PaneKind::PostEditor, cx));
    on::<OpenBrowser>(shell, cx, |s, cx| s.open(PaneKind::Browser, cx));
    on::<OpenSocial>(shell, cx, |s, cx| s.open(PaneKind::Social, cx));
    on::<OpenAnalytics>(shell, cx, |s, cx| s.open(PaneKind::Analytics, cx));
    on::<OpenConverter>(shell, cx, |s, cx| s.open(PaneKind::Converter, cx));

    on::<ClosePane>(shell, cx, |s, cx| s.close_focused(cx));
    on::<ToggleFileTree>(shell, cx, |s, cx| s.toggle_file_tree(cx));
    on::<ToggleNavigation>(shell, cx, |s, cx| s.toggle_nav(cx));
    on::<NextSection>(shell, cx, |s, cx| s.next_section(cx));
    on::<PreviousSection>(shell, cx, |s, cx| s.previous_section(cx));
    on::<NewSection>(shell, cx, |s, cx| s.new_section(cx));
    on::<CloseSection>(shell, cx, |s, cx| s.close_section(cx));
    on::<SwitchToSection1>(shell, cx, |s, cx| s.switch_section(0, cx));
    on::<SwitchToSection2>(shell, cx, |s, cx| s.switch_section(1, cx));
    on::<SwitchToSection3>(shell, cx, |s, cx| s.switch_section(2, cx));
    on::<SwitchToSection4>(shell, cx, |s, cx| s.switch_section(3, cx));
    on::<SwitchToSection5>(shell, cx, |s, cx| s.switch_section(4, cx));
    on::<SwitchToSection6>(shell, cx, |s, cx| s.switch_section(5, cx));
    on::<SwitchToSection7>(shell, cx, |s, cx| s.switch_section(6, cx));
    on::<SwitchToSection8>(shell, cx, |s, cx| s.switch_section(7, cx));
    on::<SwitchToSection9>(shell, cx, |s, cx| s.switch_section(8, cx));
    cx.on_action(|_: &About, _: &mut App| {});
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());

    cx.bind_keys([
        KeyBinding::new("ctrl-w", ClosePane, None),
        KeyBinding::new("ctrl-b", ToggleFileTree, None),
        KeyBinding::new("ctrl-1", OpenNotes, None),
        KeyBinding::new("ctrl-2", OpenStoryboard, None),
        KeyBinding::new("ctrl-3", OpenAssets, None),
        KeyBinding::new("ctrl-4", OpenCalendar, None),
        KeyBinding::new("ctrl-5", OpenPostEditor, None),
        KeyBinding::new("ctrl-6", OpenBrowser, None),
        KeyBinding::new("ctrl-7", OpenSocial, None),
        KeyBinding::new("ctrl-8", OpenAnalytics, None),
        KeyBinding::new("ctrl-9", OpenConverter, None),
        KeyBinding::new("ctrl-tab", NextSection, None),
        KeyBinding::new("ctrl-shift-tab", PreviousSection, None),
        KeyBinding::new("alt-1", SwitchToSection1, None),
        KeyBinding::new("alt-2", SwitchToSection2, None),
        KeyBinding::new("alt-3", SwitchToSection3, None),
        KeyBinding::new("alt-4", SwitchToSection4, None),
        KeyBinding::new("alt-5", SwitchToSection5, None),
        KeyBinding::new("alt-6", SwitchToSection6, None),
        KeyBinding::new("alt-7", SwitchToSection7, None),
        KeyBinding::new("alt-8", SwitchToSection8, None),
        KeyBinding::new("alt-9", SwitchToSection9, None),
    ]);
}

/// Installs the menus; call again when a label that follows state changes.
fn install_menus(app_menu_bar: &Entity<AppMenuBar>, nav: Nav, cx: &mut App) {
    cx.set_menus(build_menus(nav));
    let owned = build_menus(nav)
        .into_iter()
        .map(|menu| menu.owned())
        .collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    app_menu_bar.update(cx, |menu_bar, cx| menu_bar.reload(cx));
}

fn build_menus(nav: Nav) -> Vec<Menu> {
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu {
        name: name.into(),
        items,
        disabled: false,
    };
    vec![
        menu(
            "File",
            vec![
                MenuItem::action("New Note", OpenNotes),
                MenuItem::action("Convert / Compress...", OpenConverter),
                MenuItem::separator(),
                MenuItem::action("Quit", Quit),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Toggle File Tree", ToggleFileTree),
                MenuItem::action(nav.menu_label(), ToggleNavigation),
                MenuItem::separator(),
                MenuItem::action("Notes", OpenNotes),
                MenuItem::action("Asset Library", OpenAssets),
                MenuItem::action("Content Calendar", OpenCalendar),
            ],
        ),
        menu(
            "Post",
            vec![
                MenuItem::action("Post Draft", OpenPostEditor),
                MenuItem::action("Content Calendar", OpenCalendar),
            ],
        ),
        menu("Board", vec![MenuItem::action("Storyboard", OpenStoryboard)]),
        menu(
            "Browser",
            vec![
                MenuItem::action("Browser", OpenBrowser),
                MenuItem::action("SNS Columns", OpenSocial),
                MenuItem::action("Analytics", OpenAnalytics),
            ],
        ),
        menu(
            "Window",
            vec![
                MenuItem::action("Close Pane", ClosePane),
                MenuItem::separator(),
                MenuItem::action("Next Section", NextSection),
                MenuItem::action("Previous Section", PreviousSection),
                MenuItem::separator(),
                MenuItem::action("New Section", NewSection),
                MenuItem::action("Close Section", CloseSection),
            ],
        ),
        menu(
            "Help",
            vec![MenuItem::action(format!("About {APP_NAME}"), About)],
        ),
    ]
}

/// Folders the app will keep in a workspace. Sample data until the real file
/// tree is wired to disk.
fn sample_workspace() -> Vec<TreeItem> {
    let file = |path: &'static str, name: &'static str| TreeItem::new(path, name);
    vec![
        TreeItem::new("notes", "notes").expanded(true).children([
            file("notes/ideas.md", "ideas.md"),
            file("notes/brand-voice.md", "brand-voice.md"),
        ]),
        TreeItem::new("clips", "clips").children([file("clips/sample.md", "sample.md")]),
        TreeItem::new("projects", "projects")
            .expanded(true)
            .children([TreeItem::new("projects/launch-video", "launch-video")
                .expanded(true)
                .children([
                    file("projects/launch-video/script.md", "script.md"),
                    file(
                        "projects/launch-video/storyboard.excalidraw",
                        "storyboard.excalidraw",
                    ),
                ])]),
        TreeItem::new("posts", "posts").children([file("posts/draft.md", "draft.md")]),
        TreeItem::new("assets", "assets").children([
            TreeItem::new("assets/images", "images"),
            TreeItem::new("assets/videos", "videos"),
        ]),
        TreeItem::new("analytics", "analytics"),
        TreeItem::new("inbox", "inbox"),
    ]
}
