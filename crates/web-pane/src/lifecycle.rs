//! When a native web view is shown, hidden or suspended, and where its window
//! goes. Pure rules; `native` and `element` apply them.
//!
//! A WebView2 is a child window above GPUI's surface. If GPUI simply stops
//! drawing the element, the window stays where it was and keeps covering
//! whatever GPUI draws there next. So the view must be hidden whenever its
//! element was not painted in the last frame.

use std::time::Duration;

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
