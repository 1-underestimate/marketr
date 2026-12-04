//! The active section's tiling panes: split groups, pane cards, their
//! browser-like tabs, and dragging a tab to another pane or section.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::DropdownMenu as _,
    resizable::{h_resizable, resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use std::time::Duration;

use super::Shell;
use super::actions;
use super::browser::PageTab;
use crate::commands::{Command, Labels};
use crate::panes::{Node, PaneKind, SplitAxis};
use crate::social;
use crate::ui;
use crate::views;

/// What a tab in a pane's strip stands for.
enum StripTab {
    /// The pane itself: the one tab of most panes.
    Pane,
    /// A page of a Browser pane.
    Page(PageTab),
    /// A column of an SNS Columns pane.
    Column(PageTab),
    /// An open note of a Notes pane (or its empty tab).
    Note(PageTab),
}

/// What a tab with an id belongs to, for what a click and a close do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabFamily {
    Page,
    Column,
    Note,
}

/// Whether a tab of a strip is as it is, was just added, or was closed
/// and is drawn a moment longer (told from other ghosts by the number).
#[derive(Clone, Copy, PartialEq, Eq)]
enum TabMotion {
    Still,
    Entering,
    Leaving(u64),
}

/// The pane of a split that is opening or closing.
#[derive(Clone, Copy)]
struct Moving {
    /// It is the split's second child, not its first.
    second: bool,
    /// It is closing, not opening.
    leaving: bool,
    pane: u32,
}

/// A button's place in a tab strip, beside the tabs. A press on it neither
/// starts a drag nor focuses the pane first.
fn strip_control() -> Div {
    div()
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// What the cursor carries while a pane's tab is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DraggedTab {
    pub(super) section: u32,
    pub(super) pane: u32,
    pub(super) kind: PaneKind,
    /// The page, note or column the tab stands for, in a strip with
    /// several: dropped on another tab of its strip, it takes that place.
    tab: Option<(TabFamily, usize)>,
}

impl DraggedTab {
    /// Whether the drag comes from anywhere but `pane` of `section`.
    pub(super) fn is_other_pane(&self, section: u32, pane: u32) -> bool {
        self.section != section || self.pane != pane
    }

    /// A column of an SNS Columns pane, carried from its cell or chip in
    /// the pane's row (`social_deck`): it carries the pane too.
    pub(super) fn column(section: u32, pane: u32, column: usize) -> Self {
        Self {
            section,
            pane,
            kind: PaneKind::Social,
            tab: Some((TabFamily::Column, column)),
        }
    }

    /// The column it carries, when it comes from the row of `pane` of
    /// `section`.
    pub(super) fn column_from(&self, section: u32, pane: u32) -> Option<usize> {
        match self.tab {
            Some((TabFamily::Column, column)) if !self.is_other_pane(section, pane) => Some(column),
            _ => None,
        }
    }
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

impl Shell {
    pub(super) fn render_node(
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
                if let Some(moving) = self.moving_child(section, first, second) {
                    return self.render_moving_split(
                        section,
                        (*id, *axis),
                        (first, second),
                        moving,
                        scale,
                        cx,
                    );
                }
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

    /// The child of a split that is opening or closing, when exactly one
    /// of the two is. Two at once (a pair that was turned side by side)
    /// fade where they are.
    fn moving_child(&self, section: u32, first: &Node, second: &Node) -> Option<Moving> {
        let state = |node: &Node| match node {
            Node::Leaf { id, .. } if self.closing.contains(&(section, *id)) => Some((*id, true)),
            Node::Leaf { id, .. } if self.entering.contains(&(section, *id)) => Some((*id, false)),
            _ => None,
        };
        match (state(first), state(second)) {
            (Some((pane, leaving)), None) => Some(Moving {
                second: false,
                leaving,
                pane,
            }),
            (None, Some((pane, leaving))) => Some(Moving {
                second: true,
                leaving,
                pane,
            }),
            _ => None,
        }
    }

    /// A split while one of its two panes opens or closes: the pane's share
    /// grows from nothing (or shrinks to nothing) and its neighbour gives
    /// (or takes) the room, so the layout slides instead of jumping. It
    /// starts and ends where the resizable split draws the same two.
    fn render_moving_split(
        &self,
        section: u32,
        (split, axis): (u32, SplitAxis),
        (first, second): (&Node, &Node),
        moving: Moving,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The first child's share at rest. A new split has no sizes yet and
        // starts even.
        let ratio = self.split_ratio(section, split, cx).unwrap_or(0.5);
        let rest = if moving.second { 1. - ratio } else { ratio };
        let (ms, tag) = if moving.leaving {
            (ui::PANE_EXIT_MS, "exit")
        } else {
            (ui::PANE_ENTER_MS, "enter")
        };
        let key = format!("split-{tag}-{section}-{split}-{}", moving.pane);
        let leaving = moving.leaving;

        let mut children = Vec::with_capacity(2);
        for (node, is_second) in [(first, false), (second, true)] {
            let moves = is_second == moving.second;
            let child = div()
                // A share near nothing is narrower than the pane's content.
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .child(self.render_node(section, node, scale, cx))
                .with_animation(
                    SharedString::from(format!("{key}-{}", u8::from(is_second))),
                    Animation::new(Duration::from_millis(ms)).with_easing(ui::settle),
                    move |slot, delta| {
                        let grown = if leaving { 1. - delta } else { delta };
                        let share = if moves { rest * grown } else { 1. - rest * grown };
                        match axis {
                            SplitAxis::Horizontal => slot.h_full().w(relative(share)),
                            SplitAxis::Vertical => slot.w_full().h(relative(share)),
                        }
                    },
                );
            children.push(child);
        }
        let group = match axis {
            SplitAxis::Horizontal => div().flex().flex_row(),
            SplitAxis::Vertical => div().flex().flex_col(),
        };
        group.size_full().children(children).into_any_element()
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
        // A closing pane is no place to drop a tab on.
        let leaving = self.closing.contains(&(section, id));
        // An SNS Columns pane showing its columns draws its own row where
        // the strip is: each column's header is its tab (`social_deck`).
        let own_row = kind == PaneKind::Social && self.draws_column_row(section, id);

        // Browser and SNS Columns panes show their browsers; until those
        // exist (and where there is no embedded browser) the placeholder.
        let content = match kind {
            // The empty tab: what it can become.
            PaneKind::Welcome => Some(self.render_new_tab(section, id, cx)),
            PaneKind::Browser => self.browser_view(section, id),
            PaneKind::Social => self.social_columns(section, id, cx),
            // The graph takes the note's place while it is switched on.
            PaneKind::Notes if self.notes_graph => Some(self.render_graph(section, id, cx)),
            PaneKind::Notes => self.note_view(section, id),
            PaneKind::Storyboard => Some(self.render_storyboard(section, id, cx)),
            PaneKind::Assets => self.asset_view(section, id),
            PaneKind::PostEditor => Some(self.render_post_draft(section, id, cx)),
            PaneKind::Calendar => Some(self.render_calendar(section, id, cx)),
            PaneKind::Converter => Some(self.render_converter(section, id, cx)),
            // A video, a sound or a PDF plays in the pane.
            PaneKind::Preview => self.media_view(section, id, cx),
            PaneKind::Clips => self.clips_view(section, id),
            _ => None,
        }
        .unwrap_or_else(|| {
            views::render(
                kind,
                views::ViewState {
                    notes_graph: self.notes_graph,
                    preview: self.opened.preview.as_ref(),
                },
                cx,
            )
        });
        let body = div()
            .flex_1()
            .min_h_0()
            // Children clip to a rectangle, so anything flush with the card's
            // corners has to round them itself.
            .rounded_b(ui::card_inner_radius())
            .when(own_row, |body| body.rounded_t(ui::card_inner_radius()))
            .overflow_hidden()
            .child(content);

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
                if !leaving && drag.is_other_pane(section, id) {
                    style.border_color(cx.theme().drag_border)
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                this.drop_on_pane(drag, section, id, cx)
            }))
            .when(!own_row, |card| card.child(self.render_tab_strip(section, id, kind, focused, scale, cx)))
            .child(body)
            // Lights the card from the top where a drop would land; the
            // content below stays clear.
            .child(
                drop_veil(
                    move |drag| !leaving && drag.is_other_pane(section, id),
                    ui::pane_drop_glow,
                )
                .rounded(ui::card_inner_radius()),
            );

        // A new pane fades in, growing into its place, and a closing one
        // fades out; the split around it moves the room (see
        // `render_moving_split`). Only those two are animated: a pane that
        // merely moved in the tree is drawn as it is.
        let slot = div().size_full().child(card);
        if self.closing.contains(&(section, id)) {
            slot.p(ui::half_gap())
                .with_animation(
                    SharedString::from(format!("pane-exit-{section}-{id}")),
                    Animation::new(Duration::from_millis(ui::PANE_EXIT_MS)),
                    |slot, delta| slot.opacity(1. - delta),
                )
                .into_any_element()
        } else if self.entering.contains(&(section, id)) {
            slot.with_animation(
                SharedString::from(format!("pane-enter-{section}-{id}")),
                Animation::new(Duration::from_millis(ui::PANE_ENTER_MS)).with_easing(ui::settle),
                |slot, delta| {
                    slot.opacity(delta)
                        .p(px(ui::GAP / 2. + (1. - delta) * ui::PANE_ENTER_INSET))
                },
            )
            .into_any_element()
        } else {
            slot.p(ui::half_gap()).into_any_element()
        }
    }

    /// The strip on top of a pane's card. Most panes have the one tab, the
    /// pane itself. A Browser pane has a tab per page and an SNS Columns
    /// pane a tab per column, like a browser's tab strip.
    fn render_tab_strip(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        focused: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pages = self.strip_pages(section, id, kind, cx);
        let several = pages.is_some();
        let own = |page: PageTab| match kind {
            PaneKind::Browser => StripTab::Page(page),
            PaneKind::Social => StripTab::Column(page),
            _ => StripTab::Note(page),
        };
        let mut strip = h_flex()
            .flex_none()
            .h(px(ui::TAB_STRIP_HEIGHT))
            .px(px(ui::TAB_STRIP_PADDING_X))
            .items_end()
            .rounded_t(ui::card_inner_radius())
            .bg(ui::strip(cx));
        match pages {
            None => {
                let tab = (StripTab::Pane, TabMotion::Still);
                strip = strip.child(self.render_tab(section, id, kind, focused, scale, tab, cx));
            }
            Some(pages) => {
                // Closed tabs shrink away where they were, among the rest.
                let mut ghosts = self.strips.ghosts(section, id).peekable();
                let mut place = 0;
                for page in pages {
                    while let Some(ghost) = ghosts.next_if(|ghost| ghost.index <= place) {
                        let tab = (own(ghost.tab.clone()), TabMotion::Leaving(ghost.serial));
                        strip = strip.child(self.render_tab(section, id, kind, focused, scale, tab, cx));
                        place += 1;
                    }
                    let motion = if self.strips.is_entering(section, id, page.id) {
                        TabMotion::Entering
                    } else {
                        TabMotion::Still
                    };
                    let tab = (own(page), motion);
                    strip = strip.child(self.render_tab(section, id, kind, focused, scale, tab, cx));
                    place += 1;
                }
                for ghost in ghosts {
                    let tab = (own(ghost.tab.clone()), TabMotion::Leaving(ghost.serial));
                    strip = strip.child(self.render_tab(section, id, kind, focused, scale, tab, cx));
                }
            }
        }
        match kind {
            PaneKind::Browser if several => strip.child(self.render_new_tab_button(section, id, cx)),
            // Its tabs close columns, so the pane has a button of its own.
            PaneKind::Social if several => strip
                .child(self.render_add_column_button(section, id))
                .child(div().flex_1())
                .child(self.render_close_pane_button(section, id, cx)),
            PaneKind::Notes => strip
                .when(several, |strip| strip.child(self.render_new_note_tab_button(section, id, cx)))
                .child(div().flex_1())
                .children(self.render_note_mode_toggle(section, id, cx))
                .child(self.render_graph_toggle(section, id, cx)),
            PaneKind::Storyboard => strip
                .children(self.render_board_switcher(section, id, cx))
                .child(div().flex_1())
                .children(self.render_storyboard_toggle(section, id, cx)),
            _ => strip,
        }
    }

    /// The + after a Browser pane's tabs: another page in this pane. It has
    /// no key; Ctrl+T is New Tab, the empty tab.
    fn render_new_tab_button(&self, section: u32, id: u32, cx: &mut Context<Self>) -> impl IntoElement {
        strip_control().pl(px(ui::TAB_GAP)).child(
            Button::new(SharedString::from(format!("new-tab-{section}-{id}")))
                .ghost()
                .xsmall()
                .rounded(px(ui::PILL_RADIUS))
                .icon(Icon::default().path("icons/plus.svg"))
                .tooltip("New browser tab")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.focus_pane(section, id, cx);
                    this.new_browser_tab(section, id, None, cx);
                })),
        )
    }

    /// The + after a Notes pane's tabs: an empty tab to open a note in.
    fn render_new_note_tab_button(&self, section: u32, id: u32, cx: &mut Context<Self>) -> impl IntoElement {
        strip_control().pl(px(ui::TAB_GAP)).child(
            Button::new(SharedString::from(format!("new-note-tab-{section}-{id}")))
                .ghost()
                .xsmall()
                .rounded(px(ui::PILL_RADIUS))
                .icon(Icon::default().path("icons/plus.svg"))
                .tooltip("New tab")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.focus_pane(section, id, cx);
                    this.new_note_tab(section, id, cx);
                })),
        )
    }

    /// The + after an SNS Columns pane's tabs: a menu of the sites a
    /// column can show, from the registry.
    fn render_add_column_button(&self, section: u32, id: u32) -> impl IntoElement {
        strip_control().pl(px(ui::TAB_GAP)).child(
            Button::new(SharedString::from(format!("add-column-{section}-{id}")))
                .ghost()
                .xsmall()
                .rounded(px(ui::PILL_RADIUS))
                .icon(Icon::default().path("icons/plus.svg"))
                .dropdown_menu(|menu, _, _| {
                    social::SITES.iter().fold(menu, |menu, site| {
                        let command = Command::AddColumn(site.id);
                        menu.menu_with_icon(
                            command.title(Labels::default()),
                            Icon::default().path(command.icon_path()),
                            actions::action(command),
                        )
                    })
                }),
        )
    }

    /// Closes the pane, at the right end of a strip whose tabs close
    /// something else.
    fn render_close_pane_button(&self, section: u32, id: u32, cx: &mut Context<Self>) -> impl IntoElement {
        strip_control().child(
            Button::new(SharedString::from(format!("close-pane-{section}-{id}")))
                .ghost()
                .xsmall()
                .rounded(px(ui::PILL_RADIUS))
                .icon(Icon::default().path("icons/x.svg"))
                .tooltip_with_action(
                    "Close pane",
                    actions::action(Command::ClosePane).as_ref(),
                    None,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.close_pane(section, id, cx))),
        )
    }

    /// The Notes pane's switch between the editor and the graph.
    fn render_graph_toggle(&self, section: u32, id: u32, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.notes_graph;
        let button = Button::new(SharedString::from(format!("graph-{section}-{id}")))
            .xsmall()
            .icon(Icon::default().path(Command::ToggleNotesGraph.icon_path()))
            .tooltip(if on { "Show editor (Ctrl+G)" } else { "Show graph (Ctrl+G)" })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_notes_graph(cx)));
        // Filled while the graph shows, so the state reads at a glance.
        let button = if on { button.primary() } else { button.ghost() };
        div()
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            // The strip's press focuses the pane; the button only toggles.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button)
    }

    /// Closes what a tab with an id stands for.
    fn close_strip_tab(&mut self, section: u32, pane: u32, tab: usize, family: TabFamily, cx: &mut Context<Self>) {
        match family {
            TabFamily::Page => self.close_browser_tab(section, pane, tab, cx),
            TabFamily::Column => self.remove_column(tab, cx),
            TabFamily::Note => self.close_note_tab(section, pane, tab, cx),
        }
    }

    /// A tab: icon, title and close button. The pane's current tab flows
    /// into its card, like the current tab in a browser; the focused pane's
    /// is lit orange, the others stay plain with muted text until the
    /// pointer is on them. A page or column that is not showing is a tab
    /// without a card behind it; a click shows it.
    fn render_tab(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        focused: bool,
        scale: f32,
        (tab, motion): (StripTab, TabMotion),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // A closed tab is only a picture of itself: nothing on it acts.
        let ghost = matches!(motion, TabMotion::Leaving(_));
        // An empty tab alone in its section has nothing to close: closing
        // it would only bring another.
        let closable = !self.is_lone_blank(section, id);
        let (page, family) = match &tab {
            StripTab::Pane => (None, TabFamily::Page),
            StripTab::Page(page) => (Some(page), TabFamily::Page),
            StripTab::Column(column) => (Some(column), TabFamily::Column),
            StripTab::Note(note) => (Some(note), TabFamily::Note),
        };
        // The tab whose content the pane shows, and whether it is lit.
        let current = page.is_none_or(|page| page.active);
        let lit = focused && current;
        let page_id = page.map(|page| page.id);
        // What a press, a drop or a drag on the tab acts on.
        let live_id = page_id.filter(|_| !ghost);
        let title: SharedString = page.map_or_else(|| kind.title().into(), |page| page.title.clone());
        // A column shows its site's mark, in the site's colour.
        let mark = page.and_then(|page| page.mark);

        let theme = cx.theme();
        let card = ui::card(cx);
        let group = SharedString::from(match (page_id, motion) {
            (Some(page), TabMotion::Leaving(serial)) => format!("tab-{section}-{id}-{page}-gone-{serial}"),
            (Some(page), _) => format!("tab-{section}-{id}-{page}"),
            (None, _) => format!("tab-{section}-{id}"),
        });
        let width = ui::tab_width_guess(&title);
        let (fg, finish) = if lit {
            (theme.foreground, ui::TabFinish::focused(cx))
        } else {
            (theme.muted_foreground, ui::TabFinish::plain())
        };
        let hover_fg = theme.foreground;
        let primary = theme.primary;
        // A mark the surface under it would hide (white on the light
        // theme) takes the text colour.
        let behind = if current { card } else { ui::strip(cx) };
        let mark = mark.map(|(path, colour)| (path, ui::mark_colour(colour, behind, theme.foreground)));
        let close_opacity = if lit {
            ui::CLOSE_FOCUSED_OPACITY
        } else {
            ui::CLOSE_IDLE_OPACITY
        };

        let close_button = Button::new(SharedString::from(format!("close-{group}")))
            .ghost()
            .xsmall()
            .rounded(px(ui::PILL_RADIUS))
            .icon(Icon::default().path("icons/x.svg"));
        let close_button = match (page_id, family) {
            _ if ghost => close_button,
            // Ctrl+W closes the focused pane; this button, its own.
            (None, _) => close_button
                .tooltip_with_action(
                    "Close pane",
                    actions::action(Command::ClosePane).as_ref(),
                    None,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.close_pane(section, id, cx))),
            (Some(tab), family) => close_button
                .tooltip(if family == TabFamily::Column { "Close column" } else { "Close tab" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_strip_tab(section, id, tab, family, cx);
                })),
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
            .child(close_button);

        let label = h_flex()
            .min_w_0()
            .h_full()
            .pl(px(ui::TAB_PADDING_LEFT))
            // Without a close button, as much room right as left.
            .pr(px(if closable {
                ui::TAB_PADDING_RIGHT
            } else {
                ui::TAB_PADDING_LEFT
            }))
            .gap(px(ui::TAB_GAP))
            .items_center()
            .child(match mark {
                Some((path, colour)) => Icon::default()
                    .path(path)
                    .small()
                    .flex_none()
                    .text_color(colour)
                    .when(!current, |icon| icon.opacity(ui::TAB_MARK_IDLE_OPACITY)),
                None => Icon::default()
                    .path(kind.icon_path())
                    .small()
                    .flex_none()
                    // Unlit, it takes the tab's text colour and brightens
                    // with it under the pointer.
                    .when(lit, |icon| icon.text_color(primary)),
            })
            .child(
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(lit, |this| this.font_weight(FontWeight::MEDIUM))
                    .child(title),
            )
            .children(closable.then_some(close));

        let tab = div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .flex()
            // Shrinks with a narrow pane: the title ellipsizes and the close
            // button stays in view. Among several, each keeps room to click.
            .flex_shrink_1()
            .min_w(px(if page_id.is_some() { ui::PAGE_TAB_MIN_WIDTH } else { 0. }))
            .max_w(px(ui::TAB_MAX_WIDTH))
            .h(px(ui::TAB_HEIGHT))
            .rounded_t(px(ui::TAB_RADIUS))
            .text_size(px(ui::TAB_TEXT_SIZE))
            .text_color(fg)
            .when(current, |this| {
                this.bg(card).children(ui::current_tab_layers(
                    card,
                    ui::TAB_RADIUS,
                    ui::TAB_FOOT,
                    finish,
                    scale,
                ))
            })
            .when(!lit, |this| {
                this.hover(move |style| style.text_color(hover_fg))
            })
            .child(label)
            // Another tab of this strip dropped here takes this place.
            .when_some(live_id, |this, target| {
                let from_this_strip = move |drag: &DraggedTab| {
                    drag.section == section
                        && drag.pane == id
                        && drag.tab.is_some_and(|(of, tab)| of == family && tab != target)
                };
                this.drag_over::<DraggedTab>(move |style, drag, _, cx| {
                    if from_this_strip(drag) {
                        style.bg(cx.theme().drop_target)
                    } else {
                        style
                    }
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                    if !from_this_strip(drag) {
                        return;
                    }
                    let Some((_, tab)) = drag.tab else {
                        return;
                    };
                    match family {
                        TabFamily::Page => this.move_browser_tab(section, id, tab, target, cx),
                        TabFamily::Column => this.move_column_to(tab, target, cx),
                        TabFamily::Note => this.move_note_tab(section, id, tab, target, cx),
                    }
                }))
            })
            // A click on a page or a column shows it.
            .when_some(live_id, |this, tab| {
                this.on_click(cx.listener(move |this, _, _, cx| match family {
                    TabFamily::Page => this.activate_browser_tab(section, id, tab, cx),
                    TabFamily::Column => this.select_column(tab, cx),
                    TabFamily::Note => this.activate_note_tab(section, id, tab, cx),
                }))
            })
            // An empty tab holds nothing to carry anywhere, nor does a
            // closing pane.
            .when(kind != PaneKind::Welcome && !ghost && !self.closing.contains(&(section, id)), |this| {
                // Any of a pane's tabs carries the pane.
                this.on_drag(
                    DraggedTab {
                        section,
                        pane: id,
                        kind,
                        tab: page_id.map(|tab| (family, tab)),
                    },
                    |drag, _, _, cx| cx.new(|_| TabPreview { kind: drag.kind }),
                )
            })
            .when(closable && !ghost, |this| {
                // A middle click closes what the tab stands for, like its
                // close button. GPUI drags and the card's focus only follow
                // the left button, so neither happens first, and the pane
                // is found by its id, not by focus.
                this.on_aux_click(cx.listener(
                    move |this, event: &ClickEvent, _, cx| {
                        if !event.is_middle_click() {
                            return;
                        }
                        match page_id {
                            None => this.close_pane(section, id, cx),
                            Some(tab) => this.close_strip_tab(section, id, tab, family, cx),
                        }
                    },
                ))
            });

        // A tab that was just added opens from nothing; a closed one
        // shrinks away. The tab keeps its own width inside, so it is
        // uncovered (or covered), not squeezed.
        let slot = || {
            div()
                .flex()
                .flex_shrink_1()
                .min_w_0()
                .h(px(ui::TAB_HEIGHT))
                .overflow_hidden()
        };
        match motion {
            TabMotion::Still => tab.into_any_element(),
            TabMotion::Entering => slot()
                .child(tab)
                .with_animation(
                    SharedString::from(format!("{group}-enter")),
                    Animation::new(Duration::from_millis(ui::TAB_ENTER_MS)).with_easing(ui::settle),
                    move |slot, delta| slot.max_w(px(width * delta)).opacity(delta),
                )
                .into_any_element(),
            TabMotion::Leaving(_) => slot()
                .child(tab)
                .with_animation(
                    SharedString::from(format!("{group}-exit")),
                    Animation::new(Duration::from_millis(ui::TAB_EXIT_MS)).with_easing(ui::settle),
                    move |slot, delta| slot.max_w(px(width * (1. - delta))).opacity(1. - delta),
                )
                .into_any_element(),
        }
    }
}

/// A see-through cover over a drop zone. While a dragged tab for which `lit`
/// holds is over it, it fills with `fill` and takes the drag border colour;
/// it lets every press through. Absolute, so its border never moves the
/// layout; round it to fit the zone.
pub(super) fn drop_veil(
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
