//! Points, areas and distances in board units. Pure.

/// A place on the board: board units, x to the right, y down.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pos {
    pub x: f32,
    pub y: f32,
}

impl Pos {
    pub fn new(x: f32, y: f32) -> Self {
        Pos { x, y }
    }

    pub fn distance(self, other: Pos) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    /// This place moved by `(dx, dy)`.
    pub fn moved(self, dx: f32, dy: f32) -> Pos {
        Pos::new(self.x + dx, self.y + dy)
    }
}

/// An upright rectangle on the board. `min` is its top left corner and
/// `max` its bottom right one; it may have no width or height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub min: Pos,
    pub max: Pos,
}

impl Area {
    /// The area between two opposite corners, in any order.
    pub fn between(a: Pos, b: Pos) -> Self {
        Area {
            min: Pos::new(a.x.min(b.x), a.y.min(b.y)),
            max: Pos::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    /// The area with its top left corner at `at`.
    pub fn at(at: Pos, (width, height): (f32, f32)) -> Self {
        Area::between(at, at.moved(width, height))
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn center(&self) -> Pos {
        Pos::new(
            (self.min.x + self.max.x) / 2.,
            (self.min.y + self.max.y) / 2.,
        )
    }

    /// The smallest area that holds both.
    pub fn union(&self, other: &Area) -> Area {
        Area {
            min: Pos::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            max: Pos::new(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        }
    }

    /// Bigger by `by` on every side.
    pub fn grown(&self, by: f32) -> Area {
        Area {
            min: self.min.moved(-by, -by),
            max: self.max.moved(by, by),
        }
    }

    /// This area moved by `(dx, dy)`.
    pub fn moved(&self, dx: f32, dy: f32) -> Area {
        Area {
            min: self.min.moved(dx, dy),
            max: self.max.moved(dx, dy),
        }
    }

    /// Whether `p` is inside or on the edge.
    pub fn contains(&self, p: Pos) -> bool {
        (self.min.x..=self.max.x).contains(&p.x) && (self.min.y..=self.max.y).contains(&p.y)
    }

    /// Whether the two overlap or share an edge.
    pub fn touches(&self, other: &Area) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }

    /// Whether the segment from `a` to `b` has a point in this area.
    pub fn touches_segment(&self, a: Pos, b: Pos) -> bool {
        // The part of the segment (0 to 1) inside both slabs.
        let (mut from, mut to) = (0f32, 1f32);
        for (start, end, min, max) in [
            (a.x, b.x, self.min.x, self.max.x),
            (a.y, b.y, self.min.y, self.max.y),
        ] {
            let step = end - start;
            if step == 0. {
                if start < min || start > max {
                    return false;
                }
            } else {
                let (t1, t2) = ((min - start) / step, (max - start) / step);
                from = from.max(t1.min(t2));
                to = to.min(t1.max(t2));
            }
        }
        from <= to
    }
}

/// How far `p` is from the segment from `a` to `b` (which may be a point).
pub(super) fn distance_to_segment(p: Pos, a: Pos, b: Pos) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_squared = dx * dx + dy * dy;
    if length_squared == 0. {
        return p.distance(a);
    }
    let along = ((p.x - a.x) * dx + (p.y - a.y) * dy) / length_squared;
    let along = along.clamp(0., 1.);
    p.distance(a.moved(dx * along, dy * along))
}

/// How far apart the segments `a`-`b` and `c`-`d` come: 0 where they cross.
pub(super) fn segment_distance(a: Pos, b: Pos, c: Pos, d: Pos) -> f32 {
    if segments_cross(a, b, c, d) {
        return 0.;
    }
    // Apart, the nearest pair has an end of one of them.
    distance_to_segment(a, c, d)
        .min(distance_to_segment(b, c, d))
        .min(distance_to_segment(c, a, b))
        .min(distance_to_segment(d, a, b))
}

/// Whether the segments cross at an inner point of both. Segments that only
/// touch are found by `segment_distance` through their ends.
fn segments_cross(a: Pos, b: Pos, c: Pos, d: Pos) -> bool {
    let side = |p: Pos, q: Pos, r: Pos| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.
}
