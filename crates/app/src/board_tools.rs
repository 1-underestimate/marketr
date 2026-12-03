//! What a press, a drag and a release on a board do with each tool. A
//! gesture changes nothing on the board while it goes on; its release says
//! what it did (an `Act`), so one gesture is one step to undo.
//!
//! Pure, tested without a window. Places are in board units; distances that
//! are about the hand (how far a drag is, how near a click has to be) are in
//! screen pixels and follow the zoom.

use std::collections::HashSet;

use app_core::boards::{Area, Board, Color, Figure, Line, Measure, Pos, Shape, Stroke, Trail};

use crate::ui;

/// Pixels the pointer moves before a press on an item becomes a drag.
const DRAG_START: f32 = 3.;
/// Pixels beside an item that still count as on it, for a click.
const CLICK_REACH: f32 = 5.;
/// Pixels around the pointer that the eraser clears.
const ERASER_REACH: f32 = 6.;
/// Pixels between the points of a stroke.
const PEN_STEP: f32 = 2.;
/// Pixels a shape is long at least: a drag shorter than this makes none.
const SHAPE_MIN: f32 = 4.;
/// Pixels from a handle's middle that still take it.
const HANDLE_REACH: f32 = 7.;
/// Pixels a resized box keeps at least on a side that is dragged.
const RESIZE_LEAST: f32 = 4.;
/// Pixels a box spans at least for the middles of its edges across that
/// span to have handles: on a thinner one they would sit on the items.
const HANDLE_ROOM: f32 = 16.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pen,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Text,
    Eraser,
}

impl Tool {
    pub const ALL: [Tool; 8] = [
        Tool::Select,
        Tool::Pen,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Line,
        Tool::Arrow,
        Tool::Text,
        Tool::Eraser,
    ];

    /// Its name with its key, for the tooltip.
    pub fn tip(self) -> &'static str {
        match self {
            Tool::Select => "Select (V)",
            Tool::Pen => "Pen (P)",
            Tool::Rect => "Rectangle (R)",
            Tool::Ellipse => "Ellipse (O)",
            Tool::Line => "Line (L)",
            Tool::Arrow => "Arrow (A)",
            Tool::Text => "Text (T)",
            Tool::Eraser => "Eraser (E)",
        }
    }

    /// Path of its icon in the bundled Lucide set.
    pub fn icon_path(self) -> &'static str {
        match self {
            Tool::Select => "icons/mouse-pointer-2.svg",
            Tool::Pen => "icons/pencil.svg",
            Tool::Rect => "icons/square.svg",
            Tool::Ellipse => "icons/circle.svg",
            Tool::Line => "icons/slash.svg",
            Tool::Arrow => "icons/move-up-right.svg",
            Tool::Text => "icons/type.svg",
            Tool::Eraser => "icons/eraser.svg",
        }
    }
}

/// Where the pointer is and how the board is seen there.
#[derive(Clone, Copy)]
pub struct Pointer<'a> {
    pub at: Pos,
    pub zoom: f32,
    /// Shift is held: the selection grows, a shape keeps its proportions.
    pub shift: bool,
    pub board: &'a Board,
    pub measure: Measure<'a>,
}

/// What a finished gesture asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Nothing,
    Add(Shape),
    Move(HashSet<u64>, f32, f32),
    /// Resize these items from the first box to the second.
    Scale(HashSet<u64>, Area, Area),
    /// Put the ends of this line or arrow here.
    Ends(u64, Pos, Pos),
    Remove(HashSet<u64>),
    /// Edit the text with this id, or open the note of this card.
    Edit(u64),
    /// Start a new text at this place.
    Write(Pos),
}

#[derive(Clone, Debug, PartialEq)]
enum Gesture {
    Idle,
    /// A press on an item; a drag moves the selection.
    Hold {
        id: u64,
        from: Pos,
        by: (f32, f32),
        dragging: bool,
        /// Shift was held.
        adds: bool,
        /// It was the second press of a double click.
        double: bool,
    },
    /// A rectangle drawn on the empty board.
    Band {
        from: Pos,
        to: Pos,
        /// What was selected before and stays so.
        kept: HashSet<u64>,
    },
    Draw(Trail),
    /// A handle of the selection's box held: from where, to where now.
    Resize {
        handle: (i8, i8),
        frame: Area,
        from: Pos,
        to: Pos,
        shift: bool,
        /// The proportions stay whatever Shift does (a text or an image).
        keep: bool,
        /// The least a dragged side keeps, in board units.
        least: f32,
    },
    /// An end of a line or an arrow held.
    Ends {
        id: u64,
        /// Which end: true for `to`.
        to_end: bool,
        ends: (Pos, Pos),
        from: Pos,
        to: Pos,
        shift: bool,
    },
    /// A drag with a shape tool, from where it began to where it is.
    Shape {
        tool: Tool,
        from: Pos,
        to: Pos,
        shift: bool,
    },
    /// A press with the text tool.
    Place {
        at: Pos,
        on: Option<u64>,
    },
    Erase {
        last: Pos,
        gone: HashSet<u64>,
    },
}

/// The tool in hand, what it draws with, and what is selected.
#[derive(Clone, Debug)]
pub struct Hand {
    pub tool: Tool,
    pub color: Color,
    /// Width of a stroke or an outline.
    pub width: f32,
    /// Whether new rectangles and ellipses are filled.
    pub fill: bool,
    pub selection: HashSet<u64>,
    gesture: Gesture,
}

impl Hand {
    pub fn new(tool: Tool, color: Color, width: f32) -> Self {
        Self {
            tool,
            color,
            width,
            fill: false,
            selection: HashSet::new(),
            gesture: Gesture::Idle,
        }
    }

    /// Takes another tool; a gesture that was going on is dropped.
    pub fn take(&mut self, tool: Tool) {
        self.tool = tool;
        self.gesture = Gesture::Idle;
        if tool != Tool::Select {
            self.selection.clear();
        }
    }

    pub fn is_busy(&self) -> bool {
        self.gesture != Gesture::Idle
    }

    /// Forgets selected items that are no longer on the board.
    pub fn keep_existing(&mut self, board: &Board) {
        if !self.selection.is_empty() {
            let there: HashSet<u64> = board.items().map(|item| item.id).collect();
            self.selection.retain(|id| there.contains(id));
        }
    }

    /// The main button went down. `clicks` is 2 for the second press of a
    /// double click.
    pub fn press(&mut self, pointer: Pointer, clicks: usize) {
        let Pointer { at, zoom, shift, board, measure } = pointer;
        let hit = || board.hit(at, CLICK_REACH / zoom, measure);
        let held = match self.tool {
            Tool::Select => handles(board, &self.selection, measure, zoom).and_then(|handles| {
                let handle = handles.at(at, zoom)?;
                Some(match handle {
                    Handle::Box(x, y) => Gesture::Resize {
                        handle: (x, y),
                        frame: handles.frame,
                        from: at,
                        to: at,
                        shift,
                        keep: handles.keep,
                        least: RESIZE_LEAST / zoom,
                    },
                    Handle::End { id, to_end, ends } => Gesture::Ends {
                        id,
                        to_end,
                        ends,
                        from: at,
                        to: at,
                        shift,
                    },
                })
            }),
            _ => None,
        };
        if let Some(held) = held {
            self.gesture = held;
            return;
        }
        self.gesture = match self.tool {
            Tool::Select => match hit() {
                Some(item) => {
                    if !self.selection.contains(&item.id) {
                        if !shift {
                            self.selection.clear();
                        }
                        self.selection.insert(item.id);
                    }
                    Gesture::Hold {
                        id: item.id,
                        from: at,
                        by: (0., 0.),
                        dragging: false,
                        adds: shift,
                        // A text is edited, a card's note opened.
                        double: clicks == 2 && matches!(item.shape, Shape::Text(_) | Shape::Card(_)),
                    }
                }
                None => {
                    if !shift {
                        self.selection.clear();
                    }
                    Gesture::Band {
                        from: at,
                        to: at,
                        kept: self.selection.clone(),
                    }
                }
            },
            Tool::Pen => Gesture::Draw(Trail::start(at, PEN_STEP / zoom)),
            Tool::Rect | Tool::Ellipse | Tool::Line | Tool::Arrow => Gesture::Shape {
                tool: self.tool,
                from: at,
                to: at,
                shift,
            },
            Tool::Text => Gesture::Place {
                at,
                // A click on a text edits that one.
                on: hit()
                    .filter(|item| matches!(item.shape, Shape::Text(_)))
                    .map(|item| item.id),
            },
            Tool::Eraser => Gesture::Erase {
                last: at,
                gone: HashSet::new(),
            },
        };
        // A press alone already erases.
        self.drag(pointer);
    }

    /// The pointer moved with the button down. True when something shows
    /// differently.
    pub fn drag(&mut self, pointer: Pointer) -> bool {
        let Pointer { at, zoom, shift, board, measure } = pointer;
        match &mut self.gesture {
            Gesture::Idle | Gesture::Place { .. } => false,
            Gesture::Hold { from, by, dragging, .. } => {
                if !*dragging && from.distance(at) * zoom < DRAG_START {
                    return false;
                }
                *dragging = true;
                *by = (at.x - from.x, at.y - from.y);
                true
            }
            Gesture::Band { from, to, kept } => {
                *to = at;
                let area = Area::between(*from, at);
                self.selection.clone_from(kept);
                // A press without a drag picks nothing: it hit nothing.
                if *from != at {
                    self.selection.extend(board.touching(&area, measure));
                }
                true
            }
            Gesture::Draw(trail) => {
                trail.push(at);
                true
            }
            Gesture::Shape { to, shift: held, .. }
            | Gesture::Resize { to, shift: held, .. }
            | Gesture::Ends { to, shift: held, .. } => {
                *to = at;
                *held = shift;
                true
            }
            Gesture::Erase { last, gone } => {
                let before = gone.len();
                gone.extend(board.along(*last, at, ERASER_REACH / zoom, measure));
                *last = at;
                gone.len() != before
            }
        }
    }

    /// The button went up: what the gesture did. `zoom` decides whether a
    /// shape was drawn big enough to be one.
    pub fn release(&mut self, zoom: f32) -> Act {
        match std::mem::replace(&mut self.gesture, Gesture::Idle) {
            Gesture::Idle | Gesture::Band { .. } => Act::Nothing,
            Gesture::Hold { by, dragging: true, .. } => {
                Act::Move(self.selection.clone(), by.0, by.1)
            }
            Gesture::Hold { id, double: true, .. } => Act::Edit(id),
            Gesture::Hold { id, adds, .. } => {
                // A click on one of several picks just that one.
                if !adds {
                    self.selection = HashSet::from([id]);
                }
                Act::Nothing
            }
            Gesture::Draw(trail) => {
                match Stroke::new(trail.points().collect(), self.color, self.width) {
                    Some(stroke) => Act::Add(Shape::Stroke(stroke)),
                    None => Act::Nothing,
                }
            }
            gesture @ (Gesture::Resize { .. } | Gesture::Ends { .. }) => match transform_of(&gesture) {
                Some(Transform::Scale(from, to)) if from != to => Act::Scale(self.selection.clone(), from, to),
                Some(Transform::Ends(id, from, to)) => Act::Ends(id, from, to),
                _ => Act::Nothing,
            },
            Gesture::Shape { tool, from, to, shift } => match self.shaped(tool, from, to, shift, zoom) {
                Some(shape) => Act::Add(shape),
                None => Act::Nothing,
            },
            Gesture::Place { on: Some(id), .. } => Act::Edit(id),
            Gesture::Place { at, on: None } => Act::Write(at),
            Gesture::Erase { gone, .. } if gone.is_empty() => Act::Nothing,
            Gesture::Erase { gone, .. } => Act::Remove(gone),
        }
    }

    /// The stroke or the shape being drawn, as it would be added; a shape
    /// shows from its first pixel on.
    pub fn drawing(&self) -> Option<Shape> {
        match &self.gesture {
            Gesture::Draw(trail) => {
                Stroke::new(trail.points().collect(), self.color, self.width).map(Shape::Stroke)
            }
            Gesture::Shape { tool, from, to, shift } => self.shaped(*tool, *from, *to, *shift, f32::INFINITY),
            _ => None,
        }
    }

    /// What a shape tool draws from `from` to `to`; `None` when it is too
    /// small at `zoom` to be one. Shift makes a box square and turns a line
    /// to a step of 45 degrees.
    fn shaped(&self, tool: Tool, from: Pos, to: Pos, shift: bool, zoom: f32) -> Option<Shape> {
        match tool {
            Tool::Rect | Tool::Ellipse => {
                let to = if shift { squared(from, to) } else { to };
                let area = Area::between(from, to);
                if area.width().max(area.height()) * zoom < SHAPE_MIN {
                    return None;
                }
                let figure = Figure::new(from, to, self.color, self.width, self.fill)?;
                Some(if tool == Tool::Rect { Shape::Rect(figure) } else { Shape::Ellipse(figure) })
            }
            Tool::Line | Tool::Arrow => {
                let to = if shift { snapped(from, to) } else { to };
                if from.distance(to) * zoom < SHAPE_MIN {
                    return None;
                }
                let line = Line::new(from, to, self.color, self.width)?;
                Some(if tool == Tool::Line { Shape::Line(line) } else { Shape::Arrow(line) })
            }
            _ => None,
        }
    }

    /// What the selection looks like while it is moved, resized or has an
    /// end dragged; `None` while it is at rest.
    pub fn transform(&self) -> Option<Transform> {
        match &self.gesture {
            Gesture::Hold { by, dragging: true, .. } => Some(Transform::Move(by.0, by.1)),
            gesture => transform_of(gesture),
        }
    }

    /// The rectangle being drawn, once it is one.
    pub fn band(&self) -> Option<Area> {
        match &self.gesture {
            Gesture::Band { from, to, .. } if from != to => Some(Area::between(*from, *to)),
            _ => None,
        }
    }

    /// The items the eraser has passed over.
    pub fn erased(&self) -> Option<&HashSet<u64>> {
        match &self.gesture {
            Gesture::Erase { gone, .. } => Some(gone),
            _ => None,
        }
    }
}

/// How the selection is changed by a gesture that holds a handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    Move(f32, f32),
    /// From the first box to the second.
    Scale(Area, Area),
    /// The line or arrow with this id, with its ends here.
    Ends(u64, Pos, Pos),
}

fn transform_of(gesture: &Gesture) -> Option<Transform> {
    match *gesture {
        Gesture::Resize { handle, frame, from, to, shift, keep, least } => {
            let by = (to.x - from.x, to.y - from.y);
            Some(Transform::Scale(frame, resized(frame, handle, by, keep || shift, least)))
        }
        Gesture::Ends { id, to_end, ends: (start, end), from, to, shift } => {
            let (held, other) = if to_end { (end, start) } else { (start, end) };
            let mut now = held.moved(to.x - from.x, to.y - from.y);
            if shift {
                now = snapped(other, now);
            }
            if now == held {
                return None;
            }
            Some(if to_end { Transform::Ends(id, start, now) } else { Transform::Ends(id, now, end) })
        }
        _ => None,
    }
}

/// A handle of the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    /// A corner or the middle of an edge of the selection's box: -1, 0 or
    /// 1 across (left, middle, right) and down (top, middle, bottom).
    Box(i8, i8),
    /// An end of a line or an arrow, the only item selected.
    End { id: u64, to_end: bool, ends: (Pos, Pos) },
}

/// The handles of a selection.
#[derive(Clone, Debug, PartialEq)]
pub struct Handles {
    /// The box of the selected items, as a resize takes it.
    pub frame: Area,
    /// Whether the box keeps its proportions: it holds a text or an image.
    /// Then only its corners have handles.
    pub keep: bool,
    /// Each handle and its middle on the board.
    pub grips: Vec<(Handle, Pos)>,
}

impl Handles {
    /// The handle at `at`, if one is within reach.
    pub fn at(&self, at: Pos, zoom: f32) -> Option<Handle> {
        self.grips
            .iter()
            .map(|(handle, place)| (handle, place.distance(at) * zoom))
            .filter(|(_, apart)| *apart <= HANDLE_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(handle, _)| *handle)
    }
}

/// The handles the selected items have at `zoom`: the ends of a line or an
/// arrow alone, else the corners (and the middles of the edges, unless the
/// proportions are kept) of their common box, just outside their outlines.
/// None for nothing selected, or only note cards, which keep their size.
pub fn handles(board: &Board, selection: &HashSet<u64>, measure: Measure, zoom: f32) -> Option<Handles> {
    if selection.is_empty() {
        return None;
    }
    let items: Vec<_> = board.items().filter(|item| selection.contains(&item.id)).collect();
    if items.iter().all(|item| matches!(item.shape, Shape::Card(_))) {
        return None;
    }
    let frame = items
        .iter()
        .map(|item| item.frame(measure))
        .reduce(|all, frame| all.union(&frame))?;
    if let [item] = items[..]
        && let Shape::Line(line) | Shape::Arrow(line) = &item.shape
    {
        let ends = (line.from, line.to);
        let end = |to_end| Handle::End { id: item.id, to_end, ends };
        return Some(Handles {
            frame,
            keep: false,
            grips: vec![(end(false), line.from), (end(true), line.to)],
        });
    }
    let keep = items
        .iter()
        .any(|item| matches!(item.shape, Shape::Text(_) | Shape::Image(_)));
    let around = frame.grown(ui::BOARD_OUTLINE_GAP / zoom);
    let place = |side: i8, min: f32, max: f32| match side {
        -1 => min,
        0 => (min + max) / 2.,
        _ => max,
    };
    let mut grips = Vec::new();
    for y in [-1i8, 0, 1] {
        for x in [-1i8, 0, 1] {
            let corner = x != 0 && y != 0;
            // The middle of a side is moved across the box's other span.
            let thin = (x == 0 && frame.height() * zoom < HANDLE_ROOM)
                || (y == 0 && frame.width() * zoom < HANDLE_ROOM);
            if (x, y) == (0, 0) || (!corner && (keep || thin)) {
                continue;
            }
            let at = Pos::new(place(x, around.min.x, around.max.x), place(y, around.min.y, around.max.y));
            grips.push((Handle::Box(x, y), at));
        }
    }
    Some(Handles { frame, keep, grips })
}

/// The box `frame` becomes when its handle at `side` (see
/// [`Handle::Box`]) is dragged by `by`: the opposite side stays, and the
/// box never turns inside out (a dragged side keeps `least` at least).
/// `keep`: the proportions stay, from the corner or around the middle.
pub fn resized(frame: Area, side: (i8, i8), by: (f32, f32), keep: bool, least: f32) -> Area {
    let (width, height) = (frame.width(), frame.height());
    let pulled = |extent: f32, side: i8, by: f32| match side {
        0 => extent,
        // A side already shorter than `least` is not made longer by it.
        _ => (extent + by * f32::from(side)).max(least.min(extent)),
    };
    let (mut new_width, mut new_height) = (pulled(width, side.0, by.0), pulled(height, side.1, by.1));
    if keep {
        let factor = |now: f32, was: f32| (was > 0.).then(|| now / was);
        let scale = match (side, factor(new_width, width), factor(new_height, height)) {
            ((0, _), _, Some(down)) => Some(down),
            ((_, 0), Some(across), _) => Some(across),
            // The axis that moved more decides.
            (_, Some(across), Some(down)) => Some(if (across - 1.).abs() >= (down - 1.).abs() { across } else { down }),
            (_, across, down) => across.or(down),
        };
        let longer = width.max(height);
        if let Some(scale) = scale.filter(|scale| scale.is_finite())
            && longer > 0.
        {
            let scale = scale.max(least / longer);
            (new_width, new_height) = (width * scale, height * scale);
        }
    }
    let place = |min: f32, max: f32, side: i8, extent: f32| match side {
        _ if side == 0 && extent == max - min => (min, max),
        1 => (min, min + extent),
        -1 => (max - extent, max),
        _ => {
            let middle = (min + max) / 2.;
            (middle - extent / 2., middle + extent / 2.)
        }
    };
    let (left, right) = place(frame.min.x, frame.max.x, side.0, new_width);
    let (top, bottom) = place(frame.min.y, frame.max.y, side.1, new_height);
    Area {
        min: Pos::new(left, top),
        max: Pos::new(right, bottom),
    }
}

/// Pixels a duplicate or a paste lands down and right of what it copies.
pub const COPY_OFFSET: f32 = 16.;
/// Pixels an arrow key moves the selection, and with Shift.
pub const NUDGE: f32 = 1.;
pub const NUDGE_FAR: f32 = 10.;

/// How far pasted copies are moved from where they were copied (`copied`,
/// their box): a step down and right per paste while that place is in
/// view (`visible`), else into the middle of the view.
pub fn paste_offset(copied: &Area, visible: &Area, pastes: u32, zoom: f32) -> (f32, f32) {
    if copied.touches(visible) {
        let step = COPY_OFFSET / zoom * pastes as f32;
        return (step, step);
    }
    let (from, to) = (copied.center(), visible.center());
    (to.x - from.x, to.y - from.y)
}

/// The far corner of a square from `from`, on the side of `to`, as big as
/// the larger of the two distances.
pub fn squared(from: Pos, to: Pos) -> Pos {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let side = dx.abs().max(dy.abs());
    Pos::new(from.x + side.copysign(dx), from.y + side.copysign(dy))
}

/// `to` turned around `from` to the nearest step of 45 degrees, as far
/// away as it was.
pub fn snapped(from: Pos, to: Pos) -> Pos {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    let length = dx.hypot(dy);
    Pos::new(from.x + length * angle.cos(), from.y + length * angle.sin())
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_core::boards::{Item, Text};

    fn p(x: f32, y: f32) -> Pos {
        Pos::new(x, y)
    }

    fn measure(_: &Item, _: &Text) -> (f32, f32) {
        (100., 20.)
    }

    /// 1: a line across the top. 2: a text at (0, 100). 3: a dot far right.
    fn board() -> Board {
        let mut board = Board::default();
        let line = |points: &[Pos]| Shape::Stroke(Stroke::new(points.to_vec(), Color::Ink, 2.).unwrap());
        board.add(line(&[p(0., 0.), p(100., 0.)]));
        board.add(Shape::Text(Text::new(p(0., 100.), "x", 16., Color::Ink)));
        board.add(line(&[p(500., 0.)]));
        board
    }

    fn hand(tool: Tool) -> Hand {
        Hand::new(tool, Color::Fixed(0x123456), 4.)
    }

    fn on<'a>(board: &'a Board, x: f32, y: f32) -> Pointer<'a> {
        Pointer {
            at: p(x, y),
            zoom: 1.,
            shift: false,
            board,
            measure: &measure,
        }
    }

    fn shifted<'a>(board: &'a Board, x: f32, y: f32) -> Pointer<'a> {
        Pointer { shift: true, ..on(board, x, y) }
    }

    fn click(hand: &mut Hand, board: &Board, x: f32, y: f32, shift: bool) -> Act {
        hand.press(Pointer { shift, ..on(board, x, y) }, 1);
        hand.release(1.)
    }

    fn selected(hand: &Hand) -> Vec<u64> {
        let mut ids: Vec<u64> = hand.selection.iter().copied().collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn clicks_pick_items_and_shift_adds() {
        let board = board();
        let mut hand = hand(Tool::Select);
        assert_eq!(click(&mut hand, &board, 50., 3., false), Act::Nothing);
        assert_eq!(selected(&hand), [1]);
        click(&mut hand, &board, 50., 110., false);
        assert_eq!(selected(&hand), [2]);
        click(&mut hand, &board, 50., 0., true);
        assert_eq!(selected(&hand), [1, 2]);
        // One of several, without Shift: just that one.
        click(&mut hand, &board, 50., 0., false);
        assert_eq!(selected(&hand), [1]);
        // The empty board drops the selection, unless Shift is held.
        click(&mut hand, &board, 300., 300., true);
        assert_eq!(selected(&hand), [1]);
        click(&mut hand, &board, 300., 300., false);
        assert!(hand.selection.is_empty() && !hand.is_busy());
    }

    #[test]
    fn a_drag_on_an_item_moves_the_selection_as_one_act() {
        let board = board();
        let mut hand = hand(Tool::Select);
        click(&mut hand, &board, 50., 0., false);
        hand.press(shifted(&board, 50., 110.), 1);
        // The hand shakes: not a drag yet.
        assert!(!hand.drag(on(&board, 51., 111.)));
        assert_eq!(hand.transform(), None);
        assert!(hand.drag(on(&board, 60., 130.)));
        assert!(hand.drag(on(&board, 70., 105.)));
        assert_eq!(hand.transform(), Some(Transform::Move(20., -5.)));
        assert_eq!(hand.release(1.), Act::Move(HashSet::from([1, 2]), 20., -5.));
        assert_eq!(selected(&hand), [1, 2]);
        assert_eq!(hand.transform(), None);

        // A drag that starts on an item that was not selected takes it.
        hand.press(on(&board, 500., 0.), 1);
        hand.drag(on(&board, 510., 0.));
        assert_eq!(hand.release(1.), Act::Move(HashSet::from([3]), 10., 0.));
    }

    #[test]
    fn the_hand_reaches_further_when_zoomed_out() {
        let board = board();
        let mut far = Pointer { zoom: 0.1, ..on(&board, 50., 40.) };
        let mut hand = hand(Tool::Select);
        hand.press(far, 1);
        assert_eq!(selected(&hand), [1]);
        // 20 units are 2 pixels: not a drag.
        far.at = p(70., 40.);
        assert!(!hand.drag(far));
    }

    #[test]
    fn a_rectangle_picks_what_it_touches() {
        let board = board();
        let mut hand = hand(Tool::Select);
        hand.press(on(&board, -20., 130.), 1);
        assert_eq!(hand.band(), None);
        hand.drag(on(&board, 20., -20.));
        assert_eq!(hand.band(), Some(Area::between(p(-20., -20.), p(20., 130.))));
        assert_eq!(selected(&hand), [1, 2]);
        // It shrinks again.
        hand.drag(on(&board, 20., 90.));
        assert_eq!(selected(&hand), [2]);
        assert_eq!(hand.release(1.), Act::Nothing);
        assert_eq!(selected(&hand), [2]);
        // With Shift, more.
        hand.press(shifted(&board, 400., -50.), 1);
        hand.drag(on(&board, 600., 50.));
        hand.release(1.);
        assert_eq!(selected(&hand), [2, 3]);
    }

    #[test]
    fn the_pen_draws_a_stroke_and_a_click_leaves_a_dot() {
        let board = board();
        let mut hand = hand(Tool::Pen);
        hand.press(on(&board, 0., 0.), 1);
        for x in 1..=10 {
            assert!(hand.drag(on(&board, x as f32, 0.)));
        }
        let drawing = hand.drawing().unwrap();
        let Act::Add(Shape::Stroke(stroke)) = hand.release(1.) else { panic!() };
        assert_eq!(drawing, Shape::Stroke(stroke.clone()));
        assert_eq!(stroke.points().len(), 6);
        assert_eq!((stroke.color(), stroke.width()), (Color::Fixed(0x123456), 4.));
        assert_eq!(hand.drawing(), None);

        let Act::Add(Shape::Stroke(dot)) = click(&mut hand, &board, 7., 8., false) else { panic!() };
        assert_eq!(dot.points(), [p(7., 8.)]);
    }

    #[test]
    fn the_text_tool_writes_or_edits_and_so_does_a_double_click() {
        let board = board();
        let mut hand = hand(Tool::Text);
        assert_eq!(click(&mut hand, &board, 300., 300., false), Act::Write(p(300., 300.)));
        assert_eq!(click(&mut hand, &board, 50., 110., false), Act::Edit(2));
        // A stroke is no text: a new one starts over it.
        assert_eq!(click(&mut hand, &board, 50., 0., false), Act::Write(p(50., 0.)));

        hand.take(Tool::Select);
        for (x, y, act) in [(50., 110., Act::Edit(2)), (50., 0., Act::Nothing), (300., 300., Act::Nothing)] {
            click(&mut hand, &board, x, y, false);
            hand.press(on(&board, x, y), 2);
            assert_eq!(hand.release(1.), act);
        }
        // A card is opened the same way.
        let mut cards = board.clone();
        cards.add(Shape::Card(app_core::boards::Card::new("n.md", p(0., 300.)).unwrap()));
        click(&mut hand, &cards, 10., 310., false);
        hand.press(on(&cards, 10., 310.), 2);
        assert_eq!(hand.release(1.), Act::Edit(4));
        // Pressed twice and dragged, it moves.
        hand.press(on(&board, 50., 110.), 2);
        hand.drag(on(&board, 80., 110.));
        assert_eq!(hand.release(1.), Act::Move(HashSet::from([2]), 30., 0.));
    }

    #[test]
    fn the_eraser_takes_whole_items_in_one_act() {
        let board = board();
        let mut hand = hand(Tool::Eraser);
        // A press alone, beside the line.
        hand.press(on(&board, 50., 6.), 1);
        assert_eq!(hand.erased(), Some(&HashSet::from([1])));
        // A fast drag takes what it jumps over.
        assert!(hand.drag(on(&board, 50., 300.)));
        assert!(!hand.drag(on(&board, 60., 320.)));
        assert_eq!(hand.release(1.), Act::Remove(HashSet::from([1, 2])));
        assert_eq!(hand.erased(), None);
        assert_eq!(click(&mut hand, &board, 300., 300., false), Act::Nothing);
    }

    fn draw(hand: &mut Hand, board: &Board, from: (f32, f32), to: (f32, f32), shift: bool, zoom: f32) -> Act {
        let at = |(x, y): (f32, f32)| Pointer { shift, zoom, ..on(board, x, y) };
        hand.press(at(from), 1);
        hand.drag(at(((from.0 + to.0) / 2., (from.1 + to.1) / 2.)));
        hand.drag(at(to));
        hand.release(zoom)
    }

    #[test]
    fn shape_tools_draw_in_the_colour_width_and_fill_in_hand() {
        let board = board();
        let mut hand = hand(Tool::Rect);
        hand.fill = true;
        // Drawn from any corner; what shows while dragging is what is added.
        hand.press(on(&board, 100., 80.), 1);
        hand.drag(on(&board, 40., 20.));
        let shown = hand.drawing();
        let Act::Add(Shape::Rect(rect)) = hand.release(1.) else { panic!() };
        assert_eq!(shown, Some(Shape::Rect(rect.clone())));
        assert_eq!((rect.at, rect.size), (p(40., 20.), (60., 60.)));
        assert_eq!((rect.color, rect.width, rect.fill), (Color::Fixed(0x123456), 4., true));

        hand.take(Tool::Ellipse);
        assert!(matches!(draw(&mut hand, &board, (0., 0.), (30., 10.), false, 1.), Act::Add(Shape::Ellipse(_))));
        hand.take(Tool::Line);
        let Act::Add(Shape::Line(line)) = draw(&mut hand, &board, (0., 0.), (30., 10.), false, 1.) else { panic!() };
        assert_eq!((line.from, line.to, line.width), (p(0., 0.), p(30., 10.), 4.));
        hand.take(Tool::Arrow);
        let Act::Add(Shape::Arrow(arrow)) = draw(&mut hand, &board, (5., 5.), (5., 50.), false, 1.) else { panic!() };
        assert_eq!(arrow.to, p(5., 50.));
        // The tool stays in hand for the next one.
        assert_eq!(hand.tool, Tool::Arrow);
        assert_eq!(hand.drawing(), None);
    }

    #[test]
    fn a_drag_too_small_makes_no_shape() {
        let board = board();
        for tool in [Tool::Rect, Tool::Ellipse, Tool::Line, Tool::Arrow] {
            let mut hand = hand(tool);
            assert_eq!(click(&mut hand, &board, 300., 300., false), Act::Nothing, "{tool:?}");
            assert_eq!(draw(&mut hand, &board, (0., 0.), (2., 3.), false, 1.), Act::Nothing, "{tool:?}");
            // Four pixels make one, whatever the zoom.
            assert!(matches!(draw(&mut hand, &board, (0., 0.), (4., 0.), false, 1.), Act::Add(_)), "{tool:?}");
            assert_eq!(draw(&mut hand, &board, (0., 0.), (30., 0.), false, 0.1), Act::Nothing, "{tool:?}");
            assert!(matches!(draw(&mut hand, &board, (0., 0.), (2., 0.), false, 2.), Act::Add(_)), "{tool:?}");
        }
    }

    #[test]
    fn shift_keeps_boxes_square_and_lines_at_45_degrees() {
        assert_eq!(squared(p(10., 10.), p(40., 20.)), p(40., 40.));
        assert_eq!(squared(p(10., 10.), p(0., 50.)), p(-30., 50.));
        assert_eq!(squared(p(0., 0.), p(-5., -9.)), p(-9., -9.));
        let near = |a: Pos, b: Pos| a.distance(b) < 0.001;
        assert!(near(snapped(p(0., 0.), p(100., 10.)), p(100.498_76, 0.)));
        assert!(near(snapped(p(0., 0.), p(30., 40.)), p(35.355_34, 35.355_34)));
        assert!(near(snapped(p(0., 0.), p(-3., 50.)), p(0., 50.089_92)));
        assert!(near(snapped(p(5., 5.), p(-95., 6.)), p(-95.005, 5.)));

        let board = board();
        let mut hand = hand(Tool::Ellipse);
        let Act::Add(Shape::Ellipse(round)) = draw(&mut hand, &board, (0., 0.), (50., 20.), true, 1.) else { panic!() };
        assert_eq!(round.size, (50., 50.));
        hand.take(Tool::Line);
        let Act::Add(Shape::Line(line)) = draw(&mut hand, &board, (0., 0.), (50., 3.), true, 1.) else { panic!() };
        assert_eq!(line.to.y, 0.);
        // Let go of Shift before the end: the last move decides.
        hand.press(shifted(&board, 0., 0.), 1);
        hand.drag(on(&board, 50., 3.));
        let Act::Add(Shape::Line(free)) = hand.release(1.) else { panic!() };
        assert_eq!(free.to, p(50., 3.));
    }

    fn shapes(shapes: Vec<Shape>) -> Board {
        let mut board = Board::default();
        for shape in shapes {
            board.add(shape);
        }
        board
    }

    fn rect(a: (f32, f32), b: (f32, f32)) -> Shape {
        Shape::Rect(Figure::new(p(a.0, a.1), p(b.0, b.1), Color::Ink, 2., false).unwrap())
    }

    fn grips(handles: &Handles) -> Vec<(i8, i8)> {
        handles
            .grips
            .iter()
            .filter_map(|(handle, _)| match handle {
                Handle::Box(x, y) => Some((*x, *y)),
                Handle::End { .. } => None,
            })
            .collect()
    }

    #[test]
    fn a_box_has_eight_handles_unless_its_proportions_stay() {
        let board = shapes(vec![
            rect((0., 0.), (100., 50.)),
            Shape::Text(Text::new(p(200., 0.), "x", 16., Color::Ink)),
            Shape::Line(Line::new(p(0., 100.), p(50., 150.), Color::Ink, 2.).unwrap()),
            Shape::Card(app_core::boards::Card::new("n.md", p(500., 0.)).unwrap()),
        ]);
        let of = |ids: &[u64]| handles(&board, &ids.iter().copied().collect(), &measure, 1.);
        let one = of(&[1]).unwrap();
        assert_eq!(one.frame, Area::between(p(0., 0.), p(100., 50.)));
        assert_eq!(grips(&one).len(), 8);
        assert!(!one.keep);
        // Just outside the outline, which is around the frame.
        let gap = ui::BOARD_OUTLINE_GAP;
        assert!(one.grips.contains(&(Handle::Box(1, 1), p(100. + gap, 50. + gap))));
        assert!(one.grips.contains(&(Handle::Box(0, -1), p(50., -gap))));
        // A text keeps its proportions: corners only.
        let text = of(&[2]).unwrap();
        assert!(text.keep && grips(&text).len() == 4);
        assert_eq!(text.frame, Area::between(p(200., 0.), p(300., 20.)));
        // A line alone has its two ends.
        let line = of(&[3]).unwrap();
        assert_eq!(line.grips.len(), 2);
        assert!(matches!(line.grips[1], (Handle::End { id: 3, to_end: true, .. }, at) if at == p(50., 150.)));
        // Several share one box; with a text in it, it keeps proportions.
        let all = of(&[1, 2, 3, 4]).unwrap();
        assert!(all.keep && grips(&all).len() == 4);
        assert_eq!(all.frame, Area::between(p(0., 0.), p(500. + app_core::boards::CARD_SIZE.0, 150.)));
        // A thin box has no handles in the middle of its long sides.
        let flat = of(&[3]).map(|_| ());
        assert!(flat.is_some());
        let thin = shapes(vec![rect((0., 0.), (100., 10.))]);
        let thin = handles(&thin, &HashSet::from([1]), &measure, 1.).unwrap();
        assert_eq!(grips(&thin), [(-1, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (1, 1)]);
        // Nothing, or cards alone, have none.
        assert_eq!(of(&[]), None);
        assert_eq!(of(&[4]), None);
        assert_eq!(of(&[99]), None);
    }

    #[test]
    fn resizing_follows_the_handle_and_never_turns_the_box_inside_out() {
        let frame = Area::between(p(0., 0.), p(100., 50.));
        let at = |a: (f32, f32), b: (f32, f32)| Area::between(p(a.0, a.1), p(b.0, b.1));
        // A corner: the opposite one stays.
        assert_eq!(resized(frame, (1, 1), (20., 10.), false, 1.), at((0., 0.), (120., 60.)));
        assert_eq!(resized(frame, (-1, -1), (20., 10.), false, 1.), at((20., 10.), (100., 50.)));
        // An edge moves one side only.
        assert_eq!(resized(frame, (1, 0), (-30., 99.), false, 1.), at((0., 0.), (70., 50.)));
        assert_eq!(resized(frame, (0, 1), (99., 25.), false, 1.), frame.union(&at((0., 0.), (100., 75.))));
        // Past the other side: it stops at the least size.
        assert_eq!(resized(frame, (1, 0), (-500., 0.), false, 4.), at((0., 0.), (4., 50.)));
        assert_eq!(resized(frame, (-1, -1), (500., 500.), false, 4.), at((96., 46.), (100., 50.)));
        // Kept proportions: the axis that moved more decides.
        assert_eq!(resized(frame, (1, 1), (100., 5.), true, 1.), at((0., 0.), (200., 100.)));
        assert_eq!(resized(frame, (1, 1), (10., 50.), true, 1.), at((0., 0.), (200., 100.)));
        assert_eq!(resized(frame, (-1, 1), (50., 0.), true, 1.), at((50., 0.), (100., 25.)));
        // From an edge, around the middle of the other axis.
        assert_eq!(resized(frame, (1, 0), (100., 0.), true, 1.), at((0., -25.), (200., 75.)));
        // Shrunk to nothing, the longer side keeps the least.
        assert_eq!(resized(frame, (1, 1), (-500., -500.), true, 10.), at((0., 0.), (10., 5.)));
        // A flat box keeps its proportions as well as it can, and is not
        // made higher by a handle that did not move.
        let flat = at((0., 0.), (100., 0.));
        assert_eq!(resized(flat, (1, 1), (100., 0.), true, 1.), at((0., 0.), (200., 0.)));
        assert_eq!(resized(flat, (1, 1), (0., 0.), false, 4.), flat);
        assert_eq!(resized(flat, (1, 1), (0., -9.), false, 4.), flat);
        // Not moved, not changed.
        assert_eq!(resized(frame, (0, -1), (0., 0.), true, 1.), frame);
    }

    #[test]
    fn a_handle_held_resizes_the_selection_as_one_act() {
        let board = shapes(vec![rect((0., 0.), (100., 50.)), rect((200., 0.), (300., 50.))]);
        let mut hand = hand(Tool::Select);
        hand.selection = HashSet::from([1, 2]);
        // The bottom right corner of both, a little outside them.
        let corner = (300. + ui::BOARD_OUTLINE_GAP, 50. + ui::BOARD_OUTLINE_GAP);
        hand.press(on(&board, corner.0 + 2., corner.1 - 2.), 1);
        assert!(hand.drag(on(&board, corner.0 + 102., corner.1 + 48.)));
        let wanted = Area::between(p(0., 0.), p(400., 100.));
        let start = Area::between(p(0., 0.), p(300., 50.));
        assert_eq!(hand.transform(), Some(Transform::Scale(start, wanted)));
        // Shift, pressed on the way, keeps the proportions.
        hand.drag(shifted(&board, corner.0 + 102., corner.1 + 48.));
        assert_eq!(hand.transform(), Some(Transform::Scale(start, Area::between(p(0., 0.), p(600., 100.)))));
        hand.drag(on(&board, corner.0 + 102., corner.1 + 48.));
        assert_eq!(hand.release(1.), Act::Scale(HashSet::from([1, 2]), start, wanted));
        // The selection stays, and a press that let go at once is nothing.
        assert_eq!(selected(&hand), [1, 2]);
        hand.press(on(&board, corner.0, corner.1), 1);
        assert_eq!(hand.release(1.), Act::Nothing);
        assert_eq!(selected(&hand), [1, 2]);
        // Zoomed out, the handle is as far from the items on the screen,
        // so further away on the board; held, it changes nothing yet.
        hand.press(Pointer { zoom: 0.5, ..on(&board, 300. + 8., 50. + 8.) }, 1);
        assert_eq!(hand.transform(), Some(Transform::Scale(start, start)));
        assert_eq!(hand.release(0.5), Act::Nothing);
        hand.press(Pointer { zoom: 0.5, ..on(&board, 320., 70.) }, 1);
        assert_eq!(hand.transform(), None);
    }

    #[test]
    fn the_end_of_a_line_is_dragged_alone_and_shift_turns_it() {
        let line = Line::new(p(0., 0.), p(100., 0.), Color::Ink, 2.).unwrap();
        let board = shapes(vec![Shape::Arrow(line)]);
        let mut hand = hand(Tool::Select);
        hand.selection = HashSet::from([1]);
        hand.press(on(&board, 101., 1.), 1);
        hand.drag(on(&board, 51., 31.));
        assert_eq!(hand.transform(), Some(Transform::Ends(1, p(0., 0.), p(50., 30.))));
        hand.drag(shifted(&board, 51., 31.));
        let Some(Transform::Ends(_, _, to)) = hand.transform() else { panic!() };
        assert!((to.x - to.y).abs() < 0.01);
        assert_eq!(hand.release(1.), Act::Ends(1, p(0., 0.), to));
        // The other end, from its own place.
        hand.press(on(&board, 0., 0.), 1);
        hand.drag(on(&board, 0., -20.));
        assert_eq!(hand.release(1.), Act::Ends(1, p(0., -20.), p(100., 0.)));
        // Pressed in the middle of the line, it moves as a whole.
        hand.press(on(&board, 50., 0.), 1);
        hand.drag(on(&board, 50., 10.));
        assert_eq!(hand.release(1.), Act::Move(HashSet::from([1]), 0., 10.));
    }

    #[test]
    fn copies_are_pasted_a_step_aside_or_into_view() {
        let copied = Area::between(p(0., 0.), p(100., 50.));
        let near = Area::between(p(-200., -200.), p(400., 300.));
        assert_eq!(paste_offset(&copied, &near, 1, 1.), (16., 16.));
        assert_eq!(paste_offset(&copied, &near, 3, 2.), (24., 24.));
        // Out of view: into its middle.
        let far = Area::between(p(1000., 1000.), p(1400., 1300.));
        assert_eq!(paste_offset(&copied, &far, 1, 1.), (1150., 1125.));
    }

    #[test]
    fn another_tool_drops_the_gesture_and_the_selection() {
        let mut board = board();
        let mut hand = hand(Tool::Select);
        click(&mut hand, &board, 50., 0., false);
        hand.take(Tool::Pen);
        assert!(hand.selection.is_empty());
        hand.press(on(&board, 0., 0.), 1);
        hand.take(Tool::Eraser);
        assert!(!hand.is_busy());
        assert_eq!(hand.release(1.), Act::Nothing);
        assert!(!hand.drag(on(&board, 5., 5.)));

        // Items that went (an undo) leave the selection.
        hand.take(Tool::Select);
        hand.selection = HashSet::from([1, 2]);
        board.remove(&HashSet::from([1]));
        hand.keep_existing(&board);
        assert_eq!(selected(&hand), [2]);
    }
}
