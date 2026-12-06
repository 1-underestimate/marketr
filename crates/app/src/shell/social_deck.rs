//! The row on top of an SNS Columns pane. It stands where the tab strip
//! stands, and the tab is the column's header: one cell per column that
//! shows, as wide as its column and directly above it, with the hairline
//! between two columns running up through the row. A cell holds the
//! site's mark and name, Back, Reload (Stop while loading), Home, More and
//! Close. The columns that do not fit are chips (the site's mark alone) at
//! the end of the row on the side where they are; the last cell ends with
//! Add Column and Close Tab. In the focused pane the selected column's
//! cell carries the "here now" mark.
//!
//! The state here is where each pane's run starts (saved with the layout),
//! how wide its row was at the last frame, and the open More menu. What
//! changes them is `social`; the rules are `crate::social`.

use std::collections::HashMap;

use crate::persist::SavedRun;
use crate::social;

/// The rows' state, kept by the shell.
#[derive(Default)]
pub(super) struct DeckState {
    /// Where each SNS Columns pane's run starts, by (section id, pane id):
    /// a place in the column order. Saved.
    first: HashMap<(u32, u32), usize>,
    /// How wide each pane's row was at the last frame.
    width: HashMap<(u32, u32), f32>,
    /// The More menu that is open, and where each More button was drawn.
    #[cfg(windows)]
    menu: on_windows::MenuState,
}

impl DeckState {
    /// The runs of a saved layout.
    pub(super) fn new(saved: Vec<SavedRun>) -> Self {
        Self {
            first: saved
                .into_iter()
                .map(|run| ((run.section, run.pane), run.first))
                .collect(),
            ..Self::default()
        }
    }

    /// Where `pane`'s run starts, if it has one of its own.
    pub(super) fn first(&self, section: u32, pane: u32) -> Option<usize> {
        self.first.get(&(section, pane)).copied()
    }

    pub(super) fn set_first(&mut self, section: u32, pane: u32, first: usize) {
        self.first.insert((section, pane), first);
    }

    /// The column at `index` closed: each run moves as `social::after_close`
    /// says, so it keeps showing the same columns.
    pub(super) fn closed(&mut self, index: usize) {
        for first in self.first.values_mut() {
            *first = social::after_close(*first, index);
        }
    }

    /// How wide `pane`'s row was at the last frame.
    pub(super) fn width(&self, section: u32, pane: u32) -> Option<f32> {
        self.width.get(&(section, pane)).copied()
    }

    /// Whether the width changed by a pixel or more (less is a rounding
    /// of the layout, not a resize).
    pub(super) fn set_width(&mut self, section: u32, pane: u32, width: f32) -> bool {
        let before = self.width.insert((section, pane), width);
        before.is_none_or(|before| (before - width).abs() >= 1.)
    }

    /// Keeps only the panes for which `live` holds.
    pub(super) fn retain(&mut self, live: impl Fn(&(u32, u32)) -> bool) {
        self.first.retain(|key, _| live(key));
        self.width.retain(|key, _| live(key));
    }

    /// Panes `a` and `b` of `section` swapped what they show.
    pub(super) fn swap(&mut self, section: u32, a: u32, b: u32) {
        swap_keys(&mut self.first, section, a, b);
        swap_keys(&mut self.width, section, a, b);
    }

    /// A pane moved to another section and has a new id there: its run
    /// goes with it.
    pub(super) fn move_pane(&mut self, from: crate::pane_state::PaneKey, to: crate::pane_state::PaneKey) {
        crate::pane_state::move_pane(&mut self.first, from, to);
        crate::pane_state::move_pane(&mut self.width, from, to);
    }
}

fn swap_keys<T>(map: &mut HashMap<(u32, u32), T>, section: u32, a: u32, b: u32) {
    let first = map.remove(&(section, a));
    let second = map.remove(&(section, b));
    if let Some(value) = first {
        map.insert((section, b), value);
    }
    if let Some(value) = second {
        map.insert((section, a), value);
    }
}

#[cfg(not(windows))]
impl super::Shell {
    /// No embedded browser here: the pane keeps its strip and placeholder.
    pub(super) fn draws_column_row(&self, _section: u32, _pane: u32) -> bool {
        false
    }
}

#[cfg(windows)]
mod on_windows {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ops::Range;
    use std::rc::Rc;

    use gpui_kit::base::ElementExt as _;
    use gpui_kit::component::{
        ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        kbd::Kbd,
        menu::{DropdownMenu as _, PopupMenu},
        v_flex,
    };
    use gpui_kit::prelude::FluentBuilder as _;
    use gpui_kit::*;
    use web_pane::{BrowserView, OverlayKind, OverlayToken};

    use super::super::Shell;
    use super::super::actions;
    use super::super::tiles::DraggedTab;
    use crate::commands::{Command, Labels};
    use crate::panes::PaneKind;
    use crate::social::{self, Column, Move, Site};
    use crate::ui;

    /// A column of a pane: (section id, pane id, column id).
    type Key = (u32, u32, usize);

    /// The open More menu, and where each More button was drawn (the menu
    /// opens under its button).
    #[derive(Default)]
    pub(in super::super) struct MenuState {
        open: Option<Menu>,
        anchors: Rc<RefCell<HashMap<Key, Bounds<Pixels>>>>,
    }

    struct Menu {
        key: Key,
        /// The pages are cut around the menu while it shows: web-pane's
        /// popup overlay, the path the Browser's Extract menu takes.
        token: OverlayToken,
        /// Its cell was narrow: Back, Reload and Home are in it.
        folded: bool,
    }

    /// What a cell is drawn from.
    struct Cell {
        section: u32,
        pane: u32,
        column: Column,
        /// The first and the last cell of the row: they round the card's
        /// top corners, and hold the chips and the pane's controls.
        first: bool,
        last: bool,
        /// The chips at its left end (in the first cell) and at its right
        /// end (in the last), as places in the column order.
        before: Range<usize>,
        after: Range<usize>,
        /// Its column is the selected one; `lit`: and the pane has the
        /// focus, so the cell carries the "here now" mark.
        selected: bool,
        lit: bool,
        /// How wide it was at the last frame.
        width: f32,
    }

    /// What the cursor carries while a column's cell or chip is dragged:
    /// the site's mark and name.
    struct ColumnPreview {
        site: &'static Site,
    }

    impl Render for ColumnPreview {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let card = ui::card(cx);
            let theme = cx.theme();
            h_flex()
                .h(px(ui::PREVIEW_HEIGHT))
                .px(px(ui::PREVIEW_PADDING_X))
                .gap(px(ui::TAB_GAP))
                .items_center()
                .rounded(px(ui::PREVIEW_RADIUS))
                .bg(card)
                .border(px(ui::CARD_BORDER))
                .border_color(theme.primary)
                .opacity(ui::PREVIEW_OPACITY)
                .text_size(px(ui::TAB_TEXT_SIZE))
                .text_color(theme.foreground)
                .child(
                    Icon::default()
                        .path(self.site.icon)
                        .w(px(ui::DECK_MARK_SIZE))
                        .h(px(ui::DECK_MARK_SIZE))
                        .text_color(ui::mark_colour(self.site.accent, card, theme.foreground)),
                )
                .child(self.site.name)
        }
    }

    /// The sites a column can show, each as its Add command: the menu of
    /// Add Column.
    fn site_menu(menu: PopupMenu) -> PopupMenu {
        social::SITES.iter().fold(menu, |menu, site| {
            let command = Command::AddColumn(site.id);
            menu.menu_with_icon(
                command.title(Labels::default()),
                Icon::default().path(command.icon_path()),
                actions::action(command),
            )
        })
    }

    /// The hairline between chips and a cell's own parts.
    fn divider(cx: &App) -> Div {
        div()
            .flex_none()
            .w(px(ui::HAIRLINE))
            .h(px(ui::DECK_DIVIDER_HEIGHT))
            .mx(px(ui::DECK_DIVIDER_MARGIN))
            .bg(cx.theme().border)
    }

    impl Shell {
        /// Whether `pane` draws its row of columns in the strip's place:
        /// there are columns, and the pages of those it shows exist (they
        /// open with the first frame of their section).
        pub(in super::super) fn draws_column_row(&self, section: u32, pane: u32) -> bool {
            let columns = self.social.items();
            self.column_deck(section, pane)
                .run
                .any(|index| self.web.page((section, pane, columns[index].id)).is_some())
        }

        /// An SNS Columns pane's body: its row on top and the columns side
        /// by side under it, each the real site in its own browser. As many
        /// show as fit at their least width; a page that is not drawn is
        /// hidden and then suspended by the layer, so only what shows runs.
        /// Each cell and its page are one column of the same flex row, so
        /// the cell cannot drift from the page under it. With no columns,
        /// what the pane is for and a button to add one. `None` until the
        /// pages exist.
        pub(in super::super) fn social_columns(
            &self,
            section: u32,
            pane: u32,
            cx: &mut Context<Self>,
        ) -> Option<AnyElement> {
            let columns = self.social.items();
            if columns.is_empty() {
                return Some(self.render_no_columns(section, pane, cx));
            }
            let deck = self.column_deck(section, pane);
            let shown: Vec<(Column, Entity<BrowserView>)> = deck
                .run
                .clone()
                .filter_map(|index| {
                    let column = columns[index];
                    let view = self.web.page((section, pane, column.id))?.clone();
                    Some((column, view))
                })
                .collect();
            if shown.is_empty() {
                return None;
            }
            let focused = self.sections.active().panes.focused() == pane;
            let selected = self.selected_column();
            // As measured at the last frame; until then, room for all.
            let width = self
                .deck
                .width(section, pane)
                .map_or(f32::MAX, |width| width / shown.len() as f32);
            let border = cx.theme().border;
            let shell = cx.entity().downgrade();
            let mut row = h_flex()
                .size_full()
                .overflow_hidden()
                // Measured rather than computed: splits and docks resize it.
                .on_prepaint(move |bounds, _, cx| {
                    let width = f32::from(bounds.size.width);
                    let fit = (width / ui::SOCIAL_COLUMN_MIN_WIDTH).floor().max(1.) as usize;
                    let shell = shell.clone();
                    // After the frame: this one is being drawn.
                    cx.defer(move |cx| {
                        let _ = shell.update(cx, |shell, cx| {
                            shell.measured_columns(section, pane, fit, width, cx);
                        });
                    });
                });
            let last = shown.len() - 1;
            for (place, (column, view)) in shown.into_iter().enumerate() {
                let cell = Cell {
                    section,
                    pane,
                    column,
                    first: place == 0,
                    last: place == last,
                    before: if place == 0 { deck.before.clone() } else { 0..0 },
                    after: if place == last { deck.after.clone() } else { 0..0 },
                    selected: selected == Some(column.id),
                    lit: focused && selected == Some(column.id),
                    width,
                };
                let header = self.render_cell(&cell, &view, cx);
                row = row.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .border_color(border)
                        .when(place > 0, |column| column.border_l_1())
                        .child(header)
                        .child(div().flex_1().min_h_0().child(view)),
                );
            }
            Some(row.children(self.render_column_menu(section, pane, cx)).into_any_element())
        }

        /// A square button of the row: an icon, quiet until the pointer is
        /// on it. No tooltip: it would open under the page.
        fn row_button(&self, id: String, icon: &'static str, cx: &App) -> Button {
            Button::new(SharedString::from(id))
                .ghost()
                .xsmall()
                .text_color(cx.theme().muted_foreground)
                .w(px(ui::DECK_BUTTON_SIZE))
                .h(px(ui::DECK_BUTTON_SIZE))
                .rounded(px(ui::ROW_RADIUS))
                .child(
                    Icon::default()
                        .path(icon)
                        .w(px(ui::DECK_BUTTON_ICON_SIZE))
                        .h(px(ui::DECK_BUTTON_ICON_SIZE)),
                )
        }

        /// A button's place in a cell. A press on it selects the button's
        /// column and focuses the pane, as a press on the cell does, but
        /// starts no drag of the cell.
        fn column_control(&self, key: Key, button: impl IntoElement, cx: &mut Context<Self>) -> Div {
            let (section, pane, id) = key;
            div()
                .flex_none()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.press_column(section, pane, id, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(button)
        }

        /// A place in the row for what is not a column's own (a chip, Add
        /// Column, Close Tab): a press on it neither selects the cell it
        /// sits in nor starts a drag of it.
        fn row_control(child: impl IntoElement) -> Div {
            div()
                .flex_none()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(child)
        }

        /// A column's cell: its chips on the left (first cell), the site's
        /// mark and name, its buttons, then the chips on the right and the
        /// pane's controls (last cell). A press selects the column, a
        /// middle click closes it, and a drag onto another cell or chip
        /// moves it there.
        fn render_cell(&self, cell: &Cell, view: &Entity<BrowserView>, cx: &mut Context<Self>) -> AnyElement {
            let (section, pane, column) = (cell.section, cell.pane, cell.column);
            let (id, site) = (column.id, column.site);
            let key = (section, pane, id);
            let name = format!("deck-{section}-{pane}-{id}");
            let beside = social::beside_width(cell.before.len(), cell.after.len(), cell.last);
            let parts = social::cell_parts(cell.width, beside);
            let (can_go_back, loading) = {
                let page = view.read(cx);
                (page.can_go_back(), page.is_loading())
            };
            let surface = if cell.selected { ui::card(cx) } else { ui::strip(cx) };
            let theme = cx.theme();
            let (fg, primary, drop) = (theme.foreground, theme.primary, theme.drop_target);
            let mark = ui::mark_colour(site.accent, surface, fg);
            let radius = ui::card_inner_radius();

            // Back, Reload (Stop while loading) and Home, unless they fold
            // into More.
            let history = parts.history.then(|| {
                let back = {
                    let view = view.clone();
                    self.row_button(format!("{name}-back"), "icons/arrow-left.svg", cx)
                        .disabled(!can_go_back)
                        .on_click(move |_, _, cx| view.update(cx, |page, cx| page.back(cx)))
                };
                let reload = {
                    let view = view.clone();
                    let icon = if loading { "icons/x.svg" } else { "icons/rotate-cw.svg" };
                    self.row_button(format!("{name}-reload"), icon, cx).on_click(move |_, _, cx| {
                        view.update(cx, |page, cx| {
                            if page.is_loading() {
                                page.stop(cx);
                            } else {
                                page.reload(cx);
                            }
                        });
                    })
                };
                let home = {
                    let view = view.clone();
                    self.row_button(format!("{name}-home"), "icons/house.svg", cx)
                        .on_click(move |_, _, cx| view.update(cx, |page, cx| page.go_home(cx)))
                };
                [back, reload, home].map(|button| self.column_control(key, button, cx))
            });
            let more = {
                let anchors = self.deck.menu.anchors.clone();
                let open = self.deck.menu.open.as_ref().is_some_and(|menu| menu.key == key);
                let folded = !parts.history;
                let button = self
                    .row_button(format!("{name}-more"), "icons/ellipsis.svg", cx)
                    .selected(open)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_column_menu(key, folded, window, cx);
                    }));
                div()
                    .relative()
                    // Where the menu opens: under this button.
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                anchors.borrow_mut().insert(key, bounds);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(button)
            };
            let close = self
                .row_button(format!("{name}-close"), "icons/x.svg", cx)
                .on_click(cx.listener(move |this, _, _, cx| this.remove_column(id, cx)));
            let buttons = h_flex()
                .flex_none()
                .gap(px(ui::DECK_BUTTON_GAP))
                .items_center()
                .children(history.into_iter().flatten())
                .child(self.column_control(key, more, cx))
                .child(self.column_control(key, close, cx));

            // The chips of the columns left of the run, at the row's left end.
            let before = (!cell.before.is_empty()).then(|| {
                let chips = cell
                    .before
                    .clone()
                    .map(|index| self.render_column_chip(section, pane, self.social.items()[index], surface, cx))
                    .collect::<Vec<_>>();
                [
                    h_flex()
                        .flex_none()
                        .gap(px(ui::DECK_BUTTON_GAP))
                        .items_center()
                        .children(chips)
                        .into_any_element(),
                    divider(cx).into_any_element(),
                ]
            });
            // At the right end: the chips of the columns right of the run,
            // then Add Column and Close Tab.
            let after = cell.last.then(|| {
                let chips = cell
                    .after
                    .clone()
                    .map(|index| self.render_column_chip(section, pane, self.social.items()[index], surface, cx))
                    .collect::<Vec<_>>();
                let add = self
                    .row_button(format!("{name}-add"), "icons/plus.svg", cx)
                    .dropdown_menu(|menu, _, _| site_menu(menu));
                let close_tab = self
                    .row_button(format!("{name}-close-tab"), Command::ClosePane.icon_path(), cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.close_pane(section, pane, cx)));
                [
                    divider(cx).into_any_element(),
                    h_flex()
                        .flex_none()
                        .gap(px(ui::DECK_BUTTON_GAP))
                        .items_center()
                        .children(chips)
                        .child(Self::row_control(add))
                        .child(Self::row_control(close_tab))
                        .into_any_element(),
                ]
            });

            // The "here now" mark: an orange line along the top and the
            // lit tab's glow under it, inside the card's round corners.
            let here = cell.lit.then(|| {
                let glow = ui::TabFinish::focused(cx).glow;
                let fade = linear_gradient(
                    180.,
                    linear_color_stop(glow, 0.),
                    linear_color_stop(glow.opacity(0.), ui::GLOW_END),
                );
                [
                    div()
                        .absolute()
                        .inset_0()
                        .when(cell.first, |layer| layer.rounded_tl(radius))
                        .when(cell.last, |layer| layer.rounded_tr(radius))
                        .bg(fade)
                        .into_any_element(),
                    div()
                        .absolute()
                        .top_0()
                        .left(if cell.first { radius } else { px(0.) })
                        .right(if cell.last { radius } else { px(0.) })
                        .h(px(ui::DECK_HERE_LINE))
                        .bg(primary)
                        .into_any_element(),
                ]
            });

            let name_part = if parts.name {
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(ui::DECK_GAP))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(cell.selected, |name| name.font_weight(FontWeight::MEDIUM))
                    .child(site.name)
            } else {
                // The buttons stay at the right end.
                div().flex_1()
            };

            let from_this_row = move |drag: &DraggedTab| drag.column_from(section, pane).filter(|moved| *moved != id);
            h_flex()
                .id(SharedString::from(name))
                .relative()
                .flex_none()
                .w_full()
                .h(px(ui::TAB_STRIP_HEIGHT))
                .px(px(ui::DECK_CELL_PADDING_X))
                .gap(px(ui::DECK_GAP))
                .items_center()
                .bg(surface)
                .when(cell.first, |cell| cell.rounded_tl(radius))
                .when(cell.last, |cell| cell.rounded_tr(radius))
                .text_size(px(ui::TAB_TEXT_SIZE))
                .text_color(fg)
                .children(here.into_iter().flatten())
                .children(before.into_iter().flatten())
                .child(
                    Icon::default()
                        .path(site.icon)
                        .w(px(ui::DECK_MARK_SIZE))
                        .h(px(ui::DECK_MARK_SIZE))
                        .flex_none()
                        .text_color(mark),
                )
                .child(name_part)
                .child(buttons)
                .children(after.into_iter().flatten())
                // A press selects the column; the card under it focuses the
                // pane. Nothing moves: the column shows already.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.select_column(id, cx)),
                )
                // A middle click closes the column, as on a tab.
                .on_aux_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if event.is_middle_click() {
                        this.remove_column(id, cx);
                    }
                }))
                .on_drag(DraggedTab::column(section, pane, id), move |_, _, _, cx| {
                    cx.new(|_| ColumnPreview { site })
                })
                // Another column of this row dropped here takes this place.
                .drag_over::<DraggedTab>(move |style, drag, _, _| {
                    if from_this_row(drag).is_some() { style.bg(drop) } else { style }
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                    if let Some(moved) = from_this_row(drag) {
                        this.move_column_to(moved, id, cx);
                    }
                }))
                .into_any_element()
        }

        /// A column that does not fit: the site's mark alone, quiet (in the
        /// muted text colour, as an idle icon is, so it does not read as a
        /// cell's own mark). Under the pointer the mark takes the site's
        /// colour and its name grows beside it (a tooltip would open under
        /// the page). A click brings the column into view with the least
        /// sliding and selects it; a drag onto a cell or another chip moves
        /// it there.
        fn render_column_chip(&self, section: u32, pane: u32, column: Column, behind: Hsla, cx: &mut Context<Self>) -> Div {
            let (id, site) = (column.id, column.site);
            let group = SharedString::from(format!("deck-chip-{section}-{pane}-{id}"));
            let theme = cx.theme();
            let (fg, muted, hover, drop) = (theme.foreground, theme.muted_foreground, theme.secondary, theme.drop_target);
            let mark = ui::mark_colour(site.accent, behind, fg);
            let icon = |colour: Hsla| {
                Icon::default()
                    .path(site.icon)
                    .w(px(ui::DECK_MARK_SIZE))
                    .h(px(ui::DECK_MARK_SIZE))
                    .text_color(colour)
            };
            let from_this_row = move |drag: &DraggedTab| drag.column_from(section, pane).filter(|moved| *moved != id);
            let chip = h_flex()
                .id(group.clone())
                .group(group.clone())
                .flex_none()
                .h(px(ui::DECK_CHIP_SIZE))
                .min_w(px(ui::DECK_CHIP_SIZE))
                .px(px((ui::DECK_CHIP_SIZE - ui::DECK_MARK_SIZE) / 2.))
                .items_center()
                .rounded(px(ui::ROW_RADIUS))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                // The quiet mark and the coloured one, one over the other:
                // the pointer swaps them.
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .size(px(ui::DECK_MARK_SIZE))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .group_hover(group.clone(), |style| style.opacity(0.))
                                .child(icon(muted)),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .opacity(0.)
                                .group_hover(group.clone(), |style| style.opacity(1.))
                                .child(icon(mark)),
                        ),
                )
                .child(
                    div()
                        // An id keeps its hover state between frames: the
                        // width is laid out before the chip's hover is known
                        // in a frame, so without one the name never grows.
                        .id(SharedString::from(format!("{group}-name")))
                        .max_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(ui::TAB_TEXT_SIZE))
                        .text_color(fg)
                        .group_hover(group, |style| {
                            style
                                .max_w(px(ui::DECK_CHIP_NAME_MAX_WIDTH))
                                .pl(px(ui::DECK_CHIP_NAME_GAP))
                        })
                        .child(site.name),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.focus_pane(section, pane, cx);
                    this.bring_column_into_view(section, pane, id, cx);
                }))
                .on_drag(DraggedTab::column(section, pane, id), move |_, _, _, cx| {
                    cx.new(|_| ColumnPreview { site })
                })
                .drag_over::<DraggedTab>(move |style, drag, _, _| {
                    if from_this_row(drag).is_some() { style.bg(drop) } else { style }
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                    if let Some(moved) = from_this_row(drag) {
                        this.move_column_to(moved, id, cx);
                    }
                }));
            Self::row_control(chip)
        }

        /// No columns: what the pane is for, and a button that adds one.
        fn render_no_columns(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
            let muted = cx.theme().muted_foreground;
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(ui::DECK_EMPTY_GAP))
                .p(px(ui::DECK_EMPTY_PADDING))
                .child(
                    Icon::default()
                        .path(PaneKind::Social.icon_path())
                        .w(px(ui::DECK_EMPTY_ICON_SIZE))
                        .h(px(ui::DECK_EMPTY_ICON_SIZE))
                        .text_color(muted),
                )
                .child(
                    div()
                        .max_w(px(ui::DECK_EMPTY_MAX_WIDTH))
                        .text_sm()
                        .text_color(muted)
                        .text_center()
                        .child("Your feeds side by side, one column per site."),
                )
                .child(
                    h_flex()
                        .gap(px(ui::DECK_EMPTY_GAP / 2.))
                        .items_center()
                        .child(
                            Button::new(SharedString::from(format!("deck-first-column-{section}-{pane}")))
                                .outline()
                                .small()
                                .icon(Icon::default().path("icons/plus.svg"))
                                .label("Add Column")
                                .dropdown_menu(|menu, _, _| site_menu(menu)),
                        )
                        // One press per site, beside the menu: each site's own mark.
                        .children(social::SITES.iter().map(|site| {
                            let command = Command::AddColumn(site.id);
                            Button::new(SharedString::from(format!("deck-add-{}-{section}-{pane}", site.id)))
                                .ghost()
                                .small()
                                .icon(Icon::default().path(site.icon))
                                .tooltip(command.title(Labels::default()))
                                .on_click(move |_, window, cx| window.dispatch_action(actions::action(command), cx))
                        })),
                )
                .into_any_element()
        }

        /// Opens the More menu of a column, or closes it if it is open.
        /// `folded`: its cell is narrow, so Back, Reload and Home go in it.
        fn toggle_column_menu(&mut self, key: Key, folded: bool, window: &mut Window, cx: &mut Context<Self>) {
            let same = self.deck.menu.open.as_ref().is_some_and(|menu| menu.key == key);
            self.close_column_menu(window, cx);
            if same {
                return;
            }
            let token = self.web.layer().begin_overlay(OverlayKind::Popup, None, window, cx);
            self.deck.menu.open = Some(Menu { key, token, folded });
            cx.notify();
        }

        /// Closes the More menu, if one is open; the pages are whole again.
        pub(in super::super) fn close_column_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if let Some(menu) = self.deck.menu.open.take() {
                self.web.layer().end_overlay(menu.token, window);
                cx.notify();
            }
        }

        /// At the start of a frame: the More menu closes when what it acts
        /// on is no longer shown (another section, a closed pane or column,
        /// a column slid out of the run), so no page keeps a hole cut in it.
        pub(in super::super) fn sync_column_menu(&mut self, window: &mut Window) {
            let Some((section, pane, id)) = self.deck.menu.open.as_ref().map(|menu| menu.key) else {
                return;
            };
            let active = self.sections.active();
            let columns = self.social.items();
            let shown = active.id == section
                && active.panes.kind_of(pane) == Some(PaneKind::Social)
                && !self.closing.contains(&(section, pane))
                && self.column_deck(section, pane).run.any(|index| columns[index].id == id);
            if !shown {
                if let Some(menu) = self.deck.menu.open.take() {
                    self.web.layer().end_overlay(menu.token, window);
                }
            }
        }

        /// The More menu of a column of `pane`, under its button, if it is
        /// open: Clip Page, Move Left, Move Right, Reload and Close Column
        /// (with Back and Home too when its cell was narrow). It is drawn
        /// over the pages the way the Browser's Extract menu is: the layer
        /// cuts its shape out of them.
        fn render_column_menu(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
            let menu = self
                .deck
                .menu
                .open
                .as_ref()
                .filter(|menu| menu.key.0 == section && menu.key.1 == pane)?;
            let (key, token, folded) = (menu.key, menu.token, menu.folded);
            let id = key.2;
            let index = self.social.position(id)?;
            let count = self.social.items().len();
            let view = self.web.page(key)?.clone();
            let anchor = self.deck.menu.anchors.borrow().get(&key).copied()?;
            let (can_go_back, loading) = {
                let page = view.read(cx);
                (page.can_go_back(), page.is_loading())
            };

            let back = {
                let view = view.clone();
                self.menu_row("back", "icons/arrow-left.svg", "Back", None, can_go_back, cx, move |_, _, cx| {
                    view.update(cx, |page, cx| page.back(cx));
                })
            };
            let reload = {
                let view = view.clone();
                let (icon, label) = if loading { ("icons/x.svg", "Stop") } else { ("icons/rotate-cw.svg", "Reload") };
                self.menu_row("reload", icon, label, None, true, cx, move |_, _, cx| {
                    view.update(cx, |page, cx| {
                        if page.is_loading() {
                            page.stop(cx);
                        } else {
                            page.reload(cx);
                        }
                    });
                })
            };
            let home = {
                let view = view.clone();
                self.menu_row("home", "icons/house.svg", "Home", None, true, cx, move |_, _, cx| {
                    view.update(cx, |page, cx| page.go_home(cx));
                })
            };
            // What the header's Clip button did, for this column's page.
            let clip = {
                let view = view.clone();
                let command = Command::ClipPage;
                self.menu_row("clip", command.icon_path(), "Clip Page", Some(command), true, cx, move |_, _, cx| {
                    view.update(cx, |page, cx| page.clip(cx));
                })
            };
            let left = self.menu_row(
                "left",
                Command::MoveColumnLeft.icon_path(),
                "Move Left",
                None,
                index > 0,
                cx,
                move |this, _, cx| this.move_column(id, Move::Left, cx),
            );
            let right = self.menu_row(
                "right",
                Command::MoveColumnRight.icon_path(),
                "Move Right",
                None,
                index + 1 < count,
                cx,
                move |this, _, cx| this.move_column(id, Move::Right, cx),
            );
            let close = self.menu_row(
                "close",
                Command::CloseColumn.icon_path(),
                "Close Column",
                None,
                true,
                cx,
                move |this, _, cx| this.remove_column(id, cx),
            );
            let separator = || {
                div()
                    .h(px(ui::HAIRLINE))
                    .my(px(ui::DECK_MENU_SEPARATOR_MARGIN))
                    .bg(cx.theme().border)
                    .into_any_element()
            };
            let rows = if folded {
                vec![back, reload, home, separator(), clip, left, right, separator(), close]
            } else {
                vec![clip, left, right, reload, separator(), close]
            };

            let theme = cx.theme();
            let layer = self.web.layer().clone();
            let position = point(
                anchor.right() - px(ui::DECK_MENU_WIDTH),
                anchor.bottom() + px(ui::DECK_MENU_OFFSET),
            );
            let menu = v_flex()
                .id(SharedString::from(format!("deck-menu-{section}-{pane}")))
                .relative()
                .w(px(ui::DECK_MENU_WIDTH))
                .p(px(ui::DECK_MENU_PADDING))
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .border_1()
                .border_color(theme.border)
                .rounded(px(ui::DECK_MENU_RADIUS))
                .shadow_md()
                .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // A press on its own More button closes it there.
                    let on_button = this
                        .deck
                        .menu
                        .anchors
                        .borrow()
                        .get(&key)
                        .is_some_and(|button| button.contains(&event.position));
                    if !on_button {
                        this.close_column_menu(window, cx);
                    }
                }))
                // Where the pages are cut, measured as it is drawn.
                .child(
                    canvas(move |bounds, _, _| layer.update_overlay(token, bounds), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                )
                .children(rows);
            Some(
                deferred(anchored().position(position).snap_to_window().child(menu))
                    .with_priority(1)
                    .into_any_element(),
            )
        }

        /// A row of the More menu: an icon, a name, the key of its command
        /// if it has one. A row that cannot act now is faint and inert.
        #[allow(clippy::too_many_arguments)]
        fn menu_row(
            &self,
            slug: &str,
            icon: &'static str,
            label: &'static str,
            command: Option<Command>,
            enabled: bool,
            cx: &mut Context<Self>,
            act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
        ) -> AnyElement {
            let theme = cx.theme();
            let (muted, hover) = (theme.muted_foreground, theme.list_hover);
            // Shown as the palette and the tooltips show keys.
            let key = command
                .and_then(Command::key)
                .and_then(|key| Keystroke::parse(key).ok())
                .map(|stroke| Kbd::new(stroke).outline());
            h_flex()
                .id(SharedString::from(format!("deck-menu-{slug}")))
                .h(px(ui::DECK_MENU_ROW_HEIGHT))
                .px(px(ui::DECK_MENU_ROW_PADDING_X))
                .gap(px(ui::DECK_MENU_ROW_GAP))
                .items_center()
                .rounded(px(ui::ROW_RADIUS))
                .text_size(px(ui::TAB_TEXT_SIZE))
                .when(!enabled, |row| row.text_color(muted))
                .child(
                    Icon::default()
                        .path(icon)
                        .w(px(ui::DECK_BUTTON_ICON_SIZE))
                        .h(px(ui::DECK_BUTTON_ICON_SIZE))
                        .flex_none()
                        .text_color(muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
                .children(key)
                .when(enabled, |row| {
                    row.cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_column_menu(window, cx);
                            act(this, window, cx);
                        }))
                })
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_runs_load_per_pane_and_follow_their_panes() {
        let mut state = DeckState::new(vec![
            SavedRun {
                section: 1,
                pane: 2,
                first: 3,
            },
            SavedRun {
                section: 1,
                pane: 5,
                first: 0,
            },
            SavedRun {
                section: 4,
                pane: 2,
                first: 1,
            },
        ]);
        assert_eq!(state.first(1, 2), Some(3));
        assert_eq!(state.first(4, 2), Some(1));
        assert_eq!(state.first(1, 9), None);

        // Two panes of a section swapped places: their runs go along, and
        // another section's pane of the same id stays.
        state.swap(1, 2, 5);
        assert_eq!((state.first(1, 2), state.first(1, 5)), (Some(0), Some(3)));
        assert_eq!(state.first(4, 2), Some(1));
        // A pane without a run swapped with one that has: it takes it.
        state.swap(1, 5, 8);
        assert_eq!((state.first(1, 5), state.first(1, 8)), (None, Some(3)));

        // The column at 1 closed: runs right of it move one place left.
        state.closed(1);
        assert_eq!((state.first(1, 2), state.first(1, 8), state.first(4, 2)), (Some(0), Some(2), Some(1)));

        // Panes that are gone are dropped.
        state.retain(|key| *key != (4, 2));
        assert_eq!(state.first(4, 2), None);
        assert_eq!(state.first(1, 8), Some(2));
    }

    #[test]
    fn a_width_counts_as_changed_from_a_pixel_on() {
        let mut state = DeckState::default();
        assert!(state.set_width(1, 2, 680.));
        assert!(!state.set_width(1, 2, 680.4));
        assert!(state.set_width(1, 2, 681.5));
        assert_eq!(state.width(1, 2), Some(681.5));
        assert_eq!(state.width(1, 3), None);
    }
}
