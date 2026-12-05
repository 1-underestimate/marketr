//! The shell's side of `crate::open_where`: a click on a view's rail button
//! goes to the view where it is open, Alt+click or a right click opens the
//! menu that says where it goes, a drag from the button onto a pane shows
//! where it would land (a side, or the middle), and a tab dragged onto a
//! pane shows the same areas. The rail marks the views open in the section,
//! a section keeps to its limit of panes, and a Browser pane's strip counts
//! its pages near the cap.
//!
//! The rules are pure (`crate::open_where`, `panes::sides`); this file reads
//! the shell's state, applies what they decide and draws it.

use gpui_kit::component::{
    ActiveTheme as _, h_flex,
    menu::{PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::*;

use super::Shell;
use super::overlays;
use super::tiles::{DraggedTab, TabPreview};
use crate::open_where::{self, Act, Area, Click, Found, Placement, Recent, Why};
use crate::panes::{PaneKind, Side};
use crate::ui;

/// What the cursor carries while a view button of the rail is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DraggedView {
    pub(super) kind: PaneKind,
}

/// What a drag over a pane carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carried {
    /// A view from the rail.
    View(PaneKind),
    /// A pane, by its tab.
    Tab { section: u32, pane: u32 },
}

/// The pane a drag is over now, where on it, and what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hover {
    section: u32,
    pane: u32,
    area: Area,
    carried: Carried,
}

/// The rail's menu while it is open, where it opened.
struct RailMenu {
    menu: Entity<PopupMenu>,
    position: Point<Pixels>,
    _dismissed: Subscription,
}

/// What the shell keeps for this: when each pane was used, the limit of
/// panes per section (saved), the drag in progress and the rail's menu.
pub(super) struct OpenWhere {
    recent: Recent,
    /// Most panes a section holds before a new view is refused; saved.
    pub(super) limit: usize,
    hover: Option<Hover>,
    menu: Option<RailMenu>,
    /// Cuts the page of the pane under a drag where its drop area is, so
    /// the area shows over the page (a page is drawn over the app).
    #[cfg(windows)]
    hole: Option<web_pane::OverlayToken>,
}

impl OpenWhere {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            recent: Recent::default(),
            limit: open_where::clamp_limit(limit),
            hover: None,
            menu: None,
            #[cfg(windows)]
            hole: None,
        }
    }
}

impl Shell {
    /// Once per frame: notes the pane that has the focus (to go to the one
    /// used most lately), and drops a drag's drop area once the drag is
    /// over (dropped elsewhere or let go outside every pane).
    pub(super) fn sync_open_where(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let focused = (active.id, active.panes.focused());
        if self.open_where.recent.note(focused) {
            // Only on a change of focus: forget the panes that are gone.
            let live = &self.known_panes;
            self.open_where.recent.retain(|pane| live.contains(pane));
        }
        if self.open_where.hover.is_some() && !cx.has_active_drag() {
            self.end_hover(window);
        }
    }

    /// A plain click on a view's rail button, its Ctrl+number key or the
    /// palette's Open command: goes to the view where it is open; opens
    /// one only when none is (`open_where::on_click`).
    pub(super) fn go_to_view(&mut self, kind: PaneKind, cx: &mut Context<Self>) {
        match open_where::on_click(&self.sections, kind, &self.open_where.recent, &self.closing) {
            Click::Stay => {}
            Click::Focus(pane) => self.focus_here(pane, cx),
            Click::Switch { index, pane } => self.switch_to_pane(kind, index, pane, cx),
            Click::Fill(pane) => {
                let section = self.sections.active().id;
                self.show_in(section, pane, kind, cx);
            }
            Click::Open => {
                self.open_view(kind, cx);
            }
        }
    }

    /// The menu's Go to Open One: the view where it is open, never a new
    /// one, nor the empty tab filled.
    fn go_to_open(&mut self, kind: PaneKind, cx: &mut Context<Self>) {
        match open_where::find_open(&self.sections, kind, &self.open_where.recent, &self.closing) {
            Found::Here(pane) => self.focus_here(pane, cx),
            Found::There { index, pane } => self.switch_to_pane(kind, index, pane, cx),
            Found::Focused(_) | Found::Nowhere => {}
        }
    }

    fn focus_here(&mut self, pane: u32, cx: &mut Context<Self>) {
        if self.sections.active_mut().panes.focus(pane) {
            cx.notify();
        }
    }

    /// Shows the section at `index` with `pane` focused, and says where it
    /// went.
    fn switch_to_pane(&mut self, kind: PaneKind, index: usize, pane: u32, cx: &mut Context<Self>) {
        self.switch_section(index, cx);
        let section = self.sections.active_mut();
        section.panes.focus(pane);
        let sentence = open_where::elsewhere_sentence(kind.title(), &section.name);
        self.show_status(sentence, cx);
        cx.notify();
    }

    /// Opens `kind` in the active section in a pane of its own (the empty
    /// tab, else a split), and returns that pane. One of a kind the
    /// section has is focused instead; past the limit, or with no room to
    /// split, nothing changes and the status bar says why. Never in place
    /// of another view.
    pub(super) fn open_view(&mut self, kind: PaneKind, cx: &mut Context<Self>) -> Option<u32> {
        if let Some(pane) = self.single_here(kind) {
            self.focus_here(pane, cx);
            return Some(pane);
        }
        let space = self.space(self.sections.active_index(), cx);
        let limit = self.open_where.limit;
        match self.sections.active_mut().panes.open_new(kind, &space, limit) {
            Ok(pane) => {
                cx.notify();
                Some(pane)
            }
            Err(blocked) => {
                self.refuse(Why::from(blocked), kind, cx);
                None
            }
        }
    }

    /// The pane of the active section that shows `kind`, when it is one of
    /// a kind (the one used most lately, should an old layout hold two).
    fn single_here(&self, kind: PaneKind) -> Option<u32> {
        if !open_where::is_single(kind) {
            return None;
        }
        match open_where::find_open(&self.sections, kind, &self.open_where.recent, &self.closing) {
            Found::Focused(pane) | Found::Here(pane) => Some(pane),
            Found::There { .. } | Found::Nowhere => None,
        }
    }

    /// Goes to `kind`'s pane when it is one of a kind and the active
    /// section has it, saying so: the empty tab's chooser does not make a
    /// second one. True when it went.
    pub(super) fn go_to_single_here(&mut self, kind: PaneKind, cx: &mut Context<Self>) -> bool {
        let Some(pane) = self.single_here(kind) else {
            return false;
        };
        self.focus_here(pane, cx);
        self.show_status(Why::OnePerSection.sentence(kind.title()), cx);
        true
    }

    /// Whether a pane of `kind` dropped on the section `target` would be a
    /// second one of a kind there; if so, says so and it is refused.
    pub(super) fn refuse_second_single(&mut self, kind: PaneKind, target: u32, cx: &mut Context<Self>) -> bool {
        if !open_where::is_single(kind) {
            return false;
        }
        let Some(index) = self.sections.index_of(target) else {
            return false;
        };
        let section = &self.sections.items()[index];
        let tree = &section.panes;
        if !tree.leaf_ids().into_iter().any(|pane| tree.kind_of(pane) == Some(kind)) {
            return false;
        }
        let sentence = open_where::open_in_sentence(kind.title(), &section.name);
        self.log_info(&sentence, cx);
        self.show_status(sentence, cx);
        true
    }

    /// The rail's menu and the palette's Open ... Here, to the Right, Below
    /// and in New Tab, around the focused pane of the active section.
    pub(super) fn place_view(&mut self, kind: PaneKind, placement: Placement, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        let section = self.sections.active();
        let line = open_where::menu_line(&section.panes, kind, placement, &space, self.open_where.limit);
        let id = section.id;
        match line {
            Ok(act) => self.act(id, kind, act, window, cx),
            Err(why) => self.refuse(why, kind, cx),
        }
    }

    /// Does what `open_where` decided for `kind` in the active section `section`.
    fn act(&mut self, section: u32, kind: PaneKind, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        if self.sections.active().id != section {
            return;
        }
        let space = self.space(self.sections.active_index(), cx);
        let limit = self.open_where.limit;
        let result = match act {
            Act::Swap(carried, target) => {
                let Some(shown) = self.sections.active().panes.kind_of(carried) else {
                    return;
                };
                // As a tab dropped on a pane: what each pane keeps goes with it.
                self.drop_on_pane(&DraggedTab::pane(section, carried, shown), section, target, cx);
                Ok(())
            }
            Act::Replace(pane) => {
                self.replace_asking(section, pane, kind, window, cx);
                Ok(())
            }
            Act::Insert(target, side) => {
                let panes = &mut self.sections.active_mut().panes;
                panes.insert_beside(target, side, kind, &space, limit).map(|_| ())
            }
            Act::Move(pane, target, side) => {
                let moved = self.sections.active_mut().panes.move_beside(pane, target, side, &space);
                if moved.is_ok() {
                    // Each pane glides from where it was to its new place.
                    self.begin_rearrange(cx);
                }
                moved
            }
            Act::Open => self.sections.active_mut().panes.open_new(kind, &space, limit).map(|_| ()),
        };
        match result {
            Ok(()) => cx.notify(),
            Err(blocked) => self.refuse(Why::from(blocked), kind, cx),
        }
    }

    /// Shows `kind` in `pane` in place of its view. A Browser pane's pages
    /// would close: asked first.
    fn replace_asking(&mut self, section: u32, pane: u32, kind: PaneKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old) = self.sections.active().panes.kind_of(pane) else {
            return;
        };
        let pages = match old {
            PaneKind::Browser => self.browser_tabs(section, pane, cx).map_or(0, |tabs| tabs.len()),
            _ => 0,
        };
        if pages == 0 {
            self.replace_now(section, pane, old, kind, cx);
            return;
        }
        let (title, line) = open_where::replace_question(old.title(), kind.title(), pages);
        let shell = cx.weak_entity();
        overlays::confirm(
            title,
            line,
            "Replace",
            move |_, cx| {
                let _ = shell.update(cx, |shell, cx| shell.replace_now(section, pane, old, kind, cx));
            },
            window,
            cx,
        );
    }

    /// Replaces the view, if the pane still shows `old` in the active
    /// section (the answer may come after it changed).
    fn replace_now(&mut self, section: u32, pane: u32, old: PaneKind, kind: PaneKind, cx: &mut Context<Self>) {
        let active = self.sections.active_mut();
        if active.id != section || active.panes.kind_of(pane) != Some(old) || self.closing.contains(&(section, pane)) {
            return;
        }
        if active.panes.replace_view(pane, kind) {
            cx.notify();
        }
    }

    /// Says in the status bar and the log why `kind` did not go where it
    /// was asked to. Nothing changed, so no notification covers the pages.
    fn refuse(&mut self, why: Why, kind: PaneKind, cx: &mut Context<Self>) {
        let sentence = why.sentence(kind.title());
        self.log_info(&sentence, cx);
        self.show_status(sentence, cx);
    }

    /// New Tab at the section's limit: said in the status bar.
    pub(super) fn refuse_new_tab(&mut self, limit: usize, cx: &mut Context<Self>) {
        let sentence = open_where::new_tab_full_sentence(limit);
        self.log_info(&sentence, cx);
        self.show_status(sentence, cx);
    }

    /// Settings: most panes a section holds.
    pub(super) fn set_pane_limit(&mut self, limit: usize, cx: &mut Context<Self>) {
        let limit = open_where::clamp_limit(limit);
        if self.open_where.limit != limit {
            self.open_where.limit = limit;
            cx.notify();
        }
    }

    // ---------------------------------------------------------------- rail

    /// A click on a view's rail button: with Alt held, the menu of where
    /// it goes; else to the view where it is open.
    pub(super) fn rail_click(&mut self, kind: PaneKind, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.modifiers().alt {
            self.open_rail_menu(kind, event.position(), window, cx);
        } else {
            self.go_to_view(kind, cx);
        }
    }

    /// The kinds the active section shows, for the rail's dots.
    pub(super) fn kinds_open_here(&self) -> Vec<PaneKind> {
        let active = self.sections.active();
        let tree = &active.panes;
        tree.leaf_ids()
            .into_iter()
            .filter(|pane| !self.closing.contains(&(active.id, *pane)))
            .filter_map(|pane| tree.kind_of(pane))
            .collect()
    }

    /// The dot under a rail button's icon while its view is open in the
    /// section: quiet, or orange on the button of the focused one.
    pub(super) fn rail_dot(&self, here_now: bool, cx: &App) -> Div {
        let theme = cx.theme();
        let colour = if here_now { theme.primary } else { theme.muted_foreground };
        div()
            .absolute()
            .left(ui::rail_open_dot_left())
            .bottom(px(ui::RAIL_OPEN_DOT_BOTTOM))
            .w(px(ui::RAIL_OPEN_DOT))
            .h(px(ui::RAIL_OPEN_DOT))
            .rounded_full()
            .bg(colour)
    }

    /// A view button's drag: carries the view, under the same chip a
    /// dragged tab shows.
    pub(super) fn rail_drag(button: &mut impl InteractiveElement, kind: PaneKind) {
        button
            .interactivity()
            .on_drag(DraggedView { kind }, |drag, _, _, cx| cx.new(|_| TabPreview { kind: drag.kind }));
    }

    /// Opens the rail's menu for `kind` at `position`: Go to Open One when
    /// it is open, then Open (or Move) Here, to the Right, Below, and Open
    /// in New Tab. A line that cannot be done now is grey, with the reason
    /// under it.
    pub(super) fn open_rail_menu(&mut self, kind: PaneKind, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        let limit = self.open_where.limit;
        let tree = &self.sections.active().panes;
        let lines = Placement::ALL.map(|placement| (placement, open_where::menu_line(tree, kind, placement, &space, limit)));
        let found = open_where::find_open(&self.sections, kind, &self.open_where.recent, &self.closing);
        let shell = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let mut menu = menu.min_w(px(ui::RAIL_MENU_MIN_WIDTH)).label(kind.title());
            if found != Found::Nowhere {
                let shell = shell.clone();
                menu = menu
                    .item(
                        PopupMenuItem::new("Go to Open One")
                            .disabled(matches!(found, Found::Focused(_)))
                            .on_click(move |_, _, cx| {
                                let _ = shell.update(cx, |shell, cx| shell.go_to_open(kind, cx));
                            }),
                    )
                    .separator();
            }
            for (placement, line) in lines {
                let label = placement.label(line.is_ok_and(Act::moves));
                let item = match line {
                    Ok(_) => {
                        let shell = shell.clone();
                        PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            let _ = shell.update(cx, |shell, cx| shell.place_view(kind, placement, window, cx));
                        })
                    }
                    Err(why) => {
                        let reason = SharedString::from(why.reason());
                        PopupMenuItem::element(move |_, cx| {
                            v_flex()
                                .child(label)
                                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(reason.clone()))
                        })
                        .disabled(true)
                    }
                };
                menu = menu.item(item);
            }
            menu
        });
        menu.focus_handle(cx).focus(window, cx);
        let dismissed = cx.subscribe_in(&menu, window, |shell, _, _: &DismissEvent, _, cx| {
            shell.open_where.menu = None;
            cx.notify();
        });
        self.open_where.menu = Some(RailMenu {
            menu,
            position,
            _dismissed: dismissed,
        });
        cx.notify();
    }

    /// The rail's menu where it was opened, over everything.
    pub(super) fn render_rail_menu(&self) -> Option<AnyElement> {
        let open = self.open_where.menu.as_ref()?;
        Some(
            deferred(
                anchored()
                    .position(open.position)
                    .snap_to_window_with_margin(px(ui::RAIL_MENU_MARGIN))
                    .child(open.menu.clone()),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    // ---------------------------------------------------------- drop areas

    /// A tab dragged over a pane (`tiles`): which area it is over. Not on
    /// its own pane, and from another section only the middle (the pane
    /// moves to this section, as before).
    pub(super) fn hover_tab(&mut self, event: &DragMoveEvent<DraggedTab>, section: u32, pane: u32, window: &mut Window, cx: &mut Context<Self>) {
        let drag = *event.drag(cx);
        let own = drag.section == section && drag.pane == pane;
        let carried = Carried::Tab {
            section: drag.section,
            pane: drag.pane,
        };
        let inside = !own && event.bounds.contains(&event.event.position);
        self.hover_at(section, pane, inside.then_some((event.bounds, event.event.position)), carried, window, cx);
    }

    /// A view dragged from the rail over a pane (`tiles`).
    pub(super) fn hover_view(&mut self, event: &DragMoveEvent<DraggedView>, section: u32, pane: u32, window: &mut Window, cx: &mut Context<Self>) {
        let carried = Carried::View(event.drag(cx).kind);
        let inside = event.bounds.contains(&event.event.position);
        self.hover_at(section, pane, inside.then_some((event.bounds, event.event.position)), carried, window, cx);
    }

    /// Notes where over pane `pane` a drag is (`at`: the card's bounds and
    /// the pointer), or that it left the pane (`None`).
    fn hover_at(
        &mut self,
        section: u32,
        pane: u32,
        at: Option<(Bounds<Pixels>, Point<Pixels>)>,
        carried: Carried,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.sections.active().id == section && !self.closing.contains(&(section, pane));
        let Some((bounds, pointer)) = at.filter(|_| open) else {
            if self.open_where.hover.is_some_and(|hover| hover.section == section && hover.pane == pane) {
                self.end_hover(window);
                cx.notify();
            }
            return;
        };
        let point = (f32::from(pointer.x - bounds.origin.x), f32::from(pointer.y - bounds.origin.y));
        let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let area = match carried {
            Carried::Tab { section: from, .. } if from != section => Area::Middle,
            _ => open_where::area_at(point, size, ui::TAB_STRIP_HEIGHT, ui::DROP_EDGE_SHARE),
        };
        let hover = Hover {
            section,
            pane,
            area,
            carried,
        };
        if self.open_where.hover == Some(hover) {
            return;
        }
        self.open_where.hover = Some(hover);
        self.begin_hole(window, cx);
        cx.notify();
    }

    /// The drag left the panes or ended: no area shows, and no page stays cut.
    fn end_hover(&mut self, window: &mut Window) {
        self.open_where.hover = None;
        self.end_hole(window);
    }

    /// From now until the drag is over, the page under the drop area is cut
    /// where the area is (`render_drop_area` measures it).
    #[cfg(windows)]
    fn begin_hole(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_where.hole.is_none() {
            let token = self.web.layer().begin_overlay(web_pane::OverlayKind::Popup, None, window, cx);
            self.open_where.hole = Some(token);
        }
    }

    #[cfg(windows)]
    fn end_hole(&mut self, window: &mut Window) {
        if let Some(token) = self.open_where.hole.take() {
            self.web.layer().end_overlay(token, window);
        }
    }

    #[cfg(not(windows))]
    fn begin_hole(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    #[cfg(not(windows))]
    fn end_hole(&mut self, _window: &mut Window) {}

    /// The area of `pane` the drag ended on, if it was over that pane; the
    /// drag is over.
    fn take_hover(&mut self, section: u32, pane: u32, window: &mut Window) -> Option<Area> {
        let hover = self.open_where.hover.filter(|hover| hover.section == section && hover.pane == pane);
        self.end_hover(window);
        hover.map(|hover| hover.area)
    }

    /// A view from the rail dropped on a pane: put on the area it was over.
    pub(super) fn drop_view(&mut self, drag: &DraggedView, section: u32, pane: u32, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.take_hover(section, pane, window).unwrap_or(Area::Middle);
        let active = self.sections.active();
        if active.id != section || self.closing.contains(&(section, pane)) {
            return;
        }
        let space = self.space(self.sections.active_index(), cx);
        let plan = open_where::plan_view(&self.sections.active().panes, drag.kind, pane, area, &space, self.open_where.limit);
        match plan {
            Ok(act) => self.act(section, drag.kind, act, window, cx),
            Err(why) => self.refuse(why, drag.kind, cx),
        }
        cx.notify();
    }

    /// A tab dropped on a pane: on a side, its pane moves there; in the
    /// middle (or from another section), as before (`drop_on_pane`).
    pub(super) fn drop_tab(&mut self, drag: &DraggedTab, section: u32, pane: u32, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.take_hover(section, pane, window).unwrap_or(Area::Middle);
        let moving = matches!(area, Area::Side(_))
            && drag.section == section
            && self.sections.active().id == section
            && !self.closing.contains(&(section, pane))
            && !self.closing.contains(&(section, drag.pane));
        if !moving {
            self.drop_on_pane(drag, section, pane, cx);
            cx.notify();
            return;
        }
        let space = self.space(self.sections.active_index(), cx);
        match open_where::plan_tab(&self.sections.active().panes, drag.pane, pane, area, &space) {
            Ok(act) => self.act(section, drag.kind, act, window, cx),
            Err(why) => self.refuse(why, drag.kind, cx),
        }
        cx.notify();
    }

    /// What dropping there now would do, or why it would not.
    fn verdict(&self, hover: Hover, cx: &App) -> Result<Act, Why> {
        let index = self.sections.index_of(hover.section).ok_or(Why::Itself)?;
        let space = self.space(index, cx);
        let tree = &self.sections.items()[index].panes;
        match hover.carried {
            Carried::View(kind) => {
                open_where::plan_view(tree, kind, hover.pane, hover.area, &space, self.open_where.limit)
            }
            Carried::Tab { section, pane } if section == hover.section => {
                open_where::plan_tab(tree, pane, hover.pane, hover.area, &space)
            }
            // From another section: the pane moves here, as before.
            Carried::Tab { .. } => Ok(Act::Open),
        }
    }

    /// Over the card of the pane a drag is over: where it would land, lit
    /// as a drop target (the half on a side, the whole body in the middle),
    /// or grey with the reason when it cannot land there.
    pub(super) fn render_drop_area(&self, section: u32, pane: u32, cx: &App) -> Option<AnyElement> {
        let hover = self
            .open_where
            .hover
            .filter(|hover| hover.section == section && hover.pane == pane && cx.has_active_drag())?;
        let verdict = self.verdict(hover, cx);
        let theme = cx.theme();
        // The middle lights from the top, as a pane under a tab always did.
        let (fill, border): (Background, Hsla) = match (verdict, hover.area) {
            (Ok(_), Area::Middle) => (ui::pane_drop_glow(cx), theme.drag_border),
            (Ok(_), Area::Side(_)) => (theme.drop_target.into(), theme.drag_border),
            (Err(_), _) => (theme.secondary.into(), theme.border),
        };
        let reason = verdict.err().map(|why| {
            div()
                .px(px(ui::DROP_AREA_NOTE_PADDING_X))
                .py(px(ui::DROP_AREA_NOTE_PADDING_Y))
                .rounded(px(ui::ROW_RADIUS))
                .bg(ui::card(cx))
                .border(px(ui::HAIRLINE))
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(why.reason())
        });
        let mark = div()
            .rounded(px(ui::DROP_AREA_RADIUS))
            .border(px(ui::DROP_AREA_BORDER))
            .border_color(border)
            .bg(fill)
            .flex()
            .items_center()
            .justify_center()
            .children(reason);
        #[cfg(windows)]
        let mark = match self.open_where.hole {
            // The page under it is cut where it is, so it shows.
            Some(token) => {
                let layer = self.web.layer().clone();
                mark.relative().child(
                    canvas(move |bounds, _, _| layer.update_overlay(token, bounds), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                )
            }
            None => mark,
        };
        let half = relative(0.5);
        let (layer, mark) = match hover.area {
            Area::Middle => (div().flex(), mark.size_full()),
            Area::Side(Side::Left) => (div().flex().flex_row(), mark.w(half).h_full()),
            Area::Side(Side::Right) => (div().flex().flex_row().justify_end(), mark.w(half).h_full()),
            Area::Side(Side::Top) => (div().flex().flex_col(), mark.h(half).w_full()),
            Area::Side(Side::Bottom) => (div().flex().flex_col().justify_end(), mark.h(half).w_full()),
        };
        Some(
            layer
                .absolute()
                .top(px(ui::TAB_STRIP_HEIGHT))
                .left_0()
                .right_0()
                .bottom_0()
                .p(px(ui::DROP_AREA_INSET))
                .child(mark)
                .into_any_element(),
        )
    }

    // ---------------------------------------------------------- tab count

    /// How many pages a Browser pane holds, beside its tabs, once it is
    /// near the cap; quiet, in the muted text colour.
    pub(super) fn render_tab_count(&self, section: u32, pane: u32, cx: &App) -> Option<AnyElement> {
        let count = open_where::tab_count(self.page_count(section, pane))?;
        Some(
            h_flex()
                .flex_none()
                .h_full()
                .items_center()
                .pl(px(ui::TAB_COUNT_GAP))
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(count)
                .into_any_element(),
        )
    }
}
