//! What a press, a drag and a release on a board do with each tool. A
//! gesture changes nothing on the board while it goes on; its release says
//! what it did (an `Act`), so one gesture is one step to undo.
//!
//! Pure, tested without a window. Places are in board units; distances that
//! are about the hand (how far a drag is, how near a click has to be) are in
//! screen pixels and follow the zoom.

use std::collections::HashSet;

use app_core::boards::{Area, Board, Color, Measure, Pos, Shape, Stroke, Trail};

/// Pixels the pointer moves before a press on an item becomes a drag.
const DRAG_START: f32 = 3.;
/// Pixels beside an item that still count as on it, for a click.
const CLICK_REACH: f32 = 5.;
/// Pixels around the pointer that the eraser clears.
const ERASER_REACH: f32 = 6.;
/// Pixels between the points of a stroke.
const PEN_STEP: f32 = 2.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pen,
    Text,
    Eraser,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Select, Tool::Pen, Tool::Text, Tool::Eraser];

    /// Its name with its key, for the tooltip.
    pub fn tip(self) -> &'static str {
        match self {
            Tool::Select => "Select (V)",
            Tool::Pen => "Pen (P)",
            Tool::Text => "Text (T)",
            Tool::Eraser => "Eraser (E)",
        }
    }

    /// Path of its icon in the bundled Lucide set.
    pub fn icon_path(self) -> &'static str {
        match self {
            Tool::Select => "icons/mouse-pointer-2.svg",
            Tool::Pen => "icons/pencil.svg",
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
    pub board: &'a Board,
    pub measure: Measure<'a>,
}

/// What a finished gesture asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Nothing,
    Add(Shape),
    Move(HashSet<u64>, f32, f32),
    Remove(HashSet<u64>),
    /// Edit the text with this id.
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
    /// Width of a stroke.
    pub width: f32,
    pub selection: HashSet<u64>,
    gesture: Gesture,
}

impl Hand {
    pub fn new(tool: Tool, color: Color, width: f32) -> Self {
        Self {
            tool,
            color,
            width,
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

    /// The main button went down. `shift` adds to the selection; `clicks`
    /// is 2 for the second press of a double click.
    pub fn press(&mut self, pointer: Pointer, shift: bool, clicks: usize) {
        let Pointer { at, zoom, board, measure } = pointer;
        let hit = || board.hit(at, CLICK_REACH / zoom, measure);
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
                        double: clicks == 2 && matches!(item.shape, Shape::Text(_)),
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
        let Pointer { at, zoom, board, measure } = pointer;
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
            Gesture::Erase { last, gone } => {
                let before = gone.len();
                gone.extend(board.along(*last, at, ERASER_REACH / zoom, measure));
                *last = at;
                gone.len() != before
            }
        }
    }

    /// The button went up: what the gesture did.
    pub fn release(&mut self) -> Act {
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
            Gesture::Place { on: Some(id), .. } => Act::Edit(id),
            Gesture::Place { at, on: None } => Act::Write(at),
            Gesture::Erase { gone, .. } if gone.is_empty() => Act::Nothing,
            Gesture::Erase { gone, .. } => Act::Remove(gone),
        }
    }

    /// The stroke being drawn, as it would be added.
    pub fn drawing(&self) -> Option<Stroke> {
        match &self.gesture {
            Gesture::Draw(trail) => Stroke::new(trail.points().collect(), self.color, self.width),
            _ => None,
        }
    }

    /// How far the selection has been dragged.
    pub fn moving(&self) -> Option<(f32, f32)> {
        match &self.gesture {
            Gesture::Hold { by, dragging: true, .. } => Some(*by),
            _ => None,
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
            board,
            measure: &measure,
        }
    }

    fn click(hand: &mut Hand, board: &Board, x: f32, y: f32, shift: bool) -> Act {
        hand.press(on(board, x, y), shift, 1);
        hand.release()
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
        hand.press(on(&board, 50., 110.), true, 1);
        // The hand shakes: not a drag yet.
        assert!(!hand.drag(on(&board, 51., 111.)));
        assert_eq!(hand.moving(), None);
        assert!(hand.drag(on(&board, 60., 130.)));
        assert!(hand.drag(on(&board, 70., 105.)));
        assert_eq!(hand.moving(), Some((20., -5.)));
        assert_eq!(hand.release(), Act::Move(HashSet::from([1, 2]), 20., -5.));
        assert_eq!(selected(&hand), [1, 2]);
        assert_eq!(hand.moving(), None);

        // A drag that starts on an item that was not selected takes it.
        hand.press(on(&board, 500., 0.), false, 1);
        hand.drag(on(&board, 510., 0.));
        assert_eq!(hand.release(), Act::Move(HashSet::from([3]), 10., 0.));
    }

    #[test]
    fn the_hand_reaches_further_when_zoomed_out() {
        let board = board();
        let mut far = Pointer { zoom: 0.1, ..on(&board, 50., 40.) };
        let mut hand = hand(Tool::Select);
        hand.press(far, false, 1);
        assert_eq!(selected(&hand), [1]);
        // 20 units are 2 pixels: not a drag.
        far.at = p(70., 40.);
        assert!(!hand.drag(far));
    }

    #[test]
    fn a_rectangle_picks_what_it_touches() {
        let board = board();
        let mut hand = hand(Tool::Select);
        hand.press(on(&board, -20., 130.), false, 1);
        assert_eq!(hand.band(), None);
        hand.drag(on(&board, 20., -20.));
        assert_eq!(hand.band(), Some(Area::between(p(-20., -20.), p(20., 130.))));
        assert_eq!(selected(&hand), [1, 2]);
        // It shrinks again.
        hand.drag(on(&board, 20., 90.));
        assert_eq!(selected(&hand), [2]);
        assert_eq!(hand.release(), Act::Nothing);
        assert_eq!(selected(&hand), [2]);
        // With Shift, more.
        hand.press(on(&board, 400., -50.), true, 1);
        hand.drag(on(&board, 600., 50.));
        hand.release();
        assert_eq!(selected(&hand), [2, 3]);
    }

    #[test]
    fn the_pen_draws_a_stroke_and_a_click_leaves_a_dot() {
        let board = board();
        let mut hand = hand(Tool::Pen);
        hand.press(on(&board, 0., 0.), false, 1);
        for x in 1..=10 {
            assert!(hand.drag(on(&board, x as f32, 0.)));
        }
        let drawing = hand.drawing().unwrap();
        let Act::Add(Shape::Stroke(stroke)) = hand.release() else { panic!() };
        assert_eq!(drawing, stroke);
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
            hand.press(on(&board, x, y), false, 2);
            assert_eq!(hand.release(), act);
        }
        // Pressed twice and dragged, it moves.
        hand.press(on(&board, 50., 110.), false, 2);
        hand.drag(on(&board, 80., 110.));
        assert_eq!(hand.release(), Act::Move(HashSet::from([2]), 30., 0.));
    }

    #[test]
    fn the_eraser_takes_whole_items_in_one_act() {
        let board = board();
        let mut hand = hand(Tool::Eraser);
        // A press alone, beside the line.
        hand.press(on(&board, 50., 6.), false, 1);
        assert_eq!(hand.erased(), Some(&HashSet::from([1])));
        // A fast drag takes what it jumps over.
        assert!(hand.drag(on(&board, 50., 300.)));
        assert!(!hand.drag(on(&board, 60., 320.)));
        assert_eq!(hand.release(), Act::Remove(HashSet::from([1, 2])));
        assert_eq!(hand.erased(), None);
        assert_eq!(click(&mut hand, &board, 300., 300., false), Act::Nothing);
    }

    #[test]
    fn another_tool_drops_the_gesture_and_the_selection() {
        let mut board = board();
        let mut hand = hand(Tool::Select);
        click(&mut hand, &board, 50., 0., false);
        hand.take(Tool::Pen);
        assert!(hand.selection.is_empty());
        hand.press(on(&board, 0., 0.), false, 1);
        hand.take(Tool::Eraser);
        assert!(!hand.is_busy());
        assert_eq!(hand.release(), Act::Nothing);
        assert!(!hand.drag(on(&board, 5., 5.)));

        // Items that went (an undo) leave the selection.
        hand.take(Tool::Select);
        hand.selection = HashSet::from([1, 2]);
        board.remove(&HashSet::from([1]));
        hand.keep_existing(&board);
        assert_eq!(selected(&hand), [2]);
    }
}
