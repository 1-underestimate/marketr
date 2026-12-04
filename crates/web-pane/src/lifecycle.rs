//! When a native web view is shown, hidden or suspended, and where its window
//! goes. Pure rules; `native` and `element` apply them.
//!
//! A WebView2 is a child window above GPUI's surface. If GPUI simply stops
//! drawing the element, the window stays where it was and keeps covering
//! whatever GPUI draws there next. So the view must be hidden whenever its
//! element was not painted in the last frame.

use std::time::{Duration, Instant};

/// The facts [`should_be_visible`] looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisibilityInput {
    /// The native view exists.
    pub created: bool,
    /// The element was painted in the frame just drawn.
    pub painted: bool,
    /// The host has not hidden the view on purpose.
    pub wanted: bool,
    /// Part of the element is inside its clip (not scrolled or sized away).
    pub has_area: bool,
    /// A modal overlay replaced the page with its snapshot.
    pub covered_by_modal: bool,
}

/// The one rule for showing the native window.
pub fn should_be_visible(i: VisibilityInput) -> bool {
    i.created && i.painted && i.wanted && i.has_area && !i.covered_by_modal
}

/// Whether a hidden view should be suspended now. `hidden_for` is `None` while
/// it is visible. A modal snapshot is a short hide and never suspends.
pub fn should_suspend(
    hidden_for: Option<Duration>,
    after: Duration,
    already_suspended: bool,
    covered_by_modal: bool,
) -> bool {
    match hidden_for {
        Some(d) => !after.is_zero() && d >= after && !already_suspended && !covered_by_modal,
        None => false,
    }
}

/// The longest wait between two tries to suspend a hidden page that keeps
/// refusing (one playing sound, say).
pub const SUSPEND_RETRY_MAX: Duration = Duration::from_secs(600);

/// How long a hidden page that refused to be suspended `refusals` times in a
/// row waits before the next try: the suspend time, doubled for each refusal
/// after the first, at most [`SUSPEND_RETRY_MAX`] (or the suspend time, when
/// that is longer).
pub fn retry_after(after: Duration, refusals: u32) -> Duration {
    let doubled = after.saturating_mul(1u32 << refusals.saturating_sub(1).min(16));
    doubled.min(SUSPEND_RETRY_MAX.max(after))
}

/// What the layer asks of WebView2 for a page as it is hidden and shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Hold as little memory as it can (`MemoryUsageTargetLevel` low).
    /// Scripts keep running; WebView2 may move some of its memory to disk.
    MemoryLow,
    /// Normal memory again, before the page paints.
    MemoryNormal,
    /// Wake a page that was asked to suspend.
    Resume,
}

/// One page's rest while it is not on screen: since when it is hidden,
/// whether its memory target is low, whether it was asked to suspend, and
/// how often in a row it refused. Pure: the layer keeps one per view, tells
/// it what happened and asks WebView2 what it returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rest {
    hidden_at: Option<Instant>,
    low: bool,
    /// TrySuspend was asked and not refused (its answer may be on its way).
    suspended: bool,
    refusals: u32,
    /// No try before this (after a refusal).
    next_try: Option<Instant>,
}

impl Rest {
    /// The page is on screen again: everything it asked of WebView2 is
    /// undone, in this order, before it paints.
    pub fn show(&mut self) -> impl Iterator<Item = Ask> + use<> {
        let resume = self.suspended.then_some(Ask::Resume);
        let normal = self.low.then_some(Ask::MemoryNormal);
        *self = Rest::default();
        [resume, normal].into_iter().flatten()
    }

    /// The page is not on screen (called for every frame that does not show
    /// it). A page under a modal's snapshot is back in a moment: it keeps
    /// its memory. Returns [`Ask::MemoryLow`] once, when the page starts to
    /// rest; that is also when its suspend timer starts.
    pub fn hide(&mut self, now: Instant, covered_by_modal: bool) -> Option<Ask> {
        self.hidden_at.get_or_insert(now);
        if covered_by_modal || self.low {
            return None;
        }
        self.low = true;
        Some(Ask::MemoryLow)
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden_at.is_some()
    }

    pub fn is_low(&self) -> bool {
        self.low
    }

    /// Asked to suspend, and not refused (yet).
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Refusals in a row while hidden.
    pub fn refusals(&self) -> u32 {
        self.refusals
    }

    /// Whether to ask WebView2 to suspend the page now: hidden long enough,
    /// not asked yet, not under a modal, and not waiting after a refusal.
    pub fn due(&self, now: Instant, after: Duration, covered_by_modal: bool) -> bool {
        let hidden_for = self.hidden_at.map(|t| now.saturating_duration_since(t));
        should_suspend(hidden_for, after, self.suspended, covered_by_modal) && self.next_try.is_none_or(|t| now >= t)
    }

    /// TrySuspend was asked.
    pub fn asked_suspend(&mut self) {
        self.suspended = true;
    }

    /// WebView2 did not suspend the page. It stays hidden with its low
    /// target and is tried again later; returns how long until then, or
    /// `None` when it is on screen again (nothing to try).
    pub fn refused(&mut self, now: Instant, after: Duration) -> Option<Duration> {
        self.hidden_at?;
        self.suspended = false;
        self.refusals = self.refusals.saturating_add(1);
        let wait = retry_after(after, self.refusals);
        self.next_try = Some(now + wait);
        Some(wait)
    }

    /// How long until the next try after a refusal (zero when it is due).
    pub fn next_try_in(&self, now: Instant) -> Option<Duration> {
        self.next_try.map(|t| t.saturating_duration_since(now))
    }
}

/// How far the square web area must sit inside a card with rounded corners so
/// the corners never cover the page: the corner arc reaches
/// `r * (1 - 1/sqrt 2)` into the diagonal, plus the border.
pub fn min_inset(card_radius: f32, border: f32) -> f32 {
    let r = card_radius.max(0.0);
    (r * (1.0 - std::f32::consts::FRAC_1_SQRT_2) + border.max(0.0)).ceil()
}

/// A rectangle in device pixels: left, top, right, bottom (exclusive).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DevRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl DevRect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    /// Logical origin and size to device pixels, rounding the origin and the
    /// size separately like wry does, so the window and its region agree.
    pub fn from_logical(x: f32, y: f32, w: f32, h: f32, scale: f32) -> Self {
        let s = f64::from(scale);
        let l = (f64::from(x) * s).round() as i32;
        let t = (f64::from(y) * s).round() as i32;
        let w = (f64::from(w) * s).round() as i32;
        let h = (f64::from(h) * s).round() as i32;
        Self::new(l, t, l + w.max(0), t + h.max(0))
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn is_empty(&self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    pub fn intersect(&self, o: &DevRect) -> DevRect {
        DevRect::new(self.left.max(o.left), self.top.max(o.top), self.right.min(o.right), self.bottom.min(o.bottom))
    }

    /// This rectangle relative to `origin`'s top-left corner.
    pub fn relative_to(&self, origin: &DevRect) -> DevRect {
        DevRect::new(self.left - origin.left, self.top - origin.top, self.right - origin.left, self.bottom - origin.top)
    }
}

/// The window region of one web view.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RegionPlan {
    /// No region: the whole window shows.
    Full,
    /// Show `visible` (local to the window) minus `holes`.
    Clipped { visible: DevRect, holes: Vec<DevRect> },
    /// Nothing shows; the caller hides the window instead.
    Nothing,
}

/// Work out the region for a web view whose window covers `document` (window
/// coordinates), of which `clip` is visible, with native overlays at `holes`.
pub fn region_plan(document: DevRect, clip: DevRect, holes: &[DevRect]) -> RegionPlan {
    let visible = document.intersect(&clip);
    if visible.is_empty() {
        return RegionPlan::Nothing;
    }
    let local_visible = visible.relative_to(&document);
    let local_holes: Vec<DevRect> = holes
        .iter()
        .map(|h| h.intersect(&visible).relative_to(&document))
        .filter(|h| !h.is_empty())
        .collect();
    if local_holes.contains(&local_visible) {
        return RegionPlan::Nothing;
    }
    let full = DevRect::new(0, 0, document.width(), document.height());
    if local_visible == full && local_holes.is_empty() {
        RegionPlan::Full
    } else {
        RegionPlan::Clipped { visible: local_visible, holes: local_holes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> VisibilityInput {
        VisibilityInput { created: true, painted: true, wanted: true, has_area: true, covered_by_modal: false }
    }

    #[test]
    fn visible_only_when_everything_agrees() {
        assert!(should_be_visible(all()));
        assert!(!should_be_visible(VisibilityInput { created: false, ..all() }));
        assert!(!should_be_visible(VisibilityInput { painted: false, ..all() }), "section switched away");
        assert!(!should_be_visible(VisibilityInput { wanted: false, ..all() }));
        assert!(!should_be_visible(VisibilityInput { has_area: false, ..all() }));
        assert!(!should_be_visible(VisibilityInput { covered_by_modal: true, ..all() }));
        assert!(!should_be_visible(VisibilityInput::default()));
    }

    #[test]
    fn suspend_after_a_while_hidden() {
        let after = Duration::from_secs(30);
        assert!(!should_suspend(None, after, false, false));
        assert!(!should_suspend(Some(Duration::from_secs(5)), after, false, false));
        assert!(should_suspend(Some(Duration::from_secs(30)), after, false, false));
        assert!(!should_suspend(Some(Duration::from_secs(90)), after, true, false));
        assert!(!should_suspend(Some(Duration::from_secs(90)), after, false, true));
        assert!(!should_suspend(Some(Duration::from_secs(90)), Duration::ZERO, false, false));
    }

    #[test]
    fn a_hidden_page_rests_and_comes_back() {
        let after = Duration::from_secs(30);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut rest = Rest::default();
        // Shown: nothing to undo.
        assert_eq!(rest.show().collect::<Vec<_>>(), vec![]);
        // Hidden: low at once, once, before any suspend.
        assert_eq!(rest.hide(at(0), false), Some(Ask::MemoryLow));
        assert_eq!(rest.hide(at(1), false), None, "asked once, not every frame");
        assert!(rest.is_low() && rest.is_hidden() && !rest.is_suspended());
        assert!(!rest.due(at(29), after, false));
        // Suspended after the suspend time, hidden since the first frame.
        assert!(rest.due(at(30), after, false));
        rest.asked_suspend();
        assert!(!rest.due(at(31), after, false), "asked once");
        // Shown again: woken, then normal memory, in that order.
        assert_eq!(rest.show().collect::<Vec<_>>(), vec![Ask::Resume, Ask::MemoryNormal]);
        assert_eq!(rest, Rest::default());
    }

    #[test]
    fn a_refused_suspend_is_tried_again_later() {
        let after = Duration::from_secs(30);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut rest = Rest::default();
        rest.hide(at(0), false);
        rest.asked_suspend();
        // Refused (a page playing sound): stays low, waits, tries again.
        assert_eq!(rest.refused(at(30), after), Some(Duration::from_secs(30)));
        assert!(rest.is_low() && !rest.is_suspended());
        assert_eq!(rest.refusals(), 1);
        assert_eq!(rest.next_try_in(at(40)), Some(Duration::from_secs(20)));
        assert!(!rest.due(at(59), after, false));
        assert!(rest.due(at(60), after, false));
        rest.asked_suspend();
        // Each refusal in a row waits twice as long.
        assert_eq!(rest.refused(at(60), after), Some(Duration::from_secs(60)));
        assert!(!rest.due(at(119), after, false));
        assert!(rest.due(at(120), after, false));
        rest.asked_suspend();
        // The time accepted this time: nothing more to try.
        assert!(!rest.due(at(500), after, false));
        // Shown: wake, normal, and the count starts over.
        assert_eq!(rest.show().collect::<Vec<_>>(), vec![Ask::Resume, Ask::MemoryNormal]);
        assert_eq!(rest.refusals(), 0);
        // A refusal that arrives after the page is back changes nothing.
        assert_eq!(rest.refused(at(501), after), None);
        assert_eq!(rest, Rest::default());
    }

    #[test]
    fn retries_wait_longer_up_to_a_limit() {
        let s = Duration::from_secs;
        assert_eq!(retry_after(s(30), 1), s(30));
        assert_eq!(retry_after(s(30), 2), s(60));
        assert_eq!(retry_after(s(30), 3), s(120));
        assert_eq!(retry_after(s(30), 6), SUSPEND_RETRY_MAX);
        assert_eq!(retry_after(s(30), u32::MAX), SUSPEND_RETRY_MAX);
        // A Browser tab's five minutes: then ten, then ten again.
        assert_eq!(retry_after(s(300), 1), s(300));
        assert_eq!(retry_after(s(300), 2), s(600));
        assert_eq!(retry_after(s(300), 3), s(600));
        // A suspend time longer than the limit is never shortened.
        assert_eq!(retry_after(s(3600), 4), s(3600));
    }

    #[test]
    fn a_modal_snapshot_keeps_the_page_awake() {
        let after = Duration::from_secs(30);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut rest = Rest::default();
        // Under a modal: hidden, but memory and suspend stay as they are.
        assert_eq!(rest.hide(at(0), true), None);
        assert!(rest.is_hidden() && !rest.is_low());
        assert!(!rest.due(at(90), after, true));
        // The modal closed and the page is still not drawn (another section):
        // it rests now, its time counted from when it was hidden.
        assert_eq!(rest.hide(at(91), false), Some(Ask::MemoryLow));
        assert!(rest.due(at(91), after, false));
        // The modal closed over the page itself: it was never low.
        let mut rest = Rest::default();
        rest.hide(at(0), true);
        assert_eq!(rest.show().collect::<Vec<_>>(), vec![]);
    }

    #[test]
    fn inset_keeps_square_corners_inside_the_card() {
        assert_eq!(min_inset(10.0, 1.0), 4.0);
        assert_eq!(min_inset(0.0, 0.0), 0.0);
        assert_eq!(min_inset(16.0, 1.0), 6.0);
        // The corner of the square sits inside the arc.
        let (r, inset) = (12.0f32, min_inset(12.0, 0.0));
        let d = ((r - inset).powi(2) * 2.0).sqrt();
        assert!(d <= r, "corner at distance {d} from the arc centre, radius {r}");
    }

    #[test]
    fn logical_to_device() {
        assert_eq!(DevRect::from_logical(10.0, 20.0, 100.0, 50.0, 1.0), DevRect::new(10, 20, 110, 70));
        assert_eq!(DevRect::from_logical(10.5, 0.5, 80.5, 40.5, 1.25), DevRect::new(13, 1, 114, 52));
        assert!(DevRect::from_logical(0.0, 0.0, -5.0, 10.0, 1.0).is_empty());
    }

    #[test]
    fn regions() {
        let doc = DevRect::new(100, 100, 500, 400);
        assert_eq!(region_plan(doc, DevRect::new(0, 0, 1000, 1000), &[]), RegionPlan::Full);
        assert_eq!(region_plan(doc, DevRect::new(0, 0, 50, 50), &[]), RegionPlan::Nothing);
        // Scrolled half out of its clip.
        assert_eq!(
            region_plan(doc, DevRect::new(0, 250, 1000, 1000), &[]),
            RegionPlan::Clipped { visible: DevRect::new(0, 150, 400, 300), holes: vec![] }
        );
        // A menu overlapping the top-right corner, and one far away.
        let menu = DevRect::new(400, 50, 600, 200);
        let far = DevRect::new(800, 800, 900, 900);
        assert_eq!(
            region_plan(doc, DevRect::new(0, 0, 1000, 1000), &[menu, far]),
            RegionPlan::Clipped { visible: DevRect::new(0, 0, 400, 300), holes: vec![DevRect::new(300, 0, 400, 100)] }
        );
        // A hole that covers everything visible.
        assert_eq!(region_plan(doc, DevRect::new(0, 0, 1000, 1000), &[DevRect::new(0, 0, 999, 999)]), RegionPlan::Nothing);
    }
}
