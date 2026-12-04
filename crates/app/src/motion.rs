//! How things move, as numbers: a part of the window gliding in from its
//! edge and back out (the file tree, the docks), panes gliding from where
//! they were to where an arrangement put them, the size a page is held at
//! while the tree or a dock moves, and whether anything moves at all (the Animations setting and
//! Windows' own switch). The shell draws with these
//! (`shell/frame_motion.rs`). Pure, tested without a window.
//!
//! The rules (`docs/map/design.md`, "動き"): a thing enters from the edge
//! it lives on and leaves the way it came; what it pushes aside moves in
//! the same frames; in `ui::EDGE_ENTER_MS`, out `ui::EDGE_EXIT_MS`, eased
//! with `ui::settle`; a second press turns it around from where it is; with
//! animations off, everything happens in one frame.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::panes::{Node, SplitAxis};
use crate::ui;

/// Whether the app animates. Saved; it follows the system until the user
/// chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Animations {
    /// As Windows' "Animation effects" switch says.
    #[default]
    #[serde(rename = "system")]
    FollowSystem,
    #[serde(rename = "on")]
    On,
    #[serde(rename = "off")]
    Off,
}

impl Animations {
    pub const ALL: [Animations; 3] = [Animations::FollowSystem, Animations::On, Animations::Off];

    /// Stable name, as the saved layout writes it.
    pub fn id(self) -> &'static str {
        match self {
            Animations::FollowSystem => "system",
            Animations::On => "on",
            Animations::Off => "off",
        }
    }

    pub fn from_id(id: &str) -> Option<Animations> {
        Animations::ALL.into_iter().find(|choice| choice.id() == id)
    }

    /// As the Settings dialog names it.
    pub fn label(self) -> &'static str {
        match self {
            Animations::FollowSystem => "Follow system",
            Animations::On => "On",
            Animations::Off => "Off",
        }
    }

    /// Whether things move, when the system's own switch is `system`.
    pub fn enabled(self, system: bool) -> bool {
        match self {
            Animations::FollowSystem => system,
            Animations::On => true,
            Animations::Off => false,
        }
    }
}

/// How far in a part that comes and goes is (0 out of sight, 1 all there)
/// and where it is heading. Read at any moment with `value`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Glide {
    /// At rest, in (`open`) or out.
    pub fn resting(open: bool, now: Instant) -> Self {
        let at = if open { 1. } else { 0. };
        Self {
            from: at,
            to: at,
            start: now,
            duration: Duration::ZERO,
        }
    }

    /// Where it is at `now`: on its way from where it set off to where it
    /// heads, eased with `ui::settle`; from the end on, where it headed.
    pub fn value(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= self.duration {
            return self.to;
        }
        let t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        self.from + (self.to - self.from) * ui::settle(t)
    }

    /// Whether it heads in (or rests in).
    pub fn heads_in(&self) -> bool {
        self.to >= 1.
    }

    /// Where it heads: 1 in, 0 out.
    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.duration
    }

    /// Heads in (`open`) or out from wherever it is at `now`. The whole way
    /// takes `ui::EDGE_ENTER_MS` in and `ui::EDGE_EXIT_MS` out, part of the
    /// way that part of the time: a press while it moves turns it around at
    /// once, without finishing first. Without `animate`, it is there at once.
    pub fn head(&mut self, open: bool, now: Instant, animate: bool) {
        let here = self.value(now);
        let to = if open { 1. } else { 0. };
        let full = Duration::from_millis(cap(if open { ui::EDGE_ENTER_MS } else { ui::EDGE_EXIT_MS }));
        let duration = if animate {
            full.mul_f32((to - here).abs().min(1.))
        } else {
            Duration::ZERO
        };
        *self = Self {
            from: here,
            to,
            start: now,
            duration,
        };
    }
}

/// Nothing moves longer than `ui::MOTION_MAX_MS`.
fn cap(ms: u64) -> u64 {
    ms.min(ui::MOTION_MAX_MS)
}

/// A rectangle in the pane area, in pixels from its top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// `t` of the way from `self` to `to`: 0 is `self`, 1 is `to`, and
    /// every edge moves on a straight line between.
    pub fn lerp(self, to: Rect, t: f32) -> Rect {
        let at = |a: f32, b: f32| a + (b - a) * t;
        Rect {
            x: at(self.x, to.x),
            y: at(self.y, to.y),
            w: at(self.w, to.w),
            h: at(self.h, to.h),
        }
    }

    /// Kept inside an area of `area` (width, height) from its top left.
    pub fn inside(self, area: (f32, f32)) -> Rect {
        let x = self.x.clamp(0., area.0.max(0.));
        let y = self.y.clamp(0., area.1.max(0.));
        Rect {
            x,
            y,
            w: self.w.clamp(0., (area.0 - x).max(0.)),
            h: self.h.clamp(0., (area.1 - y).max(0.)),
        }
    }

    /// Scaled on each axis: into fractions of an area, or back to pixels.
    fn scaled(self, (sx, sy): (f32, f32)) -> Rect {
        Rect {
            x: self.x * sx,
            y: self.y * sy,
            w: self.w * sx,
            h: self.h * sy,
        }
    }
}

/// Where each pane's slot (its card and the half gap around it) lies when
/// `node` fills an area of `area`: each split gives its first child
/// `share(split)` of its length, as its resizable group lays them out. A
/// share that is missing, or not between 0 and 1, is even. In reading
/// order.
pub fn slot_rects(node: &Node, area: (f32, f32), share: &dyn Fn(u32) -> Option<f32>) -> Vec<(u32, Rect)> {
    let mut out = Vec::new();
    collect_rects(
        node,
        Rect {
            x: 0.,
            y: 0.,
            w: area.0,
            h: area.1,
        },
        share,
        &mut out,
    );
    out
}

fn collect_rects(node: &Node, rect: Rect, share: &dyn Fn(u32) -> Option<f32>, out: &mut Vec<(u32, Rect)>) {
    match node {
        Node::Leaf { id, .. } => out.push((*id, rect)),
        Node::Split {
            id,
            axis,
            first,
            second,
        } => {
            // The comparisons also drop NaN.
            let part = share(*id).filter(|part| *part > 0. && *part < 1.).unwrap_or(0.5);
            let (a, b) = match axis {
                SplitAxis::Horizontal => {
                    let w = rect.w * part;
                    (Rect { w, ..rect }, Rect { x: rect.x + w, w: rect.w - w, ..rect })
                }
                SplitAxis::Vertical => {
                    let h = rect.h * part;
                    (Rect { h, ..rect }, Rect { y: rect.y + h, h: rect.h - h, ..rect })
                }
            };
            collect_rects(first, a, share, out);
            collect_rects(second, b, share, out);
        }
    }
}

/// Panes gliding from where they were to where an arrangement put them.
/// Places are kept as fractions of the pane area, so if the area changes
/// size meanwhile (the file tree gliding, the window resized) the panes
/// stay inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Rearrange {
    from: HashMap<u32, Rect>,
    to: HashMap<u32, Rect>,
    start: Instant,
    duration: Duration,
}

impl Rearrange {
    /// Every pane from its place in `from` to its place in `to`, both
    /// measured in an area of `area`. `None` when there is nothing to
    /// glide: animations are off, the area is empty, the two do not hold
    /// the same panes, or no pane moves.
    pub fn new(
        from: &[(u32, Rect)],
        to: &[(u32, Rect)],
        area: (f32, f32),
        now: Instant,
        animate: bool,
    ) -> Option<Self> {
        if !animate || area.0 <= 0. || area.1 <= 0. || from.len() != to.len() {
            return None;
        }
        let share = (1. / area.0, 1. / area.1);
        let from: HashMap<u32, Rect> = from.iter().map(|(id, rect)| (*id, rect.scaled(share))).collect();
        let to: HashMap<u32, Rect> = to.iter().map(|(id, rect)| (*id, rect.scaled(share))).collect();
        if from.len() != to.len() || from.keys().any(|id| !to.contains_key(id)) || from == to {
            return None;
        }
        Some(Self {
            from,
            to,
            start: now,
            duration: Duration::from_millis(cap(ui::ARRANGE_GLIDE_MS)),
        })
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.duration
    }

    /// Whether it moves exactly these panes.
    pub fn holds(&self, panes: &[u32]) -> bool {
        panes.len() == self.to.len() && panes.iter().all(|pane| self.to.contains_key(pane))
    }

    /// Where `pane` is at `now`, in an area of `area`; never outside it.
    pub fn rect(&self, pane: u32, now: Instant, area: (f32, f32)) -> Option<Rect> {
        let (from, to) = (self.from.get(&pane)?, self.to.get(&pane)?);
        let elapsed = now.saturating_duration_since(self.start);
        let t = if elapsed >= self.duration {
            1.
        } else {
            ui::settle(elapsed.as_secs_f32() / self.duration.as_secs_f32())
        };
        Some(from.lerp(*to, t).scaled(area).inside(area))
    }

    /// Every pane's place at `now`, in an area of `area`.
    pub fn rects(&self, now: Instant, area: (f32, f32)) -> Vec<(u32, Rect)> {
        let mut rects: Vec<(u32, Rect)> = self
            .to
            .keys()
            .filter_map(|pane| Some((*pane, self.rect(*pane, now, area)?)))
            .collect();
        rects.sort_by_key(|(pane, _)| *pane);
        rects
    }
}

/// The size a page is held at while something moves: its place's size now,
/// or the size the place grows to by the end if that is bigger, so the
/// page is never smaller than its place at any moment of the motion (no gap
/// beside it) and is laid out once, not every frame. A hold already set
/// only grows (a motion turned around keeps the hold it began with).
pub fn hold_size(held: Option<(f32, f32)>, now: (f32, f32), growth: (f32, f32)) -> (f32, f32) {
    let want = (now.0 + growth.0.max(0.), now.1 + growth.1.max(0.));
    match held {
        Some(held) => (held.0.max(want.0), held.1.max(want.1)),
        None => want,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::PaneKind;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_glide_runs_from_its_start_to_its_end_and_stays_there() {
        let t0 = Instant::now();
        let mut glide = Glide::resting(false, t0);
        assert_eq!(glide.value(t0), 0.);
        assert!(!glide.is_moving(t0));
        glide.head(true, t0, true);
        // Begin: where it was.
        assert_eq!(glide.value(t0), 0.);
        assert!(glide.is_moving(t0));
        // Middle: past halfway at half time (it settles), and only forward.
        let half = glide.value(t0 + MS(ui::EDGE_ENTER_MS / 2));
        assert!(half > 0.5 && half < 1., "{half}");
        let mut last = 0.;
        for ms in 0..=ui::EDGE_ENTER_MS {
            let value = glide.value(t0 + MS(ms));
            assert!(value >= last && value <= 1., "{ms}: {value}");
            last = value;
        }
        // End, and after: all the way, at rest.
        assert_eq!(glide.value(t0 + MS(ui::EDGE_ENTER_MS)), 1.);
        assert_eq!(glide.value(t0 + MS(10_000)), 1.);
        assert!(!glide.is_moving(t0 + MS(ui::EDGE_ENTER_MS)));
        assert!(glide.heads_in());

        // Out takes the shorter time.
        let t1 = t0 + MS(1_000);
        glide.head(false, t1, true);
        assert!(glide.is_moving(t1 + MS(ui::EDGE_EXIT_MS - 1)));
        assert_eq!(glide.value(t1 + MS(ui::EDGE_EXIT_MS)), 0.);
        assert!(!glide.heads_in());
    }

    #[test]
    fn turning_around_keeps_the_place_and_takes_its_share_of_the_time() {
        let t0 = Instant::now();
        let mut glide = Glide::resting(false, t0);
        glide.head(true, t0, true);
        let turn = t0 + MS(40);
        let here = glide.value(turn);
        assert!(here > 0. && here < 1.);
        glide.head(false, turn, true);
        // No jump: it leaves from where it was.
        assert!(close(glide.value(turn), here));
        assert!(!glide.heads_in());
        // Back out in the share of the exit time the way back is.
        let back = MS(ui::EDGE_EXIT_MS).mul_f32(here);
        assert!(glide.is_moving(turn + back - MS(1)));
        assert!(!glide.is_moving(turn + back + MS(1)));
        assert_eq!(glide.value(turn + back + MS(1)), 0.);
        // And it only goes back, never past where it turned.
        let mut last = here;
        for ms in 0..=back.as_millis() as u64 {
            let value = glide.value(turn + MS(ms));
            assert!(value <= last + 1e-6 && value >= 0., "{ms}: {value}");
            last = value;
        }

        // Turned again on the way out: in from there, never a jump.
        let again = turn + MS(10);
        let here = glide.value(again);
        glide.head(true, again, true);
        assert!(close(glide.value(again), here));
        assert_eq!(glide.value(again + MS(ui::EDGE_ENTER_MS)), 1.);
    }

    #[test]
    fn with_animations_off_everything_is_there_at_once() {
        let t0 = Instant::now();
        let mut glide = Glide::resting(true, t0);
        glide.head(false, t0, false);
        assert_eq!(glide.value(t0), 0.);
        assert!(!glide.is_moving(t0));
        glide.head(true, t0, false);
        assert_eq!(glide.value(t0), 1.);

        let area = (1000., 600.);
        let a = [(1, Rect { x: 0., y: 0., w: 500., h: 600. }), (2, Rect { x: 500., y: 0., w: 500., h: 600. })];
        let b = [(1, Rect { x: 0., y: 0., w: 1000., h: 300. }), (2, Rect { x: 0., y: 300., w: 1000., h: 300. })];
        assert!(Rearrange::new(&a, &b, area, t0, false).is_none());
        assert!(Rearrange::new(&a, &b, area, t0, true).is_some());
    }

    #[test]
    fn the_switch_follows_the_system_only_when_told_to() {
        assert!(Animations::FollowSystem.enabled(true));
        assert!(!Animations::FollowSystem.enabled(false));
        for system in [true, false] {
            assert!(Animations::On.enabled(system));
            assert!(!Animations::Off.enabled(system));
        }
        assert_eq!(Animations::default(), Animations::FollowSystem);
        for choice in Animations::ALL {
            assert_eq!(Animations::from_id(choice.id()), Some(choice));
            assert!(!choice.label().is_empty());
            // Written as its id.
            assert_eq!(serde_json::to_value(choice).unwrap(), choice.id());
        }
        assert_eq!(Animations::from_id("System"), None);
    }

    fn leaf(id: u32) -> Node {
        Node::Leaf {
            id,
            kind: PaneKind::Notes,
        }
    }

    fn split(id: u32, axis: SplitAxis, first: Node, second: Node) -> Node {
        Node::Split {
            id,
            axis,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    #[test]
    fn slots_tile_the_area_by_each_splits_share() {
        // 1 | (2 over 3), the outer split at 0.25, the inner one even.
        let tree = split(10, SplitAxis::Horizontal, leaf(1), split(11, SplitAxis::Vertical, leaf(2), leaf(3)));
        let shares = |split: u32| (split == 10).then_some(0.25);
        let rects = slot_rects(&tree, (1200., 800.), &shares);
        assert_eq!(
            rects,
            vec![
                (1, Rect { x: 0., y: 0., w: 300., h: 800. }),
                (2, Rect { x: 300., y: 0., w: 900., h: 400. }),
                (3, Rect { x: 300., y: 400., w: 900., h: 400. }),
            ]
        );
        // A broken share is even.
        for bad in [0., 1., -0.5, 2., f32::NAN] {
            let rects = slot_rects(&tree, (1200., 800.), &|_| Some(bad));
            assert_eq!(rects[0].1.w, 600., "{bad}");
        }
        // The slots cover the area exactly.
        let area: f32 = rects.iter().map(|(_, r)| r.w * r.h).sum();
        assert!(close(area, 1200. * 800.));
    }

    #[test]
    fn a_rearrangement_glides_every_pane_and_never_leaves_the_area() {
        let t0 = Instant::now();
        let area = (1200., 800.);
        // A grid of four becomes four columns.
        let grid = split(
            10,
            SplitAxis::Horizontal,
            split(11, SplitAxis::Vertical, leaf(1), leaf(3)),
            split(12, SplitAxis::Vertical, leaf(2), leaf(4)),
        );
        let columns = split(
            20,
            SplitAxis::Horizontal,
            split(21, SplitAxis::Horizontal, leaf(1), leaf(2)),
            split(22, SplitAxis::Horizontal, leaf(3), leaf(4)),
        );
        let from = slot_rects(&grid, area, &|_| None);
        let to = slot_rects(&columns, area, &|_| None);
        let glide = Rearrange::new(&from, &to, area, t0, true).unwrap();
        assert!(glide.holds(&[1, 2, 3, 4]));
        assert!(!glide.holds(&[1, 2, 3]));
        let place = |rects: &[(u32, Rect)], pane: u32| rects.iter().find(|(id, _)| *id == pane).unwrap().1;

        // Begin where they were; end where they go.
        for pane in 1..=4 {
            assert_eq!(glide.rect(pane, t0, area), Some(place(&from, pane)));
            assert_eq!(glide.rect(pane, t0 + MS(ui::ARRANGE_GLIDE_MS), area), Some(place(&to, pane)));
        }
        assert!(glide.is_moving(t0 + MS(ui::ARRANGE_GLIDE_MS - 1)));
        assert!(!glide.is_moving(t0 + MS(ui::ARRANGE_GLIDE_MS)));

        // Every frame between: inside the area, and every edge moving one
        // way only.
        let mut last = glide.rects(t0, area);
        for ms in 1..=ui::ARRANGE_GLIDE_MS {
            let now = glide.rects(t0 + MS(ms), area);
            for ((pane, r), (_, before)) in now.iter().zip(&last) {
                assert!(r.x >= 0. && r.y >= 0. && r.x + r.w <= area.0 + 1e-3 && r.y + r.h <= area.1 + 1e-3);
                let (a, b) = (place(&from, *pane), place(&to, *pane));
                for (value, was, start, end) in [(r.x, before.x, a.x, b.x), (r.w, before.w, a.w, b.w), (r.h, before.h, a.h, b.h)] {
                    let toward = (end - start).signum();
                    assert!((value - was) * toward >= -1e-3, "pane {pane} at {ms} ms");
                }
            }
            last = now;
        }

        // A smaller area mid-way (the window resized): still inside it.
        let small = (700., 500.);
        for (_, r) in glide.rects(t0 + MS(50), small) {
            assert!(r.x + r.w <= small.0 + 1e-3 && r.y + r.h <= small.1 + 1e-3);
        }

        // Nothing moves, or the panes differ: no glide.
        assert!(Rearrange::new(&from, &from, area, t0, true).is_none());
        assert!(Rearrange::new(&from, &to[..3], area, t0, true).is_none());
        assert!(Rearrange::new(&from, &to, (0., 800.), t0, true).is_none());
    }

    #[test]
    fn a_rect_is_kept_inside_its_area() {
        let area = (100., 50.);
        let r = Rect { x: -10., y: 40., w: 200., h: 30. }.inside(area);
        assert_eq!(r, Rect { x: 0., y: 40., w: 100., h: 10. });
        let a = Rect { x: 0., y: 0., w: 10., h: 10. };
        let b = Rect { x: 90., y: 40., w: 10., h: 10. };
        assert_eq!(a.lerp(b, 0.), a);
        assert_eq!(a.lerp(b, 1.), b);
        assert_eq!(a.lerp(b, 0.5), Rect { x: 45., y: 20., w: 10., h: 10. });
    }

    #[test]
    fn a_held_page_is_never_smaller_than_its_place_and_only_grows() {
        // The tree hides: the pane may grow by the tree's width.
        assert_eq!(hold_size(None, (800., 600.), (248., 0.)), (1048., 600.));
        // The tree shows: the pane only shrinks, so the page keeps its size.
        assert_eq!(hold_size(None, (800., 600.), (0., 0.)), (800., 600.));
        assert_eq!(hold_size(None, (800., 600.), (-248., 0.)), (800., 600.));
        // Turned around half way: the hold it has is big enough and stays.
        assert_eq!(hold_size(Some((1048., 600.)), (924., 600.), (124., 0.)), (1048., 600.));
        // Another motion that may grow it more raises it.
        assert_eq!(hold_size(Some((1048., 600.)), (1048., 600.), (0., 300.)), (1048., 900.));
    }
}
