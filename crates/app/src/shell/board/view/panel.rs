//! The panels that open over a board, under its bar: a list to pick an
//! image or a note of the folder from, to place it on the board; the
//! folder's boards, to show another; and a name for a new board or this
//! one. They sit in the pane itself, so nothing else covers them, and a
//! press on the board closes them.

use std::collections::HashSet;

use app_core::RelPath;
use app_core::boards::{CARD_SIZE, Card, Picture, Pos, Shape};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    command::{Command as CommandList, CommandItem, CommandState},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::*;

use super::super::paint::BoardImage;
use super::{BoardView, BoardViewEvent, CancelName};
use crate::board_cards;
use crate::board_io;
use crate::board_tools::Tool;
use crate::fuzzy;
use crate::ui;
use crate::viewer::{self, FileKind};

/// Rows a list shows at most.
const LIST_ROWS: usize = 40;

/// Key context of the name field, for its Escape.
pub(super) const NAME_CONTEXT: &str = "BoardName";

/// What a list offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum ListKind {
    Images,
    Notes,
    Boards,
}

/// What a row of a list stands for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    Image(String),
    Note(String),
    Board(String),
    NewBoard,
    RenameBoard,
}

/// The name field of a new board, or of this one.
pub(super) struct Naming {
    /// A new board; else this one is renamed.
    new: bool,
    input: Entity<InputState>,
    /// Why the name typed cannot be one, once something is typed.
    problem: Option<String>,
    _subscription: Subscription,
}

/// An open list.
pub(super) struct List {
    pub(super) kind: ListKind,
    state: Entity<CommandState>,
    query: String,
    /// What the rows shown last stand for, in their order.
    rows: Vec<Row>,
}

/// An image waiting to be read before it is placed: its size decides the
/// size it gets.
pub(super) struct Placing {
    path: String,
    /// The middle of the board in view when it was picked.
    center: Pos,
}

/// A row: an icon, a title, and a quieter line under it.
fn row(title: String, detail: String, icon: &'static str) -> CommandItem {
    let label = format!("{title} {detail}");
    CommandItem::new().label(label).child(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(Icon::default().path(icon).small().flex_none().text_color(muted))
            .child(
                v_flex()
                    .min_w_0()
                    .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(title.clone()))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(muted)
                            .child(detail.clone()),
                    ),
            )
    })
}

impl BoardView {
    /// Opens the list of `kind`, or closes it when it is the one open.
    pub(in crate::shell) fn toggle_list(&mut self, kind: ListKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.as_ref().is_some_and(|list| list.kind == kind) {
            self.close_list(window, cx);
            return;
        }
        // Another board can be shown whatever this one is.
        if kind != ListKind::Boards && !self.doc.read(cx).is_editable() {
            return;
        }
        self.naming = None;
        self.finish_text(window, cx);
        self.drop_gesture(cx);
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        self.list = Some(List {
            kind,
            state,
            query: String::new(),
            rows: Vec::new(),
        });
        cx.notify();
    }

    pub(super) fn close_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.take().is_some() || self.naming.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// Opens the name field: for a new board, or to rename this one.
    fn start_naming(&mut self, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let current = if new { String::new() } else { self.doc.read(cx).name().to_string() };
        let end = current.len();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(current));
        input.update(cx, |input, cx| {
            input.set_selected_range(0..end, cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |view, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let problem = view.name_problem(cx);
                if let Some(naming) = view.naming.as_mut() {
                    naming.problem = problem;
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => view.confirm_name(window, cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        self.list = None;
        self.naming = Some(Naming {
            new,
            input,
            problem: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Why the name typed cannot be the board's.
    fn name_problem(&self, cx: &App) -> Option<String> {
        let naming = self.naming.as_ref()?;
        let name = naming.input.read(cx).value().trim().to_string();
        let current = self.doc.read(cx).name();
        board_io::name_problem(&name, &self.boards, (!naming.new).then_some(current))
    }

    fn confirm_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.as_mut() else {
            return;
        };
        let name = naming.input.read(cx).value().trim().to_string();
        let new = naming.new;
        if let Some(problem) = self.name_problem(cx) {
            if let Some(naming) = self.naming.as_mut() {
                naming.problem = Some(problem);
            }
            cx.notify();
            return;
        }
        self.close_list(window, cx);
        cx.emit(if new { BoardViewEvent::Create(name) } else { BoardViewEvent::Rename(name) });
    }

    pub(super) fn on_cancel_name(&mut self, _: &CancelName, window: &mut Window, cx: &mut Context<Self>) {
        self.close_list(window, cx);
    }

    /// The rows for the list's query, best first: images by name or path,
    /// notes as the quick switcher finds them.
    fn rows(&self, kind: ListKind, query: &str, cx: &App) -> Vec<(Row, CommandItem)> {
        let index = self.index.read(cx);
        let vault = index.vault();
        match kind {
            ListKind::Images => {
                let images: Vec<[String; 2]> = vault
                    .files()
                    .filter(|path| viewer::classify(path.name().unwrap_or_default()) == FileKind::Image)
                    .map(|path| [path.name().unwrap_or_default().to_string(), path.to_string()])
                    .collect();
                fuzzy::rank(query, &images)
                    .into_iter()
                    .take(LIST_ROWS)
                    .map(|at| {
                        let [name, path] = images[at].clone();
                        (Row::Image(path.clone()), row(name, path, "icons/image.svg"))
                    })
                    .collect()
            }
            ListKind::Notes => vault
                .suggest(query.trim(), LIST_ROWS)
                .into_iter()
                .map(|note| {
                    let path = note.path.to_string();
                    (Row::Note(path.clone()), row(note.title, path, "icons/file-text.svg"))
                })
                .collect(),
            ListKind::Boards => {
                let current = self.doc.read(cx).name();
                let names: Vec<[&str; 1]> = self.boards.iter().map(|name| [name.as_str()]).collect();
                let mut rows: Vec<(Row, CommandItem)> = fuzzy::rank(query, &names)
                    .into_iter()
                    .map(|at| {
                        let name = self.boards[at].clone();
                        let icon = if name == current { "icons/check.svg" } else { "icons/presentation.svg" };
                        let item = CommandItem::new().label(name.clone()).icon(Icon::default().path(icon));
                        (Row::Board(name), item)
                    })
                    .collect();
                for (row, label, icon) in [
                    (Row::NewBoard, "New board...", "icons/plus.svg"),
                    (Row::RenameBoard, "Rename...", "icons/pencil.svg"),
                ] {
                    rows.push((row, CommandItem::new().label(label).icon(Icon::default().path(icon))));
                }
                rows
            }
        }
    }

    /// A row was chosen: what it stands for goes on the board.
    fn confirm_row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.list.as_ref().and_then(|list| list.rows.get(at)).cloned() else {
            return;
        };
        self.close_list(window, cx);
        let center = self.center();
        match row {
            Row::Board(name) => cx.emit(BoardViewEvent::Switch(name)),
            Row::NewBoard => self.start_naming(true, window, cx),
            Row::RenameBoard => self.start_naming(false, window, cx),
            Row::Image(path) => {
                // Its size is known once it is read; `render` waits for it.
                self.placing = Some(Placing { path, center });
                cx.notify();
            }
            Row::Note(path) => {
                let at = center.moved(-CARD_SIZE.0 / 2., -CARD_SIZE.1 / 2.);
                if let Some(card) = Card::new(&path, at) {
                    self.place(Shape::Card(card), cx);
                }
            }
        }
    }

    /// Puts a card of each note at `paths` in the middle of the board in
    /// view, side by side, as one step, and selects them (Put on Board
    /// from the Clips view). Returns how many were placed; none on a board
    /// that can not be changed.
    pub(in crate::shell) fn place_notes(&mut self, paths: &[String], cx: &mut Context<Self>) -> usize {
        if !self.doc.read(cx).is_editable() {
            return 0;
        }
        let center = self.center();
        let step = CARD_SIZE.0 + ui::BOARD_PLACED_CARD_GAP;
        let width = step * paths.len() as f32 - ui::BOARD_PLACED_CARD_GAP;
        let cards: Vec<Shape> = paths
            .iter()
            .enumerate()
            .filter_map(|(i, path)| {
                let at = center.moved(-width / 2. + step * i as f32, -CARD_SIZE.1 / 2.);
                Card::new(path, at).map(Shape::Card)
            })
            .collect();
        let mut placed = Vec::new();
        self.change(cx, |board| placed = cards.into_iter().map(|card| board.add(card)).collect());
        if !placed.is_empty() {
            self.hand.take(Tool::Select);
            self.hand.selection = placed.iter().copied().collect();
        }
        self.redraw(cx);
        placed.len()
    }

    /// The middle of the board in view.
    fn center(&self) -> Pos {
        let (width, height) = self.size();
        self.view.to_board(Pos::new(width / 2., height / 2.))
    }

    /// Puts a shape on the board as one step, selected, with the Select
    /// tool in hand to move it at once.
    fn place(&mut self, shape: Shape, cx: &mut Context<Self>) {
        let mut placed = None;
        self.change(cx, |board| placed = Some(board.add(shape)));
        if let Some(id) = placed {
            self.hand.take(Tool::Select);
            // It alone: what was selected before stays where it is.
            self.hand.selection = HashSet::from([id]);
        }
        self.redraw(cx);
    }

    /// While an image waits to be placed: reads it (once; the view is
    /// drawn again when it is read), then places it.
    pub(super) fn place_when_read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(placing) = &self.placing else {
            return;
        };
        let Some(root) = self.look.root.clone() else {
            self.placing = None;
            return;
        };
        // Read as the board shows it, so it is read once.
        let Some(read) = window.use_asset::<BoardImage>(&root.join(&placing.path), cx) else {
            return;
        };
        let natural = read.ok().map(|image| {
            let size = image.size(0);
            (size.width.0 as f32, size.height.0 as f32)
        });
        let Some(Placing { path, center }) = self.placing.take() else {
            return;
        };
        let (width, height) = self.size();
        let zoom = self.view.zoom();
        let room = (width / zoom * ui::BOARD_IMAGE_ROOM, height / zoom * ui::BOARD_IMAGE_ROOM);
        // One that cannot be read shows as a tile with its path.
        let size = board_cards::placed_size(natural.unwrap_or(ui::BOARD_IMAGE_UNREAD), room);
        let at = center.moved(-size.0 / 2., -size.1 / 2.);
        cx.defer_in(window, move |view, _, cx| {
            if let Some(picture) = Picture::new(&path, at, size) {
                view.place(Shape::Image(picture), cx);
            }
        });
    }

    /// The open list, under the bar.
    pub(super) fn render_list(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.list.as_ref()?;
        let (kind, query, state) = (list.kind, list.query.clone(), list.state.clone());
        let (rows, items): (Vec<Row>, Vec<CommandItem>) = self.rows(kind, &query, cx).into_iter().unzip();
        if let Some(list) = self.list.as_mut() {
            list.rows = rows;
        }
        let loading = self.index.read(cx).is_loading();
        let (placeholder, nothing) = match kind {
            ListKind::Images => ("Place an image", "No image in this folder matches."),
            ListKind::Notes => ("Place a note as a card", "No note in this folder matches."),
            ListKind::Boards => ("Show a board", "No board matches."),
        };
        let nothing = if loading { "Looking through the folder..." } else { nothing };
        let muted = cx.theme().muted_foreground;
        let view = cx.entity().downgrade();
        let (queried, confirmed, cancelled) = (view.clone(), view.clone(), view);
        Some(
            Self::bar(cx)
                .w(px(ui::BOARD_PANEL_WIDTH))
                .max_w_full()
                .p_0()
                .child(
                    CommandList::new(&state)
                        .items(items)
                        // Ranked here: the list keeps the given order.
                        .filterable(false)
                        .bordered(false)
                        .placeholder(placeholder)
                        .max_h(px(ui::BOARD_PANEL_LIST_HEIGHT))
                        .empty(move |_, _, _| div().p_3().text_sm().text_color(muted).child(nothing))
                        .on_query(move |query, _, cx| {
                            let _ = queried.update(cx, |view, cx| {
                                if let Some(list) = view.list.as_mut() {
                                    list.query = query.to_string();
                                    cx.notify();
                                }
                            });
                        })
                        .on_confirm(move |at, window, cx| {
                            let _ = confirmed.update(cx, |view, cx| view.confirm_row(at.row, window, cx));
                        })
                        .on_cancel(move |window, cx| {
                            let cancelled = cancelled.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = cancelled.update(cx, |view, cx| view.close_list(window, cx));
                            });
                        }),
                )
                .into_any_element(),
        )
    }
}

/// Whether `path` names a note the folder's index has.
pub(super) fn note_path(path: &str) -> Option<RelPath> {
    RelPath::new(path).ok().filter(|path| !path.is_root())
}

impl BoardView {
    /// The name field, under the bar.
    pub(super) fn render_naming(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let naming = self.naming.as_ref()?;
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let (title, action) = if naming.new { ("New board", "Create") } else { ("Rename this board", "Rename") };
        let typed = !naming.input.read(cx).value().trim().is_empty();
        Some(
            v_flex()
                .occlude()
                .key_context(NAME_CONTEXT)
                .on_action(cx.listener(Self::on_cancel_name))
                .w(px(ui::BOARD_PANEL_WIDTH))
                .max_w_full()
                .p(px(ui::BOARD_NAME_PADDING))
                .gap(px(ui::BOARD_NAME_GAP))
                .rounded(px(ui::BOARD_BAR_RADIUS))
                .border(px(ui::CARD_BORDER))
                .border_color(theme.border)
                .bg(theme.popover)
                .child(div().text_xs().text_color(muted).child(title))
                .child(Input::new(&naming.input).small())
                .children(naming.problem.clone().map(|problem| div().text_xs().text_color(danger).child(problem)))
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(ui::BOARD_NAME_GAP))
                        .child(
                            Button::new("board-name-cancel")
                                .ghost()
                                .small()
                                .label("Cancel")
                                .on_click(cx.listener(|view, _, window, cx| view.close_list(window, cx))),
                        )
                        .child(
                            Button::new("board-name-ok")
                                .primary()
                                .small()
                                .label(action)
                                .disabled(!typed || naming.problem.is_some())
                                .on_click(cx.listener(|view, _, window, cx| view.confirm_name(window, cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
