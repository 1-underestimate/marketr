//! The window's parts gliding, drawn with the numbers of `crate::motion`:
//! the file tree comes in from the left edge and the docks from theirs and
//! go back out the way they came, the rail's names are uncovered by its
//! widening edge, and the panes beside them give or take the room in the
//! same frames; after Columns, Rows, Grid, Turn Split or Even Out, each
//! pane glides from where it was to its new place.
//!
//! Nothing here is told when the tree, a dock or the rail changes: each
//! frame compares what should show with where each part is heading, so the
//! button, the key, the palette, a panel opened from a menu and a file
//! command that needs the tree all glide alike. The first frame only takes
//! what it finds, so nothing glides in at launch, and a saved layout is
//! shown as it was saved.
//!
//! Pages: a Browser pane, an SNS Columns pane or a Preview pane holds a
//! native window of the system's WebView over the app's drawing. Laid out
//! again every frame, a page trails its place by a frame or two and shows
//! a strip of bare card at the moving edge (measured: up to 30 px), and the
//! site does the work of a layout every frame. So while the tree or a dock
//! moves, such a pane's content keeps one size, the bigger of its size now
//! and the size it ends at (`motion::hold_size`), clipped to its place: the
//! page moves and is uncovered or covered, never shown with a gap beside
//! it, and is laid out once (at the start when it grows, at the end when it
//! shrinks). Panes do not glide after an arrangement in a section that
//! shows a page (`begin_rearrange` says why).

use std::collections::HashMap;
use std::time::Instant;

use gpui_kit::base::ElementExt as _;
use gpui_kit::*;

use super::Shell;
use crate::docks::DockSide;
use crate::motion::{self, Animations, Glide, Rearrange, Rect};
use crate::panes::{Node, PaneKind};
use crate::ui;

/// What moves in the window, and what the last frame drew.
pub(super) struct Motion {
    /// The Animations setting; saved.
    pub(super) setting: Animations,
    /// Windows' "Animation effects" switch, as it was at start-up.
    system: bool,
    /// The moment this frame is drawn for, so every part of one frame
    /// agrees on where things are.
    now: Instant,
    /// Where the file tree and the docks are heading; `None` until the
    /// first frame.
    edges: Option<Edges>,
    /// Panes gliding to the places an arrangement gave them, by section.
    rearrange: Option<(u32, Rearrange)>,
    /// Where the active section's panes were last drawn, by section.
    drawn: Option<(u32, Vec<(u32, Rect)>)>,
    /// The size of the place of each pane that holds a page, as last drawn,
    /// by (section, pane).
    pages: HashMap<(u32, u32), (f32, f32)>,
    /// The size such a pane's content is held at while something moves.
    holds: HashMap<(u32, u32), (f32, f32)>,
}

/// Where the file tree, the two docks and the rail's names are heading.
struct Edges {
    tree: Glide,
    right: Glide,
    bottom: Glide,
    /// The navigation rail widening to show its names (in) or narrowing
    /// to its icons (out).
    rail: Glide,
}

impl Edges {
    fn dock(&self, side: DockSide) -> &Glide {
        match side {
            DockSide::Right => &self.right,
            DockSide::Bottom => &self.bottom,
        }
    }
}

impl Motion {
    pub(super) fn new(setting: Animations) -> Self {
        Self {
            setting,
            system: system_animations(),
            now: Instant::now(),
            edges: None,
            rearrange: None,
            drawn: None,
            pages: HashMap::new(),
            holds: HashMap::new(),
        }
    }

    /// Whether things move: the setting, and the system's switch when the
    /// setting follows it.
    pub(super) fn enabled(&self) -> bool {
        self.setting.enabled(self.system)
    }

    fn is_moving(&self) -> bool {
        let now = self.now;
        let edges = self.edges.as_ref().is_some_and(|edges| {
            [&edges.tree, &edges.right, &edges.bottom, &edges.rail]
                .into_iter()
                .any(|glide| glide.is_moving(now))
        });
        edges || self.rearrange.as_ref().is_some_and(|(_, glide)| glide.is_moving(now))
    }

    /// Holds the pages of `section` at the size their place has now plus
    /// `growth(pane)`, the most it can still grow; a hold already set only
    /// grows.
    fn hold_pages(&mut self, section: u32, growth: impl Fn(u32) -> (f32, f32)) {
        let Motion { pages, holds, .. } = self;
        for (&(of, pane), &size) in pages.iter() {
            if of != section {
                continue;
            }
            let held = holds.get(&(of, pane)).copied();
            holds.insert((of, pane), motion::hold_size(held, size, growth(pane)));
        }
    }
}

/// Whether a view holds a page (a native window over the app's drawing).
fn holds_page(kind: PaneKind) -> bool {
    matches!(kind, PaneKind::Browser | PaneKind::Social | PaneKind::Preview)
}

/// Every pane of a tree with its view, in reading order.
fn leaves(node: &Node, out: &mut Vec<(u32, PaneKind)>) {
    match node {
        Node::Leaf { id, kind } => out.push((*id, *kind)),
        Node::Split { first, second, .. } => {
            leaves(first, out);
            leaves(second, out);
        }
    }
}

/// Whether Windows' "Animation effects" switch (Settings, Accessibility,
/// Visual effects) is on. Read once, at start-up; when it cannot be read,
/// things move.
#[cfg(windows)]
fn system_animations() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: windows_sys::core::BOOL = 1;
    // SAFETY: the call writes one BOOL into `on`, which outlives it.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    read == 0 || on != 0
}

#[cfg(not(windows))]
fn system_animations() -> bool {
    true
}

impl Shell {
    /// Shows `setting` from now on; it is saved with the layout.
    pub(super) fn set_animations(&mut self, setting: Animations, cx: &mut Context<Self>) {
        if self.motion.setting != setting {
            self.motion.setting = setting;
            cx.notify();
        }
    }

    /// Whether things move now (the pane and tab motion too).
    pub(super) fn animations_on(&self) -> bool {
        self.motion.enabled()
    }

    /// Once per frame, before anything is drawn: starts the glides that the
    /// last changes call for (from where each part is, so a second press
    /// turns it around), ends the ones that are over, and asks for the next
    /// frame while anything moves.
    pub(super) fn sync_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.motion.now = now;
        let animate = self.motion.enabled();
        let shown = [
            self.file_tree_visible,
            self.docks.dock(DockSide::Right).is_visible(),
            self.docks.dock(DockSide::Bottom).is_visible(),
            self.nav.is_expanded(),
        ];
        let mut started = false;
        if let Some(edges) = &mut self.motion.edges {
            for (glide, open) in [&mut edges.tree, &mut edges.right, &mut edges.bottom, &mut edges.rail]
                .into_iter()
                .zip(shown)
            {
                if glide.heads_in() != open {
                    glide.head(open, now, animate);
                    started |= glide.is_moving(now);
                }
            }
        } else {
            // The first frame: everything rests where it is.
            self.motion.edges = Some(Edges {
                tree: Glide::resting(shown[0], now),
                right: Glide::resting(shown[1], now),
                bottom: Glide::resting(shown[2], now),
                rail: Glide::resting(shown[3], now),
            });
        }
        if started {
            self.hold_pages_for_edges(window, cx);
        }

        // The panes stop gliding when they arrive, when their section is no
        // longer the one shown, or when a pane comes or goes.
        let active = self.sections.active();
        let section = active.id;
        let stale = self.motion.rearrange.as_ref().is_some_and(|(of, glide)| {
            *of != section
                || !glide.is_moving(now)
                || !glide.holds(&active.panes.leaf_ids())
                || !self.closing.is_empty()
                || !self.entering.is_empty()
        });
        if stale {
            self.motion.rearrange = None;
        }
        if self.motion.rearrange.is_none() {
            // Where the panes are drawn now, for the next arrangement.
            let rects = self.slot_rects_now(cx);
            self.motion.drawn = Some((section, rects));
        }
        let known = &self.known_panes;
        self.motion.pages.retain(|key, _| known.contains(key));

        if self.motion.is_moving() {
            window.request_animation_frame();
        } else {
            self.motion.holds.clear();
        }
    }

    /// Where each pane of the active section lies by its splits' shares now.
    fn slot_rects_now(&self, cx: &App) -> Vec<(u32, Rect)> {
        self.slot_rects_in(self.pane_area, cx)
    }

    /// Where each pane of the active section lies in a pane area of `area`,
    /// by its splits' shares now.
    fn slot_rects_in(&self, area: (f32, f32), cx: &App) -> Vec<(u32, Rect)> {
        let active = self.sections.active();
        let section = active.id;
        motion::slot_rects(active.panes.root(), area, &|split| self.split_ratio(section, split, cx))
    }

    /// The tree or a dock just set off: the pages beside them keep one size
    /// until everything rests, the bigger of their size now and the size
    /// they will end at. That end is worked out from the pane area the parts
    /// leave when they arrive, split by the same shares, so a page that
    /// grows is laid out once, at the start, at the size it keeps.
    fn hold_pages_for_edges(&mut self, window: &Window, cx: &App) {
        let now = self.motion.now;
        let Some(edges) = &self.motion.edges else {
            return;
        };
        // The room each part gives back (or takes) on its way.
        let freed = |glide: &Glide, full: f32| (glide.value(now) - glide.target()) * full;
        let width = freed(&edges.tree, self.file_tree_width(cx))
            + freed(&edges.right, self.dock_extent(DockSide::Right, window, cx))
            + freed(&edges.rail, ui::nav_width(true) - ui::nav_width(false));
        let height = freed(&edges.bottom, self.dock_extent(DockSide::Bottom, window, cx));
        let area = self.pane_area;
        let end = ((area.0 + width).max(0.), (area.1 + height).max(0.));
        let growth: HashMap<u32, (f32, f32)> = self
            .slot_rects_in(area, cx)
            .into_iter()
            .zip(self.slot_rects_in(end, cx))
            .map(|((pane, now), (_, end))| (pane, (end.w - now.w, end.h - now.h)))
            .collect();
        let section = self.sections.active().id;
        self.motion
            .hold_pages(section, |pane| growth.get(&pane).copied().unwrap_or_default());
    }

    /// The panes of the active section glide from where they were drawn to
    /// the places its splits give them now. Called right after an
    /// arrangement changed the tree and its shares; a second one while they
    /// glide sets off from where they are.
    ///
    /// Not while the section shows a page: panes that cross each other
    /// would pass under the page (it is drawn over everything the app
    /// draws), and a page that changes size this much goes blank while the
    /// site lays it out again (measured: 150 ms and more on a Wikipedia
    /// article, with or without motion), which a glide would carry across
    /// the window. Those sections change in one frame, as before.
    pub(super) fn begin_rearrange(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let active = self.sections.active();
        let section = active.id;
        let mut panes = Vec::new();
        leaves(active.panes.root(), &mut panes);
        let shows_page = panes.iter().any(|(_, kind)| holds_page(*kind));
        let area = self.pane_area;
        let from = match (&self.motion.rearrange, &self.motion.drawn) {
            (Some((of, glide)), _) if *of == section && glide.is_moving(now) => glide.rects(now, area),
            (_, Some((of, rects))) if *of == section => rects.clone(),
            _ => return,
        };
        let to = self.slot_rects_now(cx);
        let animate = self.motion.enabled() && !shows_page && self.closing.is_empty() && self.entering.is_empty();
        self.motion.rearrange = Rearrange::new(&from, &to, area, now, animate).map(|glide| (section, glide));
    }

    /// The panes of the active section: as their splits lay them out, or,
    /// while they glide after an arrangement, each at its place on the way.
    pub(super) fn render_panes(&self, section: u32, root: &Node, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        let now = self.motion.now;
        let Some((_, glide)) = self
            .motion
            .rearrange
            .as_ref()
            .filter(|(of, glide)| *of == section && glide.is_moving(now))
        else {
            return self.render_node(section, root, scale, cx);
        };
        let mut panes = Vec::new();
        leaves(root, &mut panes);
        // The focused pane is drawn last, over any it passes, so its mark
        // stays in sight.
        let focused = self.sections.active().panes.focused();
        panes.sort_by_key(|(pane, _)| *pane == focused);
        let mut layer = div().relative().size_full();
        for (pane, kind) in panes {
            let Some(rect) = glide.rect(pane, now, self.pane_area) else {
                continue;
            };
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(rect.x))
                    .top(px(rect.y))
                    .w(px(rect.w))
                    .h(px(rect.h))
                    .child(self.render_pane(section, pane, kind, scale, cx)),
            );
        }
        layer.into_any_element()
    }

    /// How far the rail has widened while it glides; `None` at rest.
    pub(super) fn rail_gliding(&self) -> Option<f32> {
        let now = self.motion.now;
        let glide = &self.motion.edges.as_ref()?.rail;
        glide.is_moving(now).then(|| glide.value(now))
    }

    /// Whether the rail draws its names: when it shows them, and while it
    /// glides either way (its edge uncovers or covers them).
    pub(super) fn rail_names(&self) -> bool {
        self.nav.is_expanded() || self.rail_gliding().is_some()
    }

    /// How far in the file tree is while it glides; `None` at rest.
    pub(super) fn tree_gliding(&self) -> Option<f32> {
        let now = self.motion.now;
        let glide = &self.motion.edges.as_ref()?.tree;
        glide.is_moving(now).then(|| glide.value(now))
    }

    /// The file tree and the panes beside it while the tree glides: its slot
    /// as wide as it is in, the card at its full width sliding in from the
    /// left behind the slot's edge, and the panes taking the rest in the
    /// same frame.
    pub(super) fn render_tree_gliding(&self, open: f32, center: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let width = self.file_tree_width(cx);
        let slot = div()
            .relative()
            .flex_none()
            .h_full()
            .w(px(width * open))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(px(width))
                    .child(self.render_sidebar(cx)),
            );
        div()
            .flex()
            .flex_row()
            .size_full()
            .child(slot)
            .child(div().flex_1().min_w_0().h_full().child(center))
            .into_any_element()
    }

    /// A dock as it is drawn now: nothing while it is out of sight; while it
    /// glides, its slot as long as it is in, with the dock at its full size
    /// sliding in from its edge.
    pub(super) fn dock_in_place(&self, side: DockSide, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = self.motion.now;
        let open = self
            .motion
            .edges
            .as_ref()
            .map(|edges| edges.dock(side))
            .filter(|glide| glide.is_moving(now))
            .map(|glide| glide.value(now));
        if open.is_none() && !self.docks.dock(side).is_visible() {
            return None;
        }
        let extent = self.dock_extent(side, window, cx);
        let dock = self.render_dock(side, extent, cx).into_any_element();
        let Some(open) = open else {
            return Some(dock);
        };
        // The dock keeps its size and is uncovered from the slot's inner
        // edge, the one that moves.
        let slot = div().flex().flex_none().overflow_hidden();
        let slot = match side {
            DockSide::Right => slot.flex_row().h_full().w(px(extent * open)),
            DockSide::Bottom => slot.flex_col().w_full().h(px(extent * open)),
        };
        Some(slot.child(dock).into_any_element())
    }

    /// A pane's content, framed so it can be held at one size while
    /// something moves (see the module comment); content that holds no page
    /// is left as it is.
    pub(super) fn page_frame(
        &self,
        section: u32,
        pane: u32,
        kind: PaneKind,
        content: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !holds_page(kind) {
            return content;
        }
        let key = (section, pane);
        let shell = cx.entity().downgrade();
        let frame = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .on_prepaint(move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if size.0 > 0. && size.1 > 0. {
                    let _ = shell.update(cx, |shell, _| shell.motion.pages.insert(key, size));
                }
            });
        match self.motion.holds.get(&key) {
            // From the top left: the page moves with its place's top left
            // and is cut off at the far edges.
            Some(&(width, height)) => frame.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(width))
                    .h(px(height))
                    .child(content),
            ),
            None => frame.child(content),
        }
        .into_any_element()
    }
}
