//! The items other than strokes and texts: rectangles and ellipses,
//! straight lines and arrows, and those that show a file of the folder,
//! images and note cards. Pure.

use super::file::round;
use super::geometry::{Area, Pos};
use super::{Color, MAX_COORD, MAX_EXTENT, MIN_EXTENT, settled};
use crate::path::RelPath;

/// How big a note card is on the board.
pub const CARD_SIZE: (f32, f32) = (240., 136.);

/// Segments an ellipse's outline is followed by when it is looked for.
const ELLIPSE_STEPS: usize = 64;
/// An arrow's head: how long it is at least, how much longer per unit of
/// width, and how far each side opens from the line.
const HEAD_BASE: f32 = 8.;
const HEAD_PER_WIDTH: f32 = 3.;
const HEAD_ANGLE: f32 = 28. * std::f32::consts::PI / 180.;

/// A width as the file keeps it.
fn width_of(width: f32) -> f32 {
    round(width.clamp(MIN_EXTENT, MAX_EXTENT))
}

/// A box as the file keeps it: its top left corner and its size, the far
/// corner on the board too.
fn settled_box(a: Pos, b: Pos) -> (Pos, (f32, f32)) {
    let area = Area::between(settled(a), settled(b));
    (area.min, (round(area.width()), round(area.height())))
}

fn finite(points: &[Pos], width: f32) -> bool {
    width.is_finite() && points.iter().all(|p| p.x.is_finite() && p.y.is_finite())
}

/// `path` when it is a place inside the folder written the one way the
/// file keeps it (`/` between names, nothing to tidy).
pub(super) fn clean_path(path: &str) -> Option<String> {
    let rel = RelPath::new(path).ok()?;
    (!rel.is_root() && rel.as_str() == path).then(|| path.to_owned())
}

/// A rectangle or an ellipse: the outline of a box, its inside filled with
/// its colour or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    /// The box's top left corner and its size; the outline is centred on
    /// its edges.
    pub at: Pos,
    pub size: (f32, f32),
    pub color: Color,
    pub width: f32,
    pub fill: bool,
}

impl Figure {
    /// The figure between two opposite corners, in any order, its numbers
    /// as the file keeps them. `None` with a number that is not finite.
    pub fn new(a: Pos, b: Pos, color: Color, width: f32, fill: bool) -> Option<Figure> {
        if !finite(&[a, b], width) {
            return None;
        }
        let (at, size) = settled_box(a, b);
        Some(Figure {
            at,
            size,
            color,
            width: width_of(width),
            fill,
        })
    }

    /// The box, without the outline's width.
    pub fn frame(&self) -> Area {
        Area::at(self.at, self.size)
    }

    /// The four edges, clockwise from the top.
    pub(super) fn edges(&self) -> [(Pos, Pos); 4] {
        let Area { min, max } = self.frame();
        let (top_right, bottom_left) = (Pos::new(max.x, min.y), Pos::new(min.x, max.y));
        [(min, top_right), (top_right, max), (max, bottom_left), (bottom_left, min)]
    }

    /// The outline of the ellipse in this box, as segments.
    pub(super) fn oval(&self) -> Vec<(Pos, Pos)> {
        let area = self.frame();
        let center = area.center();
        let (rx, ry) = (area.width() / 2., area.height() / 2.);
        let point = |step: usize| {
            let angle = step as f32 / ELLIPSE_STEPS as f32 * std::f32::consts::TAU;
            Pos::new(center.x + rx * angle.cos(), center.y + ry * angle.sin())
        };
        (0..ELLIPSE_STEPS).map(|step| (point(step), point(step + 1))).collect()
    }
}

/// Whether `p` is inside the ellipse that fills `area`, or on it.
pub(super) fn in_oval(area: &Area, p: Pos) -> bool {
    let center = area.center();
    let (rx, ry) = (area.width() / 2., area.height() / 2.);
    if rx <= 0. || ry <= 0. {
        return false;
    }
    let (x, y) = ((p.x - center.x) / rx, (p.y - center.y) / ry);
    x * x + y * y <= 1.
}

/// A straight line from one place to another; an arrow has its head at
/// `to`.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub from: Pos,
    pub to: Pos,
    pub color: Color,
    pub width: f32,
}

impl Line {
    /// A line, its numbers as the file keeps them. `None` with a number
    /// that is not finite.
    pub fn new(from: Pos, to: Pos, color: Color, width: f32) -> Option<Line> {
        finite(&[from, to], width).then(|| Line {
            from: settled(from),
            to: settled(to),
            color,
            width: width_of(width),
        })
    }

    pub fn length(&self) -> f32 {
        self.from.distance(self.to)
    }

    /// The two ends of an arrow's head, either side of its tip. `None` for
    /// a line without a length.
    pub fn head(&self) -> Option<[Pos; 2]> {
        let length = self.length();
        if length == 0. {
            return None;
        }
        let size = (HEAD_BASE + self.width * HEAD_PER_WIDTH).min(length / 2.);
        // Back along the line from the tip, turned either way.
        let (bx, by) = ((self.from.x - self.to.x) / length, (self.from.y - self.to.y) / length);
        let (sin, cos) = HEAD_ANGLE.sin_cos();
        let side = |turn: f32| {
            let (x, y) = (bx * cos - by * sin * turn, bx * sin * turn + by * cos);
            self.to.moved(x * size, y * size)
        };
        Some([side(1.), side(-1.)])
    }
}

/// An image file of the folder, shown in a box. The file is only read.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Inside the folder, `/` between names.
    pub path: String,
    pub at: Pos,
    pub size: (f32, f32),
}

impl Picture {
    /// The image at `path` with its top left corner at `at`. `None` when
    /// the path is not a clean one inside the folder, or the box has no
    /// width or height.
    pub fn new(path: &str, at: Pos, (width, height): (f32, f32)) -> Option<Picture> {
        if !finite(&[at, Pos::new(width, height)], 1.) {
            return None;
        }
        let (at, size) = settled_box(at, at.moved(width, height));
        (size.0 > 0. && size.1 > 0.).then_some(Picture {
            path: clean_path(path)?,
            at,
            size,
        })
    }

    pub fn frame(&self) -> Area {
        Area::at(self.at, self.size)
    }
}

/// A note of the folder as a card: its title and first lines. A double
/// click opens it.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// Inside the folder, `/` between names.
    pub path: String,
    /// Its top left corner; the size is [`CARD_SIZE`].
    pub at: Pos,
}

impl Card {
    /// `None` when the path is not a clean one inside the folder.
    pub fn new(path: &str, at: Pos) -> Option<Card> {
        if !finite(&[at], 1.) {
            return None;
        }
        Some(Card {
            path: clean_path(path)?,
            at: settled(at),
        })
    }

    pub fn frame(&self) -> Area {
        Area::at(self.at, CARD_SIZE)
    }
}

/// The far corner of a box read from a file, within the board.
pub(super) fn fits(at: Pos, (width, height): (f32, f32)) -> bool {
    width >= 0. && height >= 0. && at.x + width <= MAX_COORD && at.y + height <= MAX_COORD
}
