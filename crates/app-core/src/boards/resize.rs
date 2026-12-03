//! Resizing items: every place of an item taken from one box to another.

use super::geometry::{Area, Pos};
use super::{Card, Figure, Item, Line, MAX_EXTENT, MIN_EXTENT, Picture, Shape, Stroke, Text, round, settled};

/// Takes places in `from` to the same places in `to`. An axis on which
/// `from` has no extent only moves.
fn carrier(from: &Area, to: &Area) -> (impl Fn(Pos) -> Pos, (Option<f32>, Option<f32>)) {
    let factor = |was: f32, now: f32| (was > 0.).then(|| now / was);
    let (sx, sy) = (factor(from.width(), to.width()), factor(from.height(), to.height()));
    let (from, to) = (*from, *to);
    let carry = move |p: Pos| {
        Pos::new(
            to.min.x + (p.x - from.min.x) * sx.unwrap_or(1.),
            to.min.y + (p.y - from.min.y) * sy.unwrap_or(1.),
        )
    };
    (carry, (sx, sy))
}

impl Item {
    /// The item resized with the box `from` becoming `to`: its places go
    /// along, the width of its lines stays. A text changes its size (by
    /// the mean of the two factors), not its wording; a card only moves.
    pub fn scaled(&self, from: &Area, to: &Area) -> Item {
        let (carry, (sx, sy)) = carrier(from, to);
        let shape = match &self.shape {
            Shape::Stroke(stroke) => {
                let points = stroke.points().iter().map(|p| carry(*p)).collect();
                Stroke::new(points, stroke.color(), stroke.width()).map(Shape::Stroke)
            }
            Shape::Text(text) => {
                let factor = match (sx, sy) {
                    (Some(x), Some(y)) => (x * y).sqrt(),
                    (Some(one), None) | (None, Some(one)) => one,
                    (None, None) => 1.,
                };
                let size = text.size * factor;
                size.is_finite().then(|| {
                    Shape::Text(Text {
                        at: settled(carry(text.at)),
                        size: round(size.clamp(MIN_EXTENT, MAX_EXTENT)),
                        ..text.clone()
                    })
                })
            }
            Shape::Rect(figure) | Shape::Ellipse(figure) => {
                let frame = figure.frame();
                let scaled = Figure::new(carry(frame.min), carry(frame.max), figure.color, figure.width, figure.fill);
                scaled.map(|figure| match self.shape {
                    Shape::Rect(_) => Shape::Rect(figure),
                    _ => Shape::Ellipse(figure),
                })
            }
            Shape::Line(line) | Shape::Arrow(line) => self.with_ends(carry(line.from), carry(line.to)).map(|item| item.shape),
            Shape::Image(picture) => {
                let frame = picture.frame();
                let (min, max) = (carry(frame.min), carry(frame.max));
                Picture::new(&picture.path, min, (max.x - min.x, max.y - min.y)).map(Shape::Image)
            }
            Shape::Card(card) => Card::new(&card.path, carry(card.at)).map(Shape::Card),
        };
        Item {
            id: self.id,
            shape: shape.unwrap_or_else(|| self.shape.clone()),
            extra: self.extra.clone(),
        }
    }

    /// A line or an arrow with its ends at these places; `None` for an
    /// item of another kind, or a place that is not finite.
    pub fn with_ends(&self, from: Pos, to: Pos) -> Option<Item> {
        let (Shape::Line(line) | Shape::Arrow(line)) = &self.shape else {
            return None;
        };
        let moved = Line::new(from, to, line.color, line.width)?;
        let shape = match self.shape {
            Shape::Line(_) => Shape::Line(moved),
            _ => Shape::Arrow(moved),
        };
        Some(Item {
            id: self.id,
            shape,
            extra: self.extra.clone(),
        })
    }
}
