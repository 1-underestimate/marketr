//! The outline of a stroke: the shape its line covers, with round ends and
//! bends. Outlining is most of the cost of drawing a stroke, so a stroke on
//! the board is outlined once for a band of zoom levels and kept; each
//! frame only scales and moves the outline into place. Panning and zooming
//! a board of many strokes then no longer outlines them all again.
//!
//! Pure, tested without a window.

use std::collections::HashMap;

use app_core::boards::{Pos, Stroke};

/// How finely curves are kept, per unit of the outline: as GPUI outlines
/// its own lines, so a kept outline is never coarser than one GPUI makes.
const RESOLUTION: f32 = 2.;

/// One step along an outline. Places are in outline units: the board, from
/// the outline's origin, scaled by its band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(Pos),
    Line(Pos),
    /// Through a control place to a place.
    Quad(Pos, Pos),
    /// Through two control places to a place.
    Cubic(Pos, Pos, Pos),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A stroke of one place: a disc this wide, at the origin.
    Dot(f32),
    /// Closed contours, filled where they wind round (non-zero).
    Steps(Vec<Step>),
}

/// A stroke's outline, made at `band`.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// Where on the board the outline's (0, 0) is: the stroke's first place.
    pub origin: Pos,
    /// The zoom it was made at.
    pub band: f32,
    pub shape: Shape,
}

/// The zoom an outline is made at for a view at `zoom`: the power of two at
/// or above it. The outline is only ever shrunk to fit the view, by half at
/// most, so its curves stay at least as fine as when made for that zoom.
pub fn band(zoom: f32) -> f32 {
    let zoom = if zoom.is_finite() && zoom > 0. { zoom } else { 1. };
    2f32.powi(zoom.log2().ceil() as i32)
}

/// The places of a line, each at least `step` from the one kept before it;
/// the last one stays.
pub fn thinned(points: impl IntoIterator<Item = Pos>, step: f32) -> Vec<Pos> {
    let mut line: Vec<Pos> = Vec::new();
    let mut end = None;
    for point in points {
        end = Some(point);
        if line.last().is_none_or(|last| last.distance(point) >= step) {
            line.push(point);
            end = None;
        }
    }
    line.extend(end);
    line
}

/// The outline of `stroke` at `band`. Its line keeps places `step` units
/// apart once scaled, and bends smoothly through them: from middle to
/// middle of each pair, pulled by the place between.
pub fn outline(stroke: &Stroke, band: f32, step: f32) -> Option<Outline> {
    let origin = *stroke.points().first()?;
    let scaled = stroke
        .points()
        .iter()
        .map(|p| Pos::new((p.x - origin.x) * band, (p.y - origin.y) * band));
    let line = thinned(scaled, step);
    let width = stroke.width() * band;
    if let [_] = line[..] {
        return Some(Outline { origin, band, shape: Shape::Dot(width) });
    }
    let mut path = tiny_skia_path::PathBuilder::new();
    path.move_to(line[0].x, line[0].y);
    for pair in line[1..].windows(2) {
        let middle = Pos::new((pair[0].x + pair[1].x) / 2., (pair[0].y + pair[1].y) / 2.);
        path.quad_to(pair[0].x, pair[0].y, middle.x, middle.y);
    }
    let last = line.last()?;
    path.line_to(last.x, last.y);
    let pen = tiny_skia_path::Stroke {
        width,
        line_cap: tiny_skia_path::LineCap::Round,
        line_join: tiny_skia_path::LineJoin::Round,
        ..tiny_skia_path::Stroke::default()
    };
    let covered = path.finish()?.stroke(&pen, RESOLUTION)?;
    let at = |p: tiny_skia_path::Point| Pos::new(p.x, p.y);
    let steps = covered
        .segments()
        .map(|segment| match segment {
            tiny_skia_path::PathSegment::MoveTo(p) => Step::Move(at(p)),
            tiny_skia_path::PathSegment::LineTo(p) => Step::Line(at(p)),
            tiny_skia_path::PathSegment::QuadTo(c, p) => Step::Quad(at(c), at(p)),
            tiny_skia_path::PathSegment::CubicTo(a, b, p) => Step::Cubic(at(a), at(b), at(p)),
            tiny_skia_path::PathSegment::Close => Step::Close,
        })
        .collect();
    Some(Outline { origin, band, shape: Shape::Steps(steps) })
}

/// The outlines of a board's strokes, kept between frames by item.
///
/// What the board shows is drawn in rounds (the items at rest each time
/// they are drawn again). An outline not asked for during a round and the
/// one after it is let go, so only what is in view stays.
#[derive(Default)]
pub struct Outlines {
    current: HashMap<u64, Kept>,
    previous: HashMap<u64, Kept>,
}

struct Kept {
    stroke: Stroke,
    outline: Option<Outline>,
}

impl Outlines {
    /// The outline of item `id`, the stroke `stroke`, for a view at `zoom`:
    /// the kept one when the stroke and the band are the same, else a new
    /// one. `None` when the stroke has no outline.
    pub fn get(&mut self, id: u64, stroke: &Stroke, zoom: f32, step: f32) -> Option<&Outline> {
        let band = band(zoom);
        let fits = |kept: &Kept| {
            kept.outline.as_ref().is_none_or(|outline| outline.band == band) && kept.stroke == *stroke
        };
        if !self.current.get(&id).is_some_and(fits) {
            let kept = match self.previous.remove(&id) {
                Some(kept) if fits(&kept) => kept,
                _ => Kept { stroke: stroke.clone(), outline: outline(stroke, band, step) },
            };
            self.current.insert(id, kept);
        }
        self.current.get(&id).and_then(|kept| kept.outline.as_ref())
    }

    /// Starts a round.
    pub fn turn(&mut self) {
        self.previous = std::mem::take(&mut self.current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_core::boards::Color;

    fn p(x: f32, y: f32) -> Pos {
        Pos::new(x, y)
    }

    fn stroke(points: &[Pos], width: f32) -> Stroke {
        Stroke::new(points.to_vec(), Color::Ink, width).unwrap()
    }

    /// The box around the places an outline passes, in outline units
    /// (control places can be outside the shape).
    fn reach(outline: &Outline) -> (Pos, Pos) {
        let Shape::Steps(steps) = &outline.shape else {
            panic!("not a line");
        };
        let places: Vec<Pos> = steps
            .iter()
            .filter_map(|step| match *step {
                Step::Move(a) | Step::Line(a) | Step::Quad(_, a) | Step::Cubic(_, _, a) => Some(a),
                Step::Close => None,
            })
            .collect();
        let min = places.iter().fold(p(f32::MAX, f32::MAX), |m, a| p(m.x.min(a.x), m.y.min(a.y)));
        let max = places.iter().fold(p(f32::MIN, f32::MIN), |m, a| p(m.x.max(a.x), m.y.max(a.y)));
        (min, max)
    }

    /// How many outlines are kept.
    fn kept(outlines: &Outlines) -> usize {
        outlines.current.len() + outlines.previous.len()
    }

    fn near(a: Pos, b: Pos) -> bool {
        a.distance(b) < 0.05
    }

    #[test]
    fn the_band_is_the_power_of_two_at_or_above_the_zoom() {
        assert_eq!(band(1.), 1.);
        assert_eq!(band(0.55), 1.);
        assert_eq!(band(0.5), 0.5);
        assert_eq!(band(0.3), 0.5);
        assert_eq!(band(1.2), 2.);
        assert_eq!(band(4.), 4.);
        assert_eq!(band(0.1), 0.125);
        assert_eq!(band(f32::NAN), 1.);
        assert_eq!(band(0.), 1.);
    }

    #[test]
    fn close_places_are_left_out_but_the_last_stays() {
        let line = thinned([p(0., 0.), p(0.5, 0.), p(1., 0.), p(1.2, 0.)], 1.);
        assert_eq!(line, vec![p(0., 0.), p(1., 0.), p(1.2, 0.)]);
        assert_eq!(thinned([p(3., 4.)], 1.), vec![p(3., 4.)]);
        assert!(thinned([], 1.).is_empty());
    }

    #[test]
    fn a_line_is_outlined_around_its_places_with_round_ends() {
        // A straight line 100 long and 4 wide, at 100 %.
        let outline = outline(&stroke(&[p(10., 20.), p(60., 20.), p(110., 20.)], 4.), 1., 0.75).unwrap();
        assert_eq!(outline.origin, p(10., 20.));
        let (min, max) = reach(&outline);
        // Half the width past each end, and to each side.
        assert!(near(min, p(-2., -2.)) && near(max, p(102., 2.)), "{min:?} {max:?}");
    }

    #[test]
    fn an_outline_is_made_at_its_band() {
        let line = stroke(&[p(0., 0.), p(50., 0.), p(100., 0.)], 4.);
        let outline = outline(&line, 2., 0.75).unwrap();
        assert_eq!(outline.band, 2.);
        let (min, max) = reach(&outline);
        assert!(near(min, p(-4., -4.)) && near(max, p(204., 4.)), "{min:?} {max:?}");
    }

    #[test]
    fn a_dot_is_a_disc_and_a_very_short_line_keeps_its_ends() {
        let dot = outline(&stroke(&[p(5., 5.)], 8.), 0.5, 0.75).unwrap();
        assert_eq!(dot, Outline { origin: p(5., 5.), band: 0.5, shape: Shape::Dot(4.) });
        // Shorter than a step once scaled: still from its start to its end.
        let short = outline(&stroke(&[p(5., 5.), p(5.2, 5.), p(5.5, 5.)], 8.), 0.5, 0.75).unwrap();
        let (min, max) = reach(&short);
        assert!(near(min, p(-2., -2.)) && near(max, p(2.25, 2.)), "{min:?} {max:?}");
    }

    #[test]
    fn outlines_are_kept_while_the_stroke_and_the_band_stay() {
        let line = stroke(&[p(0., 0.), p(50., 10.), p(100., 0.)], 4.);
        let mut outlines = Outlines::default();
        let first = outlines.get(1, &line, 1., 0.75).cloned().unwrap();
        // Panning keeps the zoom; zooming within the band keeps the outline.
        assert_eq!(outlines.get(1, &line, 0.8, 0.75), Some(&first));
        assert_eq!(kept(&outlines), 1);
        // Another band makes another.
        let larger = outlines.get(1, &line, 1.5, 0.75).cloned().unwrap();
        assert_eq!(larger.band, 2.);
        // A changed stroke under the same id makes another.
        let moved = stroke(&[p(0., 0.), p(50., 20.), p(100., 0.)], 4.);
        assert_ne!(outlines.get(1, &moved, 1.5, 0.75), Some(&larger));
        assert_eq!(kept(&outlines), 1);
    }

    #[test]
    fn an_outline_not_asked_for_in_two_rounds_is_let_go() {
        let line = stroke(&[p(0., 0.), p(100., 0.)], 4.);
        let other = stroke(&[p(0., 50.), p(100., 50.)], 4.);
        let mut outlines = Outlines::default();
        outlines.get(1, &line, 1., 0.75);
        outlines.get(2, &other, 1., 0.75);
        outlines.turn();
        // Asked for in this round: kept.
        outlines.get(1, &line, 1., 0.75);
        assert_eq!(kept(&outlines), 2);
        outlines.turn();
        // Item 2 was not asked for in the last two rounds.
        assert_eq!(kept(&outlines), 1);
        outlines.turn();
        outlines.turn();
        assert_eq!(kept(&outlines), 0);
    }
}
