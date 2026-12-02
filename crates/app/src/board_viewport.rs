//! Which part of a board shows, and how big: pan and zoom, and the way
//! between places on the board and on the screen. Screen places are in
//! pixels from the board view's top left corner.
//!
//! Pure, tested without a window.

use app_core::boards::{Area, Pos};

/// The zoom stays between these (1 is 100 %).
pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 4.;

/// The corner of the view stays this close to the board's origin: a little
/// further than items can be.
const PAN_LIMIT: f32 = 1_100_000.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// The place on the board at the view's top left corner.
    origin: Pos,
    zoom: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            origin: Pos::new(0., 0.),
            zoom: 1.,
        }
    }
}

impl Viewport {
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The zoom as it is shown, in percent.
    pub fn percent(&self) -> u32 {
        (self.zoom * 100.).round() as u32
    }

    pub fn to_screen(&self, p: Pos) -> Pos {
        Pos::new((p.x - self.origin.x) * self.zoom, (p.y - self.origin.y) * self.zoom)
    }

    pub fn to_board(&self, p: Pos) -> Pos {
        Pos::new(p.x / self.zoom + self.origin.x, p.y / self.zoom + self.origin.y)
    }

    /// The part of the board a view of `size` shows.
    pub fn visible(&self, (width, height): (f32, f32)) -> Area {
        Area::between(self.origin, self.to_board(Pos::new(width, height)))
    }

    /// Moves the board by `(dx, dy)` pixels under the view.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let kept = |v: f32, old: f32| if v.is_finite() { v.clamp(-PAN_LIMIT, PAN_LIMIT) } else { old };
        self.origin = Pos::new(
            kept(self.origin.x - dx / self.zoom, self.origin.x),
            kept(self.origin.y - dy / self.zoom, self.origin.y),
        );
    }

    /// Zooms to `zoom` (held to its range); what is at `around` on the
    /// screen stays there.
    pub fn zoom_to(&mut self, zoom: f32, around: Pos) {
        if !zoom.is_finite() {
            return;
        }
        let fixed = self.to_board(around);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let moved = self.to_screen(fixed);
        self.pan(around.x - moved.x, around.y - moved.y);
    }

    /// Shows all of `area` in the middle of a view of `size`, with `margin`
    /// pixels around it and never above 100 %.
    pub fn fit(area: &Area, (width, height): (f32, f32), margin: f32) -> Self {
        let room = |extent: f32| (extent - 2. * margin).max(1.);
        let zoom = (room(width) / area.width().max(1.))
            .min(room(height) / area.height().max(1.))
            .clamp(MIN_ZOOM, 1.);
        let center = area.center();
        Self {
            origin: center.moved(-width / 2. / zoom, -height / 2. / zoom),
            zoom,
        }
    }
}

/// The points of a line on the screen, without those that would not show:
/// each is at least `step` pixels from the one before. The last one stays.
pub fn screen_line(points: impl IntoIterator<Item = Pos>, view: &Viewport, step: f32) -> Vec<Pos> {
    let mut line: Vec<Pos> = Vec::new();
    let mut end = None;
    for point in points {
        let at = view.to_screen(point);
        end = Some(at);
        if line.last().is_none_or(|last| last.distance(at) >= step) {
            line.push(at);
            end = None;
        }
    }
    line.extend(end);
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Pos {
        Pos::new(x, y)
    }

    fn near(a: Pos, b: Pos) -> bool {
        a.distance(b) < 0.01
    }

    #[test]
    fn places_go_to_the_screen_and_back() {
        let mut view = Viewport::default();
        assert_eq!(view.to_screen(p(10., 20.)), p(10., 20.));
        view.pan(-100., 50.);
        assert_eq!(view.to_screen(p(100., 0.)), p(0., 50.));
        view.zoom_to(2., p(0., 0.));
        for place in [p(0., 0.), p(123.4, -56.7), p(-900., 4000.)] {
            assert!(near(view.to_board(view.to_screen(place)), place));
        }
        assert_eq!(view.percent(), 200);
    }

    #[test]
    fn zooming_keeps_the_place_under_the_pointer() {
        let mut view = Viewport::default();
        view.pan(37., -12.);
        let pointer = p(300., 200.);
        let under = view.to_board(pointer);
        for zoom in [1.3, 4., 0.1, 0.77, 1.] {
            view.zoom_to(zoom, pointer);
            assert_eq!(view.zoom(), zoom);
            assert!(near(view.to_board(pointer), under), "{zoom}");
        }
    }

    #[test]
    fn the_zoom_stays_in_its_range() {
        let mut view = Viewport::default();
        for (asked, got) in [(0.01, MIN_ZOOM), (99., MAX_ZOOM), (0., MIN_ZOOM), (-3., MIN_ZOOM)] {
            view.zoom_to(asked, p(10., 10.));
            assert_eq!(view.zoom(), got);
        }
        let before = view;
        view.zoom_to(f32::NAN, p(0., 0.));
        view.pan(f32::INFINITY, f32::NAN);
        assert_eq!(view, before);
        // Nor does the board get lost.
        view.pan(-1e30, 0.);
        assert!(view.to_board(p(0., 0.)).x <= PAN_LIMIT);
    }

    #[test]
    fn fitting_shows_all_of_the_board_in_the_middle() {
        let size = (800., 600.);
        let area = Area::between(p(-2000., 100.), p(2000., 900.));
        let view = Viewport::fit(&area, size, 40.);
        let shown = view.visible(size);
        assert!(shown.min.x <= area.min.x && shown.max.x >= area.max.x);
        assert!(shown.min.y <= area.min.y && shown.max.y >= area.max.y);
        assert!(near(shown.center(), area.center()));
        // The margin on the side that decides.
        assert!((view.to_screen(area.min).x - 40.).abs() < 0.1);

        // A small board is not blown up, a huge one not below the range.
        let dot = Area::between(p(5., 5.), p(5., 5.));
        let view = Viewport::fit(&dot, size, 40.);
        assert_eq!(view.zoom(), 1.);
        assert!(near(view.to_screen(p(5., 5.)), p(400., 300.)));
        let huge = Area::between(p(0., 0.), p(500_000., 10.));
        assert_eq!(Viewport::fit(&huge, size, 40.).zoom(), MIN_ZOOM);
        // A view too small for its margins still gives a zoom.
        assert_eq!(Viewport::fit(&huge, (10., 10.), 40.).zoom(), MIN_ZOOM);
    }

    #[test]
    fn a_line_on_the_screen_drops_what_does_not_show() {
        let mut view = Viewport::default();
        let points: Vec<Pos> = (0..=100).map(|x| p(x as f32, 0.)).collect();
        assert_eq!(screen_line(points.clone(), &view, 1.).len(), 101);
        view.zoom_to(0.1, p(0., 0.));
        let line = screen_line(points, &view, 1.);
        assert!((10..=12).contains(&line.len()), "{}", line.len());
        assert!(near(line[0], p(0., 0.)) && near(line[line.len() - 1], p(10., 0.)));
        // A dot is one point.
        assert_eq!(screen_line([p(3., 4.)], &view, 1.).len(), 1);
    }
}
