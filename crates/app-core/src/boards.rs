//! Whiteboards: strokes and texts on an endless board, as data.
//!
//! A [`Board`] is a list of items in drawing order (later ones on top). It
//! knows nothing of a screen: the size of a text is the caller's to give
//! (`Measure`), since only a view can measure text. [`History`] is a board
//! with undo and redo. The file is JSON in the workspace
//! ([`Workspace::read_board`](crate::Workspace::read_board)).

mod file;
mod geometry;
mod history;
mod resize;
mod shapes;

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

pub use file::{BOARD_VERSION, board_file, board_text_file};
pub use geometry::{Area, Pos};
pub use history::{History, MAX_UNDO_STEPS};
pub use shapes::{CARD_SIZE, Card, Figure, Line, Picture};

use file::{id_of, round};
use geometry::{distance_to_segment, segment_distance};
use shapes::in_oval;

/// The folder boards are saved in, relative to the workspace root. Every
/// `*.json` file in it is a board, named by its file name, with the text
/// beside it in the `*.md` file of the same name.
pub const BOARDS_DIR: &str = "boards";
/// The board a folder opens with first, when it has it.
pub const DEFAULT_BOARD: &str = "storyboard";
/// Its file, and the text beside it.
pub const STORYBOARD_FILE: &str = "boards/storyboard.json";
pub const STORYBOARD_TEXT_FILE: &str = "boards/storyboard.md";

/// Items stay within this distance of the board's origin on both axes, so
/// one decimal fits in an `f32`.
const MAX_COORD: f32 = 1_000_000.;
/// The range of a stroke's width and a text's size.
const MIN_EXTENT: f32 = 0.1;
const MAX_EXTENT: f32 = 1000.;
/// The largest id that any JSON reader takes as it is (2^53 - 1).
const MAX_ID: u64 = 9_007_199_254_740_991;

/// Fields of the file this version does not know, as the text they were.
type Extra = BTreeMap<String, Box<str>>;

/// The size of a text on the board, as the view draws it.
pub type Measure<'a> = &'a dyn Fn(&Item, &Text) -> (f32, f32);

/// What an item is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Color {
    /// The theme's text colour: dark on a light theme, light on a dark one.
    Ink,
    /// The same on every theme: 0xRRGGBB.
    Fixed(u32),
}

impl Color {
    /// Reads `ink` or `#RRGGBB`.
    fn parse(name: &str) -> Option<Color> {
        if name == "ink" {
            return Some(Color::Ink);
        }
        let hex = name.strip_prefix('#')?;
        // `from_str_radix` also takes a sign.
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().map(Color::Fixed)
    }

    fn name(self) -> String {
        match self {
            Color::Ink => "ink".to_owned(),
            Color::Fixed(rgb) => format!("#{:06X}", rgb & 0xFF_FFFF),
        }
    }
}

/// A line drawn by hand; one point is a dot.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    points: Vec<Pos>,
    color: Color,
    width: f32,
    area: Area,
}

impl Stroke {
    /// A stroke through `points`, rounded to what the file keeps. `None`
    /// without a point, or with a number that is not finite.
    pub fn new(points: Vec<Pos>, color: Color, width: f32) -> Option<Stroke> {
        let finite = points.iter().all(|p| p.x.is_finite() && p.y.is_finite());
        if !finite || !width.is_finite() {
            return None;
        }
        let mut points: Vec<Pos> = points.into_iter().map(settled).collect();
        points.dedup();
        let width = round(width.clamp(MIN_EXTENT, MAX_EXTENT));
        let first = *points.first()?;
        let area = points
            .iter()
            .fold(Area::between(first, first), |area, p| {
                area.union(&Area::between(*p, *p))
            })
            .grown(width / 2.);
        Some(Stroke {
            points,
            color,
            width,
            area,
        })
    }

    pub fn points(&self) -> &[Pos] {
        &self.points
    }

    pub fn color(&self) -> Color {
        self.color
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// What it covers, its width included.
    pub fn area(&self) -> Area {
        self.area
    }

    /// Its segments; a dot has one without a length.
    fn segments(&self) -> impl Iterator<Item = (Pos, Pos)> {
        let dot = match self.points[..] {
            [only] => Some((only, only)),
            _ => None,
        };
        dot.into_iter()
            .chain(self.points.windows(2).map(|pair| (pair[0], pair[1])))
    }
}

/// A text on the board.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// Its top left corner.
    pub at: Pos,
    /// May hold line breaks (`\n`).
    pub text: String,
    pub size: f32,
    pub color: Color,
}

impl Text {
    /// A text, its numbers rounded to what the file keeps.
    pub fn new(at: Pos, text: impl Into<String>, size: f32, color: Color) -> Text {
        Text {
            at: settled(at),
            text: text.into(),
            size: round(size.clamp(MIN_EXTENT, MAX_EXTENT)),
            color,
        }
    }
}

/// A place as the file keeps it: one decimal, within the board's limit.
fn settled(p: Pos) -> Pos {
    Pos::new(
        round(p.x.clamp(-MAX_COORD, MAX_COORD)),
        round(p.y.clamp(-MAX_COORD, MAX_COORD)),
    )
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Stroke(Stroke),
    Text(Text),
    Rect(Figure),
    Ellipse(Figure),
    Line(Line),
    /// A line with a head at its `to` end.
    Arrow(Line),
    Image(Picture),
    Card(Card),
}

/// How an item is found: the lines it is drawn with, how far either side
/// of them it reaches, and an inside that counts as well.
struct Body {
    lines: Vec<(Pos, Pos)>,
    reach: f32,
    inside: Inside,
}

enum Inside {
    Nothing,
    Box(Area),
    /// The ellipse that fills this area.
    Oval(Area),
}

impl Body {
    fn solid(area: Area) -> Body {
        Body {
            lines: Vec::new(),
            reach: 0.,
            inside: Inside::Box(area),
        }
    }
}

/// One thing on a board. Items do not change: a change makes a new one, so
/// the states of a [`History`] can share them.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Unique in its board, and never given to another item of it.
    pub id: u64,
    pub shape: Shape,
    extra: Extra,
}

impl Item {
    /// What the item covers on the board.
    pub fn area(&self, measure: Measure) -> Area {
        match &self.shape {
            Shape::Stroke(stroke) => stroke.area,
            Shape::Text(text) => Area::at(text.at, measure(self, text)),
            Shape::Rect(figure) | Shape::Ellipse(figure) => figure.frame().grown(figure.width / 2.),
            Shape::Line(line) => Area::between(line.from, line.to).grown(line.width / 2.),
            Shape::Arrow(line) => line
                .head()
                .into_iter()
                .flatten()
                .fold(Area::between(line.from, line.to), |area, p| area.union(&Area::between(p, p)))
                .grown(line.width / 2.),
            Shape::Image(picture) => picture.frame(),
            Shape::Card(card) => card.frame(),
        }
    }

    /// How the item is found (see [`Body`]).
    fn body(&self, measure: Measure) -> Body {
        let lined = |lines: Vec<(Pos, Pos)>, width: f32, inside| Body {
            lines,
            reach: width / 2.,
            inside,
        };
        match &self.shape {
            Shape::Stroke(stroke) => lined(stroke.segments().collect(), stroke.width, Inside::Nothing),
            Shape::Rect(figure) => {
                let inside = if figure.fill { Inside::Box(figure.frame()) } else { Inside::Nothing };
                lined(figure.edges().to_vec(), figure.width, inside)
            }
            Shape::Ellipse(figure) => {
                let inside = if figure.fill { Inside::Oval(figure.frame()) } else { Inside::Nothing };
                lined(figure.oval(), figure.width, inside)
            }
            Shape::Line(line) => lined(vec![(line.from, line.to)], line.width, Inside::Nothing),
            Shape::Arrow(line) => {
                let mut lines = vec![(line.from, line.to)];
                if let Some([left, right]) = line.head() {
                    lines.extend([(left, line.to), (line.to, right)]);
                }
                lined(lines, line.width, Inside::Nothing)
            }
            Shape::Text(_) | Shape::Image(_) | Shape::Card(_) => Body::solid(self.area(measure)),
        }
    }

    /// Whether the item is at `at`, or within `tolerance` of it: a line
    /// near where it is drawn, a text, an image or a card inside its box,
    /// a filled rectangle or ellipse inside it too.
    pub fn is_at(&self, at: Pos, tolerance: f32, measure: Measure) -> bool {
        self.is_along(at, at, tolerance, measure)
    }

    /// Whether the item has a part in `area`.
    pub fn is_in(&self, area: &Area, measure: Measure) -> bool {
        if !self.area(measure).touches(area) {
            return false;
        }
        let body = self.body(measure);
        // The line's width as room around the area.
        let wide = area.grown(body.reach);
        body.lines.iter().any(|(a, b)| wide.touches_segment(*a, *b))
            || match body.inside {
                Inside::Nothing => false,
                Inside::Box(inside) => inside.touches(area),
                // Crossing it is found by its outline: here, all of the area
                // is inside it.
                Inside::Oval(inside) => in_oval(&inside, area.min),
            }
    }

    /// Whether the segment from `a` to `b` comes within `tolerance` of the
    /// item.
    pub fn is_along(&self, a: Pos, b: Pos, tolerance: f32, measure: Measure) -> bool {
        // The cheap look first: most items are far away.
        if !self.area(measure).grown(tolerance).touches(&Area::between(a, b)) {
            return false;
        }
        let body = self.body(measure);
        let reach = body.reach + tolerance;
        body.lines.iter().any(|(from, to)| {
            let apart = if a == b {
                distance_to_segment(a, *from, *to)
            } else {
                segment_distance(a, b, *from, *to)
            };
            apart <= reach
        }) || match body.inside {
            Inside::Nothing => false,
            Inside::Box(inside) => inside.grown(tolerance).touches_segment(a, b),
            Inside::Oval(inside) => in_oval(&inside, a),
        }
    }

    /// The item moved; its numbers stay the ones the file keeps.
    fn moved(&self, dx: f32, dy: f32) -> Item {
        let at = |p: Pos| settled(p.moved(dx, dy));
        let shape = match &self.shape {
            Shape::Stroke(stroke) => {
                let points = stroke.points.iter().map(|p| p.moved(dx, dy)).collect();
                Stroke::new(points, stroke.color, stroke.width).map(Shape::Stroke)
            }
            Shape::Text(text) => Some(Shape::Text(Text {
                at: at(text.at),
                ..text.clone()
            })),
            Shape::Rect(figure) => Some(Shape::Rect(Figure {
                at: at(figure.at),
                ..figure.clone()
            })),
            Shape::Ellipse(figure) => Some(Shape::Ellipse(Figure {
                at: at(figure.at),
                ..figure.clone()
            })),
            Shape::Line(line) => Some(Shape::Line(Line {
                from: at(line.from),
                to: at(line.to),
                ..line.clone()
            })),
            Shape::Arrow(line) => Some(Shape::Arrow(Line {
                from: at(line.from),
                to: at(line.to),
                ..line.clone()
            })),
            Shape::Image(picture) => Some(Shape::Image(Picture {
                at: at(picture.at),
                ..picture.clone()
            })),
            Shape::Card(card) => Some(Shape::Card(Card {
                at: at(card.at),
                ..card.clone()
            })),
        };
        Item {
            id: self.id,
            shape: shape.unwrap_or_else(|| self.shape.clone()),
            extra: self.extra.clone(),
        }
    }

    /// The box a resize takes the item by: the places it is drawn
    /// through, without the width of its lines.
    pub fn frame(&self, measure: Measure) -> Area {
        match &self.shape {
            Shape::Text(_) => self.area(measure),
            Shape::Card(card) => card.frame(),
            _ => self.corners(),
        }
    }

    /// The places that decide how far the item can move.
    fn corners(&self) -> Area {
        match &self.shape {
            Shape::Stroke(stroke) => stroke.area.grown(-stroke.width / 2.),
            Shape::Text(Text { at, .. }) | Shape::Card(Card { at, .. }) => Area::between(*at, *at),
            Shape::Rect(figure) | Shape::Ellipse(figure) => figure.frame(),
            Shape::Line(line) | Shape::Arrow(line) => Area::between(line.from, line.to),
            Shape::Image(picture) => picture.frame(),
        }
    }
}

/// A place in the drawing order: an item, or what this version does not
/// understand, kept as the text it was in the file.
#[derive(Debug, Clone, PartialEq)]
enum Slot {
    Item(Arc<Item>),
    Kept(Arc<str>),
}

impl Slot {
    fn item(&self) -> Option<&Arc<Item>> {
        match self {
            Slot::Item(item) => Some(item),
            Slot::Kept(_) => None,
        }
    }

    fn id(&self) -> Option<u64> {
        self.item().map(|item| item.id)
    }
}

/// Items in drawing order. Cheap to clone: clones share the items.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    slots: Vec<Slot>,
    /// The next id to give out; above every id in use.
    next_id: u64,
    extra: Extra,
    read_only: bool,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            slots: Vec::new(),
            next_id: 1,
            extra: Extra::new(),
            read_only: false,
        }
    }
}

impl Board {
    /// From a newer version of the app: shown, never written.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// The items, bottom to top.
    pub fn items(&self) -> impl DoubleEndedIterator<Item = &Arc<Item>> {
        self.slots.iter().filter_map(Slot::item)
    }

    pub fn item(&self, id: u64) -> Option<&Arc<Item>> {
        self.items().find(|item| item.id == id)
    }

    /// Whether there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.items().next().is_none()
    }

    /// Whether there is nothing to save, kept parts included.
    fn is_blank(&self) -> bool {
        self.slots.is_empty() && self.extra.is_empty()
    }

    /// Every id in use, those of kept parts included.
    fn claimed_ids(&self) -> impl Iterator<Item = u64> {
        self.slots.iter().filter_map(|slot| match slot {
            Slot::Item(item) => Some(item.id),
            Slot::Kept(raw) => id_of(raw),
        })
    }

    /// Puts a shape on top and returns its id.
    pub fn add(&mut self, shape: Shape) -> u64 {
        let mut taken = HashSet::new();
        if self.next_id > MAX_ID {
            taken = self.claimed_ids().collect();
        }
        let id = self.fresh_id(&mut taken);
        self.slots.push(Slot::Item(Arc::new(Item {
            id,
            shape,
            extra: Extra::new(),
        })));
        id
    }

    /// The next id; `taken` gets it too. Past the last id (a file that
    /// claims it) the smallest free one is used.
    fn fresh_id(&mut self, taken: &mut HashSet<u64>) -> u64 {
        let id = match self.next_id <= MAX_ID {
            true => {
                self.next_id += 1;
                self.next_id - 1
            }
            false => (1..).find(|id| !taken.contains(id)).unwrap_or(MAX_ID),
        };
        taken.insert(id);
        id
    }

    /// Puts copies of `shapes` on top, in their order, moved together by
    /// `(dx, dy)` (no further than the board goes), and returns their ids.
    pub fn paste(&mut self, shapes: &[Shape], dx: f32, dy: f32) -> Vec<u64> {
        let ids: Vec<u64> = shapes.iter().map(|shape| self.add(shape.clone())).collect();
        self.move_by(&ids.iter().copied().collect(), dx, dy);
        ids
    }

    /// Removes the items with these ids.
    pub fn remove(&mut self, ids: &HashSet<u64>) {
        self.slots
            .retain(|slot| slot.id().is_none_or(|id| !ids.contains(&id)));
    }

    /// Moves the items with these ids by `(dx, dy)`, together and no
    /// further than the board goes.
    pub fn move_by(&mut self, ids: &HashSet<u64>, dx: f32, dy: f32) {
        let mut moving = self.items().filter(|item| ids.contains(&item.id));
        let Some(first) = moving.next() else {
            return;
        };
        let all = moving.fold(first.corners(), |all, item| all.union(&item.corners()));
        let within = |by: f32, min: f32, max: f32| {
            let by = round(by);
            by.min(MAX_COORD - max).max(-MAX_COORD - min)
        };
        let dx = within(dx, all.min.x, all.max.x);
        let dy = within(dy, all.min.y, all.max.y);
        // Also what a drag that went nowhere does.
        if !dx.is_finite() || !dy.is_finite() || (dx == 0. && dy == 0.) {
            return;
        }
        for slot in &mut self.slots {
            if let Slot::Item(item) = slot
                && ids.contains(&item.id)
            {
                *item = Arc::new(item.moved(dx, dy));
            }
        }
    }

    /// Changes what a text says. False when there is no text with this id.
    pub fn set_text(&mut self, id: u64, to: &str) -> bool {
        for slot in &mut self.slots {
            let Slot::Item(item) = slot else { continue };
            let Shape::Text(text) = &item.shape else {
                continue;
            };
            if item.id != id {
                continue;
            }
            if text.text != to {
                let text = Text {
                    text: to.to_owned(),
                    ..text.clone()
                };
                *item = Arc::new(Item {
                    id,
                    shape: Shape::Text(text),
                    extra: item.extra.clone(),
                });
            }
            return true;
        }
        false
    }

    /// Resizes the items with these ids together: each place of them goes
    /// where it is in `to` as it was in `from` (see [`Item::scaled`]).
    pub fn scale(&mut self, ids: &HashSet<u64>, from: &Area, to: &Area) {
        for slot in &mut self.slots {
            if let Slot::Item(item) = slot
                && ids.contains(&item.id)
            {
                let scaled = item.scaled(from, to);
                // An item that stays the same stays the very one: no step.
                if scaled != **item {
                    *item = Arc::new(scaled);
                }
            }
        }
    }

    /// Puts the ends of a line or an arrow elsewhere. False when there is
    /// no line or arrow with this id.
    pub fn set_ends(&mut self, id: u64, from: Pos, to: Pos) -> bool {
        for slot in &mut self.slots {
            let Slot::Item(item) = slot else { continue };
            if item.id != id {
                continue;
            }
            let Some(moved) = item.with_ends(from, to) else {
                return false;
            };
            if moved != **item {
                *item = Arc::new(moved);
            }
            return true;
        }
        false
    }

    /// What all items cover together; `None` without items.
    pub fn area(&self, measure: Measure) -> Option<Area> {
        self.items()
            .map(|item| item.area(measure))
            .reduce(|all, area| all.union(&area))
    }

    /// The topmost item at `at` (see [`Item::is_at`]).
    pub fn hit(&self, at: Pos, tolerance: f32, measure: Measure) -> Option<&Arc<Item>> {
        self.items()
            .rev()
            .find(|item| item.is_at(at, tolerance, measure))
    }

    /// The items with a part in `area`, bottom to top.
    pub fn touching(&self, area: &Area, measure: Measure) -> Vec<u64> {
        self.items()
            .filter(|item| item.is_in(area, measure))
            .map(|item| item.id)
            .collect()
    }

    /// The items the segment from `a` to `b` comes within `tolerance` of,
    /// bottom to top.
    pub fn along(&self, a: Pos, b: Pos, tolerance: f32, measure: Measure) -> Vec<u64> {
        self.items()
            .filter(|item| item.is_along(a, b, tolerance, measure))
            .map(|item| item.id)
            .collect()
    }
}

/// The points of a stroke while it is drawn, thinned: a point closer than
/// `step` to the last one is dropped, so files stay small. The place the
/// pen leaves is always the stroke's end.
#[derive(Debug, Clone, PartialEq)]
pub struct Trail {
    points: Vec<Pos>,
    end: Pos,
    step: f32,
}

impl Trail {
    pub fn start(at: Pos, step: f32) -> Trail {
        Trail {
            points: vec![at],
            end: at,
            step,
        }
    }

    /// The pen is at `at` now.
    pub fn push(&mut self, at: Pos) {
        self.end = at;
        if self
            .points
            .last()
            .is_none_or(|last| last.distance(at) >= self.step)
        {
            self.points.push(at);
        }
    }

    /// The points so far, up to where the pen is.
    pub fn points(&self) -> impl Iterator<Item = Pos> {
        let end = Some(self.end).filter(|end| self.points.last() != Some(end));
        self.points.iter().copied().chain(end)
    }
}

#[cfg(test)]
mod tests;
