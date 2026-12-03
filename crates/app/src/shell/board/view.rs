//! A pane's look at the board: the surface that takes the pointer and the
//! keys, the bars over it, and the text being typed on it.

mod panel;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use app_core::boards::{Area, Board, Color, Item, Pos, Shape, Text};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, Size,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::doc::{BoardDoc, DocState};
use super::paint::{self, Backdrop, Look, Sizes};
use crate::board_cards;
use crate::board_tools::{self, Act, Hand, Pointer, Tool, Transform};
use crate::shell::index::Index;
use panel::{List, NAME_CONTEXT, Naming, Placing};
pub(in crate::shell) use panel::ListKind;
use crate::board_viewport::Viewport;
use crate::ui;

/// Key context of the board itself, and of a text being typed on it.
const BOARD_CONTEXT: &str = "Board";
const TEXT_CONTEXT: &str = "BoardText";

actions!(
    board,
    [
        SelectTool,
        PenTool,
        RectTool,
        EllipseTool,
        LineTool,
        ArrowTool,
        TextTool,
        EraserTool,
        RemoveSelection,
        DropSelection,
        SelectAll,
        Undo,
        Redo,
        FinishText,
        CancelName,
        Duplicate,
        CopyItems,
        PasteItems,
        NudgeLeft,
        NudgeRight,
        NudgeUp,
        NudgeDown,
        NudgeLeftFar,
        NudgeRightFar,
        NudgeUpFar,
        NudgeDownFar
    ]
);

/// What Ctrl+C took from a board, for Ctrl+V on any board of the app.
struct Copied {
    shapes: Vec<Shape>,
    /// Their box where they were copied.
    area: Area,
    /// How often they were pasted since.
    pastes: u32,
}

impl Global for Copied {}

/// The board's own keys, only while it has the focus and no text is being
/// typed on it: the text field is beside the surface that has this context,
/// not inside it, so it keeps every key but Escape.
pub(in crate::shell) fn bind_keys(cx: &mut App) {
    let context = Some(BOARD_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("v", SelectTool, context),
        KeyBinding::new("p", PenTool, context),
        KeyBinding::new("r", RectTool, context),
        KeyBinding::new("o", EllipseTool, context),
        KeyBinding::new("l", LineTool, context),
        KeyBinding::new("a", ArrowTool, context),
        KeyBinding::new("t", TextTool, context),
        KeyBinding::new("e", EraserTool, context),
        KeyBinding::new("delete", RemoveSelection, context),
        KeyBinding::new("backspace", RemoveSelection, context),
        KeyBinding::new("escape", DropSelection, context),
        KeyBinding::new("ctrl-a", SelectAll, context),
        KeyBinding::new("ctrl-z", Undo, context),
        KeyBinding::new("ctrl-shift-z", Redo, context),
        KeyBinding::new("ctrl-y", Redo, context),
        KeyBinding::new("escape", FinishText, Some(TEXT_CONTEXT)),
        KeyBinding::new("escape", CancelName, Some(NAME_CONTEXT)),
        // Ctrl+D is Clip Page, a command of the registry: those work
        // everywhere, and one bound here as well would win over it while the
        // board has the focus (GPUI takes the later of two bindings at the
        // same depth). Tested below.
        KeyBinding::new("ctrl-shift-d", Duplicate, context),
        KeyBinding::new("ctrl-c", CopyItems, context),
        KeyBinding::new("ctrl-v", PasteItems, context),
        KeyBinding::new("left", NudgeLeft, context),
        KeyBinding::new("right", NudgeRight, context),
        KeyBinding::new("up", NudgeUp, context),
        KeyBinding::new("down", NudgeDown, context),
        KeyBinding::new("shift-left", NudgeLeftFar, context),
        KeyBinding::new("shift-right", NudgeRightFar, context),
        KeyBinding::new("shift-up", NudgeUpFar, context),
        KeyBinding::new("shift-down", NudgeDownFar, context),
    ]);
}

/// A text being typed on the board.
struct Editing {
    /// The text it changes; `None` for a new one.
    id: Option<u64>,
    at: Pos,
    size: f32,
    color: Color,
    input: Entity<TextareaState>,
    _subscription: Subscription,
}

/// What a board view tells the shell.
#[derive(Clone, Debug)]
pub(in crate::shell) enum BoardViewEvent {
    /// A note card was opened: the note at this path inside the folder.
    OpenFile(String),
    /// Show the board with this name instead.
    Switch(String),
    /// Show a new board with this name (made on disk with its first item).
    Create(String),
    /// Give the board shown this name.
    Rename(String),
}

impl EventEmitter<BoardViewEvent> for BoardView {}

pub(in crate::shell) struct BoardView {
    doc: Entity<BoardDoc>,
    /// The folder's notes and files: what cards show, what can be placed.
    index: Entity<Index>,
    backdrop: Entity<Backdrop>,
    /// The folder, and what each card shows.
    look: Look,
    /// The list open over the board, to place an image or a note.
    list: Option<List>,
    /// An image picked from it, until it is read.
    placing: Option<Placing>,
    /// The name field of a new board, or of this one.
    naming: Option<Naming>,
    /// The folder's boards, by name, for the list of boards.
    boards: Vec<String>,
    /// Hears the board: it is drawn again when it changes.
    _doc_observer: Subscription,
    focus: FocusHandle,
    hand: Hand,
    /// Which of the three widths is picked; also the text size.
    width: usize,
    view: Viewport,
    /// Where the board is in the window, as last drawn.
    bounds: Bounds<Pixels>,
    /// Whether the board has been fitted in its view, as it is at first,
    /// and whether the user has moved or changed it since.
    opened: bool,
    touched: bool,
    sizes: Sizes,
    /// The board is being dragged: where the pointer was.
    panning: Option<Point<Pixels>>,
    space: bool,
    editing: Option<Editing>,
    _subscriptions: Vec<Subscription>,
}

impl BoardView {
    pub(in crate::shell) fn new(
        doc: Entity<BoardDoc>,
        index: Entity<Index>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let doc_observer = cx.observe_in(&doc, window, |view, _, window, cx| view.board_changed(window, cx));
        let subscriptions = vec![
            // Cards show what their notes say now.
            cx.observe(&index, |view, _, cx| {
                view.update_faces(cx);
                view.redraw(cx);
            }),
            // A key held while the focus goes is not heard going up.
            cx.on_blur(&focus, window, |view, _, _| view.space = false),
        ];
        let look = Look {
            root: Some(doc.read(cx).root().to_path_buf()),
            ..Look::default()
        };
        let mut view = Self {
            doc,
            index,
            backdrop: cx.new(|_| Backdrop {
                items: Vec::new(),
                view: Viewport::default(),
                look: Look::default(),
            }),
            look,
            list: None,
            placing: None,
            naming: None,
            boards: Vec::new(),
            _doc_observer: doc_observer,
            focus,
            hand: Hand::new(Tool::Select, ui::BOARD_COLORS[0].1, ui::BOARD_WIDTHS[0].1),
            width: 0,
            view: Viewport::default(),
            bounds: Bounds::default(),
            opened: false,
            touched: false,
            sizes: Sizes::default(),
            panning: None,
            space: false,
            editing: None,
            _subscriptions: subscriptions,
        };
        view.board_changed(window, cx);
        view
    }

    /// Shows another board: what is going on here is finished first, and
    /// the new one opens as a board does, fitted in view.
    pub(in crate::shell) fn set_doc(&mut self, doc: Entity<BoardDoc>, window: &mut Window, cx: &mut Context<Self>) {
        self.close(cx);
        self.list = None;
        self.naming = None;
        self.placing = None;
        self._doc_observer = cx.observe_in(&doc, window, |view, _, window, cx| view.board_changed(window, cx));
        self.look.root = Some(doc.read(cx).root().to_path_buf());
        self.doc = doc;
        self.hand.take(Tool::Select);
        self.view = Viewport::default();
        self.sizes = Sizes::default();
        self.opened = false;
        self.touched = false;
        self.board_changed(window, cx);
    }

    /// The folder's boards, for the list of boards.
    pub(in crate::shell) fn set_board_names(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        if self.boards != names {
            self.boards = names;
            cx.notify();
        }
    }

    fn size(&self) -> (f32, f32) {
        (f32::from(self.bounds.size.width), f32::from(self.bounds.size.height))
    }

    /// The board is another than it was: measured and drawn again.
    fn board_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(board) = self.doc.read(cx).board() {
            self.sizes.update(board, window, cx);
            self.hand.keep_existing(board);
        }
        self.update_faces(cx);
        self.open_fitted(cx);
        self.redraw(cx);
    }

    /// What each card on the board shows, from the folder's index. While
    /// the index is first read, a card shows its file name only.
    fn update_faces(&mut self, cx: &App) {
        let Some(board) = self.doc.read(cx).board() else {
            return;
        };
        let index = self.index.read(cx);
        let mut faces = HashMap::new();
        for item in board.items() {
            let Shape::Card(card) = &item.shape else {
                continue;
            };
            if faces.contains_key(&card.path) {
                continue;
            }
            let note = panel::note_path(&card.path).and_then(|path| index.vault().note(&path));
            let face = match note {
                Some(note) => board_cards::face(
                    &card.path,
                    Some((&note.title, &note.text, note.parsed.frontmatter.clone())),
                ),
                None if index.is_loading() => board_cards::face(&card.path, Some(("", "", None))),
                None => board_cards::face(&card.path, None),
            };
            faces.insert(card.path.clone(), face);
        }
        self.look.faces = Rc::new(faces);
    }

    /// Once the board and the room for it are known: a board with items
    /// opens with all of them in view and the Select tool, an empty one at
    /// 100 % with the pen.
    fn open_fitted(&mut self, cx: &mut Context<Self>) {
        let (width, height) = self.size();
        if self.touched || width <= 0. || height <= 0. {
            return;
        }
        let Some(board) = self.doc.read(cx).board() else {
            return;
        };
        let draw = board.is_empty() && !board.is_read_only();
        if !self.opened && draw {
            self.hand.take(Tool::Pen);
        }
        self.opened = true;
        // The room changes while the pane eases in: until the user does
        // something, the board stays fitted.
        self.fit(cx);
    }

    /// Shows the whole board.
    fn fit(&mut self, cx: &mut Context<Self>) {
        let sizes = self.sizes.clone();
        let area = self
            .doc
            .read(cx)
            .board()
            .and_then(|board| board.area(&|item, _| sizes.of(item)));
        self.view = match area {
            Some(area) => Viewport::fit(&area, self.size(), ui::BOARD_FIT_MARGIN),
            None => Viewport::default(),
        };
        self.redraw(cx);
    }

    /// Hands the items that are in view and at rest to the backdrop. Called
    /// when one of them changed, not when the pointer moved.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        let visible = self.view.visible(self.size());
        let moving = self.hand.transform().is_some();
        let is_lifted = |id: u64| {
            (moving && self.hand.selection.contains(&id))
                || self.hand.erased().is_some_and(|gone| gone.contains(&id))
                || self.editing.as_ref().is_some_and(|editing| editing.id == Some(id))
        };
        let items = match self.doc.read(cx).board() {
            Some(board) => board
                .items()
                .filter(|item| !is_lifted(item.id))
                .filter(|item| item.area(&|item, _| self.sizes.of(item)).touches(&visible))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        let (view, look) = (self.view, self.look.clone());
        self.backdrop.update(cx, |backdrop, cx| {
            backdrop.items = items;
            backdrop.view = view;
            backdrop.look = look;
            cx.notify();
        });
        cx.notify();
    }

    /// The surface was drawn at `bounds`.
    fn placed(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.bounds == bounds {
            return;
        }
        let resized = self.bounds.size != bounds.size;
        self.bounds = bounds;
        if resized {
            self.open_fitted(cx);
            self.redraw(cx);
        }
    }

    // --- The pointer --------------------------------------------------------

    /// A place in the window, in the view.
    fn in_view(&self, p: Point<Pixels>) -> Pos {
        Pos::new(f32::from(p.x - self.bounds.origin.x), f32::from(p.y - self.bounds.origin.y))
    }

    /// Does `with` the hand, the pointer at `p` and the board.
    fn with_pointer<R>(
        &mut self,
        p: Point<Pixels>,
        shift: bool,
        cx: &App,
        with: impl FnOnce(&mut Hand, Pointer) -> R,
    ) -> Option<R> {
        let board = self.doc.read(cx).board()?;
        let sizes = self.sizes.clone();
        let pointer = Pointer {
            at: self.view.to_board(self.in_view(p)),
            zoom: self.view.zoom(),
            shift,
            board,
            measure: &|item, _| sizes.of(item),
        };
        Some(with(&mut self.hand, pointer))
    }

    fn on_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.touched = true;
        if self.panning.is_some() || self.hand.is_busy() {
            return;
        }
        // A click elsewhere ends the typing or closes the list, and does
        // nothing more.
        if self.editing.is_some() {
            self.finish_text(window, cx);
            return;
        }
        if self.list.is_some() {
            self.close_list(window, cx);
            return;
        }
        if self.space || !self.doc.read(cx).is_editable() {
            self.panning = Some(event.position);
            cx.notify();
            return;
        }
        let (shift, clicks) = (event.modifiers.shift, event.click_count);
        self.doc.update(cx, |doc, _| doc.hold());
        self.with_pointer(event.position, shift, cx, |hand, pointer| hand.press(pointer, clicks));
        // The eraser may have taken something.
        self.redraw_if(self.hand.tool == Tool::Eraser, cx);
    }

    fn on_middle_press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.touched = true;
        if !self.hand.is_busy() {
            self.panning = Some(event.position);
            cx.notify();
        }
    }

    /// The pointer moved, anywhere in the window. Without a gesture nothing
    /// is redrawn.
    fn on_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.panning.is_none() && !self.hand.is_busy() {
            return;
        }
        // The button went up where the window did not hear it.
        if event.pressed_button.is_none() {
            self.on_release(event.position, event.modifiers.shift, window, cx);
            return;
        }
        if let Some(last) = self.panning {
            let by = event.position - last;
            self.panning = Some(event.position);
            self.view.pan(f32::from(by.x), f32::from(by.y));
            self.redraw(cx);
            return;
        }
        let was_moving = self.hand.transform().is_some();
        let changed = self
            .with_pointer(event.position, event.modifiers.shift, cx, |hand, pointer| hand.drag(pointer))
            .unwrap_or(false);
        if changed {
            // The items at rest change when some are lifted off them.
            let lifted = was_moving != self.hand.transform().is_some();
            self.redraw_if(lifted || self.hand.erased().is_some(), cx);
        }
    }

    /// Draws everything again, or only what is above the items at rest.
    fn redraw_if(&mut self, all: bool, cx: &mut Context<Self>) {
        if all {
            self.redraw(cx);
        } else {
            cx.notify();
        }
    }

    fn on_release(&mut self, at: Point<Pixels>, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.panning.take().is_some() {
            cx.notify();
            return;
        }
        if !self.hand.is_busy() {
            return;
        }
        self.with_pointer(at, shift, cx, |hand, pointer| hand.drag(pointer));
        match self.hand.release(self.view.zoom()) {
            Act::Nothing => {}
            Act::Add(shape) => self.change(cx, |board| _ = board.add(shape)),
            Act::Move(ids, dx, dy) => self.change(cx, |board| board.move_by(&ids, dx, dy)),
            Act::Scale(ids, from, to) => self.change(cx, |board| board.scale(&ids, &from, &to)),
            Act::Ends(id, from, to) => self.change(cx, |board| _ = board.set_ends(id, from, to)),
            Act::Remove(ids) => self.change(cx, |board| board.remove(&ids)),
            Act::Edit(id) => self.edit_or_open(id, window, cx),
            Act::Write(at) => {
                let (_, _, size) = ui::BOARD_WIDTHS[self.width];
                // The first line is where the pointer is.
                let at = at.moved(0., -size * ui::BOARD_LINE_HEIGHT / 2.);
                self.start_text(None, at, size, self.hand.color, "", window, cx);
            }
        }
        self.doc.update(cx, |doc, cx| doc.let_go(cx));
        self.redraw(cx);
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.touched = true;
        let delta = event.delta.pixel_delta(px(ui::BOARD_SCROLL_LINE));
        let (mut dx, mut dy) = (f32::from(delta.x), f32::from(delta.y));
        if event.modifiers.control {
            let zoom = self.view.zoom() * ((dx + dy) * ui::BOARD_ZOOM_PER_PIXEL).exp();
            self.view.zoom_to(zoom, self.in_view(event.position));
        } else {
            // Windows already turns it sideways; a trackpad may not.
            if event.modifiers.shift && dx == 0. {
                (dx, dy) = (dy, 0.);
            }
            self.view.pan(dx, dy);
        }
        cx.stop_propagation();
        self.redraw(cx);
    }

    // --- Changes and keys ---------------------------------------------------

    fn change(&mut self, cx: &mut Context<Self>, action: impl FnOnce(&mut Board)) {
        self.doc.update(cx, |doc, cx| doc.change(action, cx));
    }

    /// Takes a tool and gives the board the focus (its bar's buttons).
    fn take(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.doc.read(cx).is_editable() {
            return;
        }
        self.finish_text(window, cx);
        self.drop_gesture(cx);
        self.list = None;
        self.hand.take(tool);
        self.focus.focus(window, cx);
        self.redraw(cx);
    }

    /// A gesture that is not finished leaves no trace.
    fn drop_gesture(&mut self, cx: &mut Context<Self>) {
        if self.hand.is_busy() {
            self.hand.take(self.hand.tool);
            self.doc.update(cx, |doc, cx| doc.let_go(cx));
        }
    }

    fn remove_selection(&mut self, cx: &mut Context<Self>) {
        if !self.hand.is_busy() && !self.hand.selection.is_empty() {
            let ids = std::mem::take(&mut self.hand.selection);
            self.change(cx, |board| board.remove(&ids));
            cx.notify();
        }
    }

    fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take(Tool::Select, window, cx);
        if let Some(board) = self.doc.read(cx).board().filter(|board| !board.is_read_only()) {
            self.hand.selection = board.items().map(|item| item.id).collect();
            cx.notify();
        }
    }

    /// The selected items, bottom to top, and their box; `None` when
    /// nothing is selected, or a gesture is going on.
    fn selected_shapes(&self, cx: &App) -> Option<(Vec<Shape>, Area)> {
        if self.hand.is_busy() || self.hand.selection.is_empty() {
            return None;
        }
        let board = self.doc.read(cx).board()?;
        let items: Vec<_> = board.items().filter(|item| self.hand.selection.contains(&item.id)).collect();
        let area = items
            .iter()
            .map(|item| item.area(&|item, _| self.sizes.of(item)))
            .reduce(|all, area| all.union(&area))?;
        Some((items.iter().map(|item| item.shape.clone()).collect(), area))
    }

    /// Puts `shapes` on the board moved by `by`, as one step, and selects
    /// them.
    fn paste_shapes(&mut self, shapes: &[Shape], by: (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        let mut pasted = Vec::new();
        self.change(cx, |board| pasted = board.paste(shapes, by.0, by.1));
        if !pasted.is_empty() {
            self.take(Tool::Select, window, cx);
            self.hand.selection = pasted.into_iter().collect();
            cx.notify();
        }
    }

    /// Ctrl+Shift+D: copies of the selection, a step aside.
    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((shapes, _)) = self.selected_shapes(cx) {
            let step = board_tools::COPY_OFFSET / self.view.zoom();
            self.paste_shapes(&shapes, (step, step), window, cx);
        }
    }

    /// Ctrl+C: the selection, for Ctrl+V on any board of the app.
    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some((shapes, area)) = self.selected_shapes(cx) {
            cx.set_global(Copied { shapes, area, pastes: 0 });
        }
    }

    /// Ctrl+V: what was copied, a step aside while that place is in view,
    /// else in the middle of the view.
    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hand.is_busy() || !self.doc.read(cx).is_editable() || !cx.has_global::<Copied>() {
            return;
        }
        let copied = cx.global_mut::<Copied>();
        copied.pastes += 1;
        let (shapes, area, pastes) = (copied.shapes.clone(), copied.area, copied.pastes);
        let visible = self.view.visible(self.size());
        let by = board_tools::paste_offset(&area, &visible, pastes, self.view.zoom());
        self.paste_shapes(&shapes, by, window, cx);
    }

    /// An arrow key: the selection moves by `(dx, dy)` pixels.
    fn nudge(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        if self.hand.is_busy() || self.hand.selection.is_empty() {
            return;
        }
        let (ids, zoom) = (self.hand.selection.clone(), self.view.zoom());
        self.change(cx, |board| board.move_by(&ids, dx / zoom, dy / zoom));
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        // Not under a gesture: it would act on what is gone.
        if !self.hand.is_busy() {
            self.doc.update(cx, |doc, cx| if forward { doc.redo(cx) } else { doc.undo(cx) });
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "space" && !event.keystroke.modifiers.modified() {
            cx.stop_propagation();
            if !self.space {
                self.space = true;
                cx.notify();
            }
        }
    }

    fn on_key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "space" && self.space {
            self.space = false;
            cx.notify();
        }
    }

    // --- Text -----------------------------------------------------------------

    /// A double click on a text edits it; on a card, opens its note.
    fn edit_or_open(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let card = self.doc.read(cx).board().and_then(|board| match &board.item(id)?.shape {
            Shape::Card(card) => Some(card.path.clone()),
            _ => None,
        });
        match card {
            Some(path) => cx.emit(BoardViewEvent::OpenFile(path)),
            None => self.edit_text(id, window, cx),
        }
    }

    fn edit_text(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let item = self.doc.read(cx).board().and_then(|board| board.item(id)).cloned();
        if let Some(item) = item
            && let Shape::Text(text) = &item.shape
        {
            self.start_text(Some(id), text.at, text.size, text.color, &text.text, window, cx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_text(
        &mut self,
        id: Option<u64>,
        at: Pos,
        size: f32,
        color: Color,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = text.len();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(false)
                .default_value(text.to_string())
        });
        input.update(cx, |input, cx| {
            input.set_selected_range(end..end, cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |view, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::Blur => view.finish_text(window, cx),
            InputEvent::PressEnter { .. } | InputEvent::Focus => {}
        });
        self.doc.update(cx, |doc, _| doc.hold());
        self.hand.selection.clear();
        self.editing = Some(Editing {
            id,
            at,
            size,
            color,
            input,
            _subscription: subscription,
        });
        self.redraw(cx);
    }

    /// Puts the text being typed on the board, as one action; one left
    /// empty is removed. Also when the app quits or the pane closes.
    pub(in crate::shell) fn commit_text(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let typed = editing.input.read(cx).value().to_string();
        let (id, new) = (editing.id, Text::new(editing.at, typed, editing.size, editing.color));
        self.change(cx, |board| {
            if new.text.trim().is_empty() {
                board.remove(&HashSet::from_iter(id));
            } else if !id.is_some_and(|id| board.set_text(id, &new.text)) {
                board.add(Shape::Text(new));
            }
        });
        self.doc.update(cx, |doc, cx| doc.let_go(cx));
        self.hand.take(Tool::Select);
    }

    fn finish_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.commit_text(cx);
            self.board_changed(window, cx);
        }
    }

    fn on_finish_text(&mut self, _: &FinishText, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(window, cx);
        self.focus.focus(window, cx);
    }

    /// The pane closes: nothing is left half done.
    pub(in crate::shell) fn close(&mut self, cx: &mut Context<Self>) {
        self.drop_gesture(cx);
        self.commit_text(cx);
    }

    /// The text field, over the place its text has on the board.
    fn render_editing(&self, editing: &Editing, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let size = editing.size * self.view.zoom();
        let at = self.view.to_screen(editing.at);
        let (width, height) = paint::measure(&editing.input.read(cx).value(), size, window, cx);
        div()
            .absolute()
            .left(px(at.x - ui::BOARD_EDIT_INSET))
            .top(px(at.y))
            .w(px(width.max(ui::BOARD_EDIT_MIN_WIDTH) + ui::BOARD_EDIT_ROOM + 2. * ui::BOARD_EDIT_INSET))
            .h(px(height))
            // A press on the text is not one on the board under it.
            .block_mouse_except_scroll()
            .key_context(TEXT_CONTEXT)
            .on_action(cx.listener(Self::on_finish_text))
            .child(
                Textarea::new(&editing.input)
                    // The size with the least padding of its own.
                    .with_size(Size::XSmall)
                    .appearance(false)
                    .bordered(false)
                    .h(px(height))
                    .font_family(cx.theme().font_family.clone())
                    .text_size(px(size))
                    .line_height(relative(ui::BOARD_LINE_HEIGHT))
                    .text_color(ui::board_colour(editing.color, cx)),
            )
    }

    // --- Looks ------------------------------------------------------------------

    /// What is drawn over the items at rest: the stroke or shape in the
    /// making, the items being moved or resized, outlines, handles and the
    /// selecting rectangle. Also where the pointer is heard while it drags
    /// out of the board.
    fn render_live(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let view = self.view;
        let sizes = self.sizes.clone();
        let look = self.look.clone();
        let drawing = self.hand.drawing();
        let band = self.hand.band();
        let transform = self.hand.transform();
        let (selected, handles) = match self.doc.read(cx).board() {
            Some(board) if !self.hand.selection.is_empty() => {
                let selected: Vec<_> = board
                    .items()
                    .filter(|item| self.hand.selection.contains(&item.id))
                    .cloned()
                    .collect();
                let measure = |item: &Item, _: &Text| sizes.of(item);
                let handles = match self.hand.is_busy() && transform.is_none() {
                    // Not while a rectangle picks, or a press decides.
                    true => None,
                    false => board_tools::handles(board, &self.hand.selection, &measure, view.zoom()),
                };
                (selected, handles)
            }
            _ => (Vec::new(), None),
        };
        canvas(
            {
                let this = this.clone();
                move |bounds, _, cx: &mut App| {
                    if this.read(cx).bounds != bounds {
                        // After the frame: this one is being drawn.
                        cx.defer(move |cx| this.update(cx, |view, cx| view.placed(bounds, cx)));
                    }
                }
            },
            move |bounds, (), window, cx| {
                let visible = view.visible((f32::from(bounds.size.width), f32::from(bounds.size.height)));
                let measure = |item: &Item, _: &Text| sizes.of(item);
                for item in &selected {
                    // How it shows now, and the box around it.
                    let (shown, area) = match transform {
                        Some(Transform::Move(dx, dy)) => (Some((**item).clone()), item.area(&measure).moved(dx, dy)),
                        Some(Transform::Scale(from, to)) => {
                            let scaled = item.scaled(&from, &to);
                            let area = match &scaled.shape {
                                // Its size is measured once it is put down.
                                Shape::Text(_) => paint::carried(&item.area(&measure), &from, &to),
                                _ => scaled.area(&measure),
                            };
                            (Some(scaled), area)
                        }
                        Some(Transform::Ends(id, from, to)) if id == item.id => {
                            let moved = item.with_ends(from, to).unwrap_or_else(|| (**item).clone());
                            let area = moved.area(&measure);
                            (Some(moved), area)
                        }
                        _ => (None, item.area(&measure)),
                    };
                    if !area.touches(&visible) {
                        continue;
                    }
                    let by = match transform {
                        Some(Transform::Move(dx, dy)) => (dx, dy),
                        _ => (0., 0.),
                    };
                    if let Some(shown) = &shown {
                        paint::paint_item(shown, by, &look, bounds, &view, window, cx);
                    }
                    paint::paint_outline(&area, bounds, &view, window, cx);
                }
                if let Some(handles) = &handles {
                    paint::paint_handles(handles, transform, bounds, &view, window, cx);
                }
                if let Some(shape) = &drawing {
                    paint::paint_shape(shape, (0., 0.), bounds, &view, window, cx);
                }
                if let Some(band) = &band {
                    let accent = cx.theme().primary;
                    let area = paint::area_in_window(band, bounds, &view);
                    window.paint_quad(fill(area, accent.opacity(ui::BOARD_BAND_ALPHA)));
                    window.paint_quad(outline(area, accent, BorderStyle::Solid));
                }
                let moved = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        moved.update(cx, |view, cx| view.on_move(event, window, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        this.update(cx, |view, cx| {
                            view.on_release(event.position, event.modifiers.shift, window, cx)
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// A bar over the board. Presses on it do not reach the board.
    fn bar(cx: &App) -> Div {
        h_flex()
            .flex_wrap()
            .occlude()
            .p(px(ui::BOARD_BAR_PADDING))
            .gap(px(ui::BOARD_BAR_GAP))
            .rounded(px(ui::BOARD_BAR_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
    }

    fn divider(cx: &App) -> Div {
        div()
            .flex_none()
            .mx(px(ui::BOARD_BAR_GAP))
            .w(px(ui::HAIRLINE))
            .h(px(ui::BOARD_BAR_DIVIDER))
            .bg(cx.theme().border)
    }

    /// A button of a bar.
    fn button(id: impl Into<ElementId>, tip: impl Into<SharedString>) -> Button {
        Button::new(id)
            .ghost()
            .small()
            .w(px(ui::BOARD_BUTTON_SIZE))
            .h(px(ui::BOARD_BUTTON_SIZE))
            .p_0()
            .tooltip(tip)
    }

    fn render_tools(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (text, ring) = (theme.foreground, theme.primary);
        let mut bar = Self::bar(cx);
        for tool in Tool::ALL {
            let button = Self::button(("board-tool", tool as usize), tool.tip())
                .icon(Icon::default().path(tool.icon_path()))
                .on_click(cx.listener(move |view, _, window, cx| view.take(tool, window, cx)));
            bar = bar.child(if self.hand.tool == tool { button.primary() } else { button });
        }
        bar = bar.child(Self::divider(cx));
        for (kind, id, icon, tip) in [
            (ListKind::Images, "board-image", "icons/image.svg", "Place an image from the folder"),
            (ListKind::Notes, "board-card", "icons/sticky-note.svg", "Place a note as a card"),
        ] {
            let open = self.list.as_ref().is_some_and(|list| list.kind == kind);
            let button = Self::button(id, tip)
                .icon(Icon::default().path(icon))
                .on_click(cx.listener(move |view, _, window, cx| view.toggle_list(kind, window, cx)));
            // Open is on: a quiet fill, not orange (design.md section 5).
            bar = bar.child(button.selected(open));
        }
        bar = bar.child(Self::divider(cx));
        for (index, (name, color)) in ui::BOARD_COLORS.into_iter().enumerate() {
            let current = self.hand.color == color;
            let swatch = div()
                .size(px(ui::BOARD_SWATCH_SIZE + 4. * ui::BOARD_SWATCH_RING))
                .p(px(ui::BOARD_SWATCH_RING))
                .rounded_full()
                .border(px(ui::BOARD_SWATCH_RING))
                .border_color(if current { ring } else { transparent_black() })
                .child(div().size_full().rounded_full().bg(ui::board_colour(color, cx)));
            bar = bar.child(
                Self::button(("board-color", index), name)
                    .child(swatch)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.hand.color = color;
                        view.focus.focus(window, cx);
                        cx.notify();
                    })),
            );
        }
        let fill = Self::button("board-fill", "Fill new rectangles and ellipses")
            .icon(Icon::default().path("icons/paint-bucket.svg"))
            .on_click(cx.listener(|view, _, window, cx| {
                view.hand.fill = !view.hand.fill;
                view.focus.focus(window, cx);
                cx.notify();
            }));
        bar = bar.child(fill.selected(self.hand.fill));
        bar = bar.child(Self::divider(cx));
        for (index, (name, width, _)) in ui::BOARD_WIDTHS.into_iter().enumerate() {
            let dot = div()
                .size(px(ui::BOARD_WIDTH_DOTS[index]))
                .rounded_full()
                .bg(if self.width == index { ring } else { text });
            bar = bar.child(
                Self::button(("board-width", index), name)
                    .child(dot)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.width = index;
                        view.hand.width = width;
                        view.focus.focus(window, cx);
                        cx.notify();
                    })),
            );
        }
        let (can_undo, can_redo) = self
            .doc
            .read(cx)
            .history()
            .map_or((false, false), |history| (history.can_undo(), history.can_redo()));
        bar.child(Self::divider(cx))
            .child(
                Self::button("board-undo", "Undo (Ctrl+Z)")
                    .icon(Icon::default().path("icons/undo-2.svg"))
                    .disabled(!can_undo)
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.step(false, cx);
                        view.focus.focus(window, cx);
                    })),
            )
            .child(
                Self::button("board-redo", "Redo (Ctrl+Shift+Z)")
                    .icon(Icon::default().path("icons/redo-2.svg"))
                    .disabled(!can_redo)
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.step(true, cx);
                        view.focus.focus(window, cx);
                    })),
            )
    }

    fn render_zoom(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Self::bar(cx)
            .child(
                Self::button("board-zoom", "Back to 100 %")
                    .w(px(ui::BOARD_ZOOM_WIDTH))
                    .label(format!("{} %", self.view.percent()))
                    .on_click(cx.listener(|view, _, window, cx| {
                        let (width, height) = view.size();
                        view.touched = true;
                        view.view.zoom_to(1., Pos::new(width / 2., height / 2.));
                        view.focus.focus(window, cx);
                        view.redraw(cx);
                    })),
            )
            .child(
                Self::button("board-fit", "Show the whole board")
                    .icon(Icon::default().path("icons/maximize.svg"))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.fit(cx);
                        view.focus.focus(window, cx);
                    })),
            )
    }

    fn cursor(&self) -> CursorStyle {
        match self.hand.tool {
            _ if self.panning.is_some() => CursorStyle::ClosedHand,
            _ if self.space => CursorStyle::OpenHand,
            Tool::Select => CursorStyle::Arrow,
            Tool::Text => CursorStyle::IBeam,
            Tool::Pen | Tool::Eraser | Tool::Rect | Tool::Ellipse | Tool::Line | Tool::Arrow => {
                CursorStyle::Crosshair
            }
        }
    }

    /// A line in the middle of the board, that lets every press through.
    fn message(lines: impl IntoIterator<Item = SharedString>, cx: &App) -> Div {
        v_flex()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .gap_1()
            .p_4()
            .text_sm()
            .text_center()
            .text_color(cx.theme().muted_foreground)
            .children(lines.into_iter().map(|line| div().child(line)))
    }
}

impl Render for BoardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.place_when_read(window, cx);
        let frame = div().size_full().relative().overflow_hidden();
        let (empty, read_only) = match self.doc.read(cx).state() {
            DocState::Loading => return frame,
            DocState::Failed(reason) => {
                let reason = SharedString::from(reason.clone());
                let path = SharedString::from(self.doc.read(cx).file());
                // Another board can still be shown.
                let list = self.render_list(cx);
                let naming = self.render_naming(cx);
                return frame
                    .child(Self::message(["The board could not be opened.".into(), reason, path], cx))
                    .child(
                        v_flex()
                            .absolute()
                            .top(px(ui::BOARD_BAR_MARGIN))
                            .left(px(ui::BOARD_BAR_MARGIN))
                            .right(px(ui::BOARD_BAR_MARGIN))
                            .items_start()
                            .gap(px(ui::BOARD_BAR_MARGIN))
                            .children(list)
                            .children(naming),
                    );
            }
            DocState::Ready(history) => (history.board().is_empty(), history.board().is_read_only()),
        };
        let surface = div()
            .id("board")
            .key_context(BOARD_CONTEXT)
            .track_focus(&self.focus)
            .absolute()
            .inset_0()
            .cursor(self.cursor())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_middle_press))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_action(cx.listener(|view, _: &SelectTool, window, cx| view.take(Tool::Select, window, cx)))
            .on_action(cx.listener(|view, _: &PenTool, window, cx| view.take(Tool::Pen, window, cx)))
            .on_action(cx.listener(|view, _: &RectTool, window, cx| view.take(Tool::Rect, window, cx)))
            .on_action(cx.listener(|view, _: &EllipseTool, window, cx| view.take(Tool::Ellipse, window, cx)))
            .on_action(cx.listener(|view, _: &LineTool, window, cx| view.take(Tool::Line, window, cx)))
            .on_action(cx.listener(|view, _: &ArrowTool, window, cx| view.take(Tool::Arrow, window, cx)))
            .on_action(cx.listener(|view, _: &TextTool, window, cx| view.take(Tool::Text, window, cx)))
            .on_action(cx.listener(|view, _: &EraserTool, window, cx| view.take(Tool::Eraser, window, cx)))
            .on_action(cx.listener(|view, _: &RemoveSelection, _, cx| view.remove_selection(cx)))
            .on_action(cx.listener(|view, _: &DropSelection, _, cx| {
                if !view.hand.is_busy() {
                    view.hand.selection.clear();
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|view, _: &SelectAll, window, cx| view.select_all(window, cx)))
            .on_action(cx.listener(|view, _: &Undo, _, cx| view.step(false, cx)))
            .on_action(cx.listener(|view, _: &Duplicate, window, cx| view.duplicate(window, cx)))
            .on_action(cx.listener(|view, _: &CopyItems, _, cx| view.copy(cx)))
            .on_action(cx.listener(|view, _: &PasteItems, window, cx| view.paste(window, cx)))
            .on_action(cx.listener(|view, _: &NudgeLeft, _, cx| view.nudge(-board_tools::NUDGE, 0., cx)))
            .on_action(cx.listener(|view, _: &NudgeRight, _, cx| view.nudge(board_tools::NUDGE, 0., cx)))
            .on_action(cx.listener(|view, _: &NudgeUp, _, cx| view.nudge(0., -board_tools::NUDGE, cx)))
            .on_action(cx.listener(|view, _: &NudgeDown, _, cx| view.nudge(0., board_tools::NUDGE, cx)))
            .on_action(cx.listener(|view, _: &NudgeLeftFar, _, cx| view.nudge(-board_tools::NUDGE_FAR, 0., cx)))
            .on_action(cx.listener(|view, _: &NudgeRightFar, _, cx| view.nudge(board_tools::NUDGE_FAR, 0., cx)))
            .on_action(cx.listener(|view, _: &NudgeUpFar, _, cx| view.nudge(0., -board_tools::NUDGE_FAR, cx)))
            .on_action(cx.listener(|view, _: &NudgeDownFar, _, cx| view.nudge(0., board_tools::NUDGE_FAR, cx)))
            .on_action(cx.listener(|view, _: &Redo, _, cx| view.step(true, cx)))
            .child(
                self.backdrop
                    .clone()
                    .cached(StyleRefinement::default().absolute().size_full()),
            )
            .child(self.render_live(cx));
        let untouched = empty && !read_only && self.editing.is_none() && !self.hand.is_busy();
        let editing = self
            .editing
            .as_ref()
            .map(|editing| self.render_editing(editing, window, cx).into_any_element());
        let list = self.render_list(cx);
        let naming = self.render_naming(cx);
        let top = if read_only {
            Self::bar(cx)
                .px_3()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("This board was saved by a newer version. It can be viewed, not changed.")
                .into_any_element()
        } else {
            self.render_tools(cx).into_any_element()
        };
        frame
            .child(surface)
            .when(untouched, |frame| {
                frame.child(Self::message(["Draw with the pen, or press T to write.".into()], cx))
            })
            .children(editing)
            .child(
                v_flex()
                    .absolute()
                    .top(px(ui::BOARD_BAR_MARGIN))
                    .left(px(ui::BOARD_BAR_MARGIN))
                    // A narrow board breaks the bar into rows.
                    .right(px(ui::BOARD_BAR_MARGIN))
                    .items_start()
                    .gap(px(ui::BOARD_BAR_MARGIN))
                    .child(top)
                    .children(list)
                    .children(naming),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(ui::BOARD_BAR_MARGIN))
                    .left(px(ui::BOARD_BAR_MARGIN))
                    .child(self.render_zoom(cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use crate::commands::Command;

    #[test]
    fn no_key_of_the_board_is_one_the_registry_binds_everywhere() {
        // The keys `bind_keys` binds, read from this file.
        let source = include_str!("view.rs");
        let keys: Vec<&str> = source
            .split(concat!("KeyBinding::new(", '"'))
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert!(keys.contains(&"ctrl-shift-d") && keys.contains(&"ctrl-c"), "{keys:?}");
        assert!(!keys.contains(&"ctrl-d"), "{keys:?}");
        for command in Command::all() {
            if let (Some(key), None) = (command.key(), command.key_context()) {
                assert!(!keys.contains(&key), "{key} is the board's and {}'s", command.id());
            }
        }
    }
}
