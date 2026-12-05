//! Storyboard panes: a board of the open folder with a text beside it, or
//! under it when the pane is narrow.
//!
//! A folder has as many boards as `boards/*.json` files. Each pane shows
//! one, by name, kept while the app runs (a new pane shows the storyboard
//! if there is one, else the first board by name); the switcher at the
//! left of its strip shows another, makes a new one or renames it. A board
//! is opened once (`board::BoardDoc`) for all the panes that show it; each
//! pane has its own look at it. The text is a note of its own in each pane
//! (`NoteDoc`, as in Notes panes) on `boards/<name>.md`: a note without
//! unsaved text follows the file, and one with unsaved text never writes
//! over a change made elsewhere but shows both choices.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use app_core::boards::board_text_file;
use app_core::natural_cmp;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
};
use gpui_kit::*;

use super::Shell;
use super::board::{BoardDoc, BoardEvent, BoardView, BoardViewEvent, ListKind};
use super::notes::OpenNote;
use super::overlays;
use super::saving;
use crate::board_io;
use crate::panes::PaneKind;
use crate::ui;

/// A board some pane shows.
struct OpenBoard {
    doc: Entity<BoardDoc>,
    _subscription: Subscription,
}

/// What a Storyboard pane holds.
struct Storyboard {
    /// The board it shows.
    name: String,
    board: Entity<BoardView>,
    /// Hears the board view: a card that opens its note, another board.
    _events: Subscription,
    /// The text beside the board; `None` while the board is renamed.
    text: Option<OpenNote>,
    text_shown: bool,
    /// Whether the board and the text sit side by side, as last measured.
    side_by_side: bool,
    /// Their shares, side by side and one above the other.
    across: Entity<ResizableState>,
    down: Entity<ResizableState>,
}

/// The Storyboard panes that have been shown, by (section id, pane id).
#[derive(Default)]
pub(super) struct Storyboards {
    /// The folder they belong to.
    folder: Option<String>,
    /// The boards the panes show, by name.
    boards: HashMap<String, OpenBoard>,
    /// The folder's boards on disk, as last listed; `None` until then.
    names: Option<Vec<String>>,
    /// A listing is on its way.
    listing: bool,
    panes: HashMap<(u32, u32), Storyboard>,
    /// The board a pane opened for it shows first, instead of the usual
    /// one (Search Everything found it).
    wanted: HashMap<(u32, u32), String>,
}

impl Shell {
    /// Keeps the boards in step with the panes and the open folder: a pane
    /// that shows for the first time opens its board (once the folder's
    /// boards are listed), one whose pane or folder is gone is saved and
    /// closed. Called at the start of a frame.
    pub(super) fn sync_storyboards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.file_tree.read(cx).folder().map(str::to_string);
        if self.storyboards.folder != folder {
            let gone: Vec<(u32, u32)> = self.storyboards.panes.keys().copied().collect();
            self.close_storyboards(gone, cx);
            self.storyboards.folder = folder.clone();
            self.storyboards.names = None;
            self.storyboards.listing = false;
        }
        let is_storyboard = |section: &crate::sections::Section, pane: &u32| {
            section.panes.kind_of(*pane) == Some(PaneKind::Storyboard)
        };
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let panes = section.panes.leaf_ids().into_iter();
                panes
                    .filter(move |pane| is_storyboard(section, pane))
                    .map(move |pane| (section.id, pane))
            })
            .collect();
        let gone = self.storyboards.panes.keys().filter(|key| !live.contains(key)).copied().collect();
        self.close_storyboards(gone, cx);
        self.storyboards.wanted.retain(|key, _| live.contains(key));

        let Some(folder) = folder else {
            return;
        };
        let active = self.sections.active();
        let new: Vec<(u32, u32)> = active
            .panes
            .leaf_ids()
            .into_iter()
            .filter(|pane| is_storyboard(active, pane))
            .map(|pane| (active.id, pane))
            .filter(|key| !self.storyboards.panes.contains_key(key))
            .collect();
        if new.is_empty() {
            return;
        }
        // Which board they show waits for the folder's boards.
        let Some(names) = self.storyboards.names.clone() else {
            self.list_boards(cx);
            return;
        };
        let first = board_io::first_board(&names);
        for key in new {
            let name = self.storyboards.wanted.remove(&key).unwrap_or_else(|| first.clone());
            self.open_storyboard(key, &folder, name, window, cx);
        }
        self.push_board_names(cx);
    }

    /// A new Storyboard pane showing the board `name`.
    fn open_storyboard(&mut self, key: (u32, u32), folder: &str, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let doc = self.open_board(folder, &name, window, cx);
        let index = self.index.clone();
        let board = cx.new(|cx| BoardView::new(doc, index, window, cx));
        let events = cx.subscribe_in(&board, window, |shell, view, event: &BoardViewEvent, window, cx| {
            let Some(key) = shell.storyboard_of(view) else {
                return;
            };
            match event {
                BoardViewEvent::OpenFile(path) => shell.open_file(path.clone(), window, cx),
                BoardViewEvent::Switch(name) | BoardViewEvent::Create(name) => {
                    shell.show_board(key, name.clone(), window, cx);
                }
                BoardViewEvent::Rename(name) => shell.rename_board(key, name.clone(), cx),
            }
        });
        let text = self.open_board_text(folder, &name, window, cx);
        let share = ui::STORYBOARD_BOARD_SHARE;
        self.storyboards.panes.insert(
            key,
            Storyboard {
                name,
                board,
                _events: events,
                text,
                text_shown: true,
                side_by_side: true,
                across: saving::seed_split(share, cx),
                down: saving::seed_split(share, cx),
            },
        );
    }

    /// The pane whose board view this is.
    /// The board a Storyboard pane of the active section shows (the
    /// focused pane's first), with its name.
    pub(super) fn board_in_section(&self) -> Option<(String, Entity<BoardView>)> {
        let active = self.sections.active();
        let focused = active.panes.focused();
        let mut panes: Vec<u32> = active.panes.leaf_ids();
        panes.sort_by_key(|pane| *pane != focused);
        panes
            .into_iter()
            .find_map(|pane| self.storyboards.panes.get(&(active.id, pane)))
            .map(|board| (board.name.clone(), board.board.clone()))
    }

    /// Cards of the notes at `paths` on the board open in this section;
    /// the status bar says what came of it.
    pub(super) fn put_clips_on_board(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let Some((name, board)) = self.board_in_section() else {
            return self.show_status("Open a board in this section first (Storyboard).", cx);
        };
        let placed = board.update(cx, |board, cx| board.place_notes(&paths, cx));
        let line = match placed {
            0 => format!("Nothing was put on the board \u{201c}{name}\u{201d}: it can not be changed now."),
            1 => format!("Put a clip on the board \u{201c}{name}\u{201d}."),
            n => format!("Put {n} clips on the board \u{201c}{name}\u{201d}."),
        };
        self.show_status(line, cx);
    }

    fn storyboard_of(&self, view: &Entity<BoardView>) -> Option<(u32, u32)> {
        let panes = self.storyboards.panes.iter();
        panes.filter(|(_, pane)| pane.board == *view).map(|(key, _)| *key).next()
    }

    /// The text beside the board `name`; `None` for a name that cannot be
    /// a file's.
    fn open_board_text(&mut self, folder: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<OpenNote> {
        let path = board_text_file(name).ok()?;
        Some(self.open_note_doc(folder, path.as_str(), true, window, cx))
    }

    /// The board `name`, opened with the first pane that shows it.
    fn open_board(&mut self, folder: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<BoardDoc> {
        if let Some(open) = self.storyboards.boards.get(name) {
            return open.doc.clone();
        }
        let (root, writer) = (PathBuf::from(folder), self.notes.writer());
        let doc = cx.new(|cx| BoardDoc::new(root, name.to_string(), writer, cx));
        let subscription = cx.subscribe_in(&doc, window, |shell, _, event: &BoardEvent, window, cx| match event {
            // The pane shows it too.
            BoardEvent::LoadFailed { file, reason } => {
                shell.log_error(format!("Could not open {file}: {reason}"), cx);
            }
            BoardEvent::SaveFailed { file, reason } => {
                let what = format!("Could not save {file}: {reason}");
                shell.log_error(&what, cx);
                overlays::notify_error(what, window, cx);
            }
            BoardEvent::Renamed { from, to } => shell.board_renamed(from, to, window, cx),
            BoardEvent::RenameFailed { name, reason } => {
                let what = format!("Could not rename the board {name}: {reason}");
                shell.log_error(&what, cx);
                overlays::notify_error(what, window, cx);
                // Its texts come back.
                shell.board_renamed(name, name, window, cx);
            }
            BoardEvent::Gone(name) => shell.board_gone(name, window, cx),
        });
        self.storyboards.boards.insert(
            name.to_string(),
            OpenBoard {
                doc: doc.clone(),
                _subscription: subscription,
            },
        );
        doc
    }

    /// Lists the folder's boards again, off the UI thread; the panes hear
    /// the names when they come.
    fn list_boards(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.storyboards.folder.clone() else {
            return;
        };
        if self.storyboards.listing {
            return;
        }
        self.storyboards.listing = true;
        let answer = self
            .notes
            .writer()
            .with_folder(PathBuf::from(&folder), |workspace| board_io::names(workspace));
        cx.spawn(async move |this, cx| {
            let names = answer.await;
            let _ = this.update(cx, |shell, cx| {
                // Another folder was opened meanwhile: not ours any more.
                if shell.storyboards.folder.as_deref() != Some(folder.as_str()) {
                    return;
                }
                shell.storyboards.listing = false;
                // A folder that cannot be listed shows its storyboard.
                shell.storyboards.names = Some(names.ok().and_then(Result::ok).unwrap_or_default());
                shell.push_board_names(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The boards the switchers list: those on disk and those shown, which
    /// may not be saved yet.
    fn board_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.storyboards.names.clone().unwrap_or_default();
        for name in self.storyboards.boards.keys() {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names.sort_by(|a, b| natural_cmp(a, b));
        names
    }

    fn push_board_names(&mut self, cx: &mut Context<Self>) {
        let names = self.board_names();
        for pane in self.storyboards.panes.values() {
            let names = names.clone();
            pane.board.update(cx, |view, cx| view.set_board_names(names, cx));
        }
    }

    /// Shows the board `name` in a Storyboard pane of the active section:
    /// the focused one if it is one, else the section's first, else a new
    /// one placed where a view opens (Search Everything).
    pub(super) fn show_board_named(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let find = |shell: &Self| {
            let active = shell.sections.active();
            let focused = active.panes.focused();
            let is_board = |pane: &u32| active.panes.kind_of(*pane) == Some(PaneKind::Storyboard);
            is_board(&focused)
                .then_some(focused)
                .or_else(|| active.panes.leaf_ids().into_iter().find(is_board))
        };
        let pane = match find(self) {
            Some(pane) => pane,
            None => {
                self.open(PaneKind::Storyboard, cx);
                let Some(pane) = find(self) else {
                    return;
                };
                pane
            }
        };
        let active = self.sections.active_mut();
        active.panes.focus(pane);
        let key = (active.id, pane);
        if self.storyboards.panes.contains_key(&key) {
            self.show_board(key, name, window, cx);
        } else {
            // Opened at the next frame, once the folder's boards are listed.
            self.storyboards.wanted.insert(key, name);
        }
        cx.notify();
    }

    /// The pane `key` shows the board `name` (a new one is made on disk
    /// with its first item).
    fn show_board(&mut self, key: (u32, u32), name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.storyboards.folder.clone() else {
            return;
        };
        let Some(pane) = self.storyboards.panes.get(&key) else {
            return;
        };
        if pane.name == name {
            return;
        }
        let doc = self.open_board(&folder, &name, window, cx);
        let text = self.open_board_text(&folder, &name, window, cx);
        let Some(pane) = self.storyboards.panes.get_mut(&key) else {
            return;
        };
        pane.board.update(cx, |view, cx| view.set_doc(doc, window, cx));
        if let Some(old) = std::mem::replace(&mut pane.text, text) {
            old.close(cx);
        }
        pane.name = name;
        self.close_unshown_boards(cx);
        self.push_board_names(cx);
        cx.notify();
    }

    /// Renames the board the pane `key` shows: the texts beside it are
    /// saved and closed until it is done (`board_renamed`).
    fn rename_board(&mut self, key: (u32, u32), to: String, cx: &mut Context<Self>) {
        let Some(from) = self.storyboards.panes.get(&key).map(|pane| pane.name.clone()) else {
            return;
        };
        let Some(doc) = self.storyboards.boards.get(&from).map(|open| open.doc.clone()) else {
            return;
        };
        for pane in self.storyboards.panes.values_mut().filter(|pane| pane.name == from) {
            pane.board.update(cx, |view, cx| view.close(cx));
            if let Some(text) = pane.text.take() {
                text.close(cx);
            }
        }
        doc.update(cx, |doc, cx| doc.rename(to, cx));
        cx.notify();
    }

    /// The board `from` is called `to` now (the same when a rename failed):
    /// the panes that show it follow, with the text of the new name.
    fn board_renamed(&mut self, from: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.storyboards.folder.clone() else {
            return;
        };
        if from != to
            && let Some(open) = self.storyboards.boards.remove(from)
        {
            self.storyboards.boards.insert(to.to_string(), open);
        }
        let keys: Vec<(u32, u32)> = self
            .storyboards
            .panes
            .iter()
            .filter(|(_, pane)| pane.name == from)
            .map(|(key, _)| *key)
            .collect();
        for key in keys {
            let text = self.open_board_text(&folder, to, window, cx);
            if let Some(pane) = self.storyboards.panes.get_mut(&key) {
                pane.name = to.to_string();
                if let Some(old) = std::mem::replace(&mut pane.text, text) {
                    old.close(cx);
                }
            }
        }
        if from != to {
            self.log_info(format!("The board {from} is called {to} now"), cx);
        }
        self.storyboards.names = None;
        self.list_boards(cx);
        self.push_board_names(cx);
        cx.notify();
    }

    /// The file of the board `name` was removed outside the app, with
    /// nothing unsaved: the panes that show it show another board, when the
    /// folder has one.
    fn board_gone(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let others: Vec<String> = self
            .board_names()
            .into_iter()
            .filter(|other| other != name && self.storyboards.names.as_ref().is_some_and(|names| names.contains(other)))
            .collect();
        let next = board_io::first_board(&others);
        if next != name && !others.is_empty() {
            let keys: Vec<(u32, u32)> = self
                .storyboards
                .panes
                .iter()
                .filter(|(_, pane)| pane.name == name)
                .map(|(key, _)| *key)
                .collect();
            for key in keys {
                self.show_board(key, next.clone(), window, cx);
            }
        }
        self.log_info(format!("The board {name} was removed outside the app"), cx);
        self.storyboards.names = None;
        self.list_boards(cx);
    }

    /// Saves and closes the boards no pane shows.
    fn close_unshown_boards(&mut self, cx: &mut Context<Self>) {
        let shown: HashSet<String> = self.storyboards.panes.values().map(|pane| pane.name.clone()).collect();
        let unshown: Vec<String> = self
            .storyboards
            .boards
            .keys()
            .filter(|name| !shown.contains(*name))
            .cloned()
            .collect();
        for name in unshown {
            if let Some(open) = self.storyboards.boards.remove(&name) {
                open.doc.update(cx, |doc, cx| doc.save(cx));
            }
        }
    }

    /// Saves and closes these panes' parts, and the boards no pane shows.
    fn close_storyboards(&mut self, gone: Vec<(u32, u32)>, cx: &mut Context<Self>) {
        if gone.is_empty() {
            return;
        }
        for key in gone {
            if let Some(pane) = self.storyboards.panes.remove(&key) {
                pane.board.update(cx, |board, cx| board.close(cx));
                if let Some(text) = &pane.text {
                    text.close(cx);
                }
            }
        }
        self.close_unshown_boards(cx);
    }

    /// Before quitting, ahead of waiting for the writer: what is unsaved on
    /// the boards and in the texts is queued to be written (a text whose
    /// file cannot take it, to a new file beside it).
    pub(super) fn save_storyboards(&mut self, cx: &mut Context<Self>) {
        for pane in self.storyboards.panes.values() {
            pane.board.update(cx, |board, cx| board.close(cx));
            if let Some(text) = &pane.text {
                text.close(cx);
            }
        }
        for open in self.storyboards.boards.values() {
            open.doc.update(cx, |doc, cx| doc.save(cx));
        }
    }

    /// Two panes swapped what they show: their boards and texts go with it.
    pub(super) fn swap_storyboards(&mut self, section: u32, a: u32, b: u32) {
        let panes = &mut self.storyboards.panes;
        let (first, second) = (panes.remove(&(section, a)), panes.remove(&(section, b)));
        panes.extend(first.map(|pane| ((section, b), pane)));
        panes.extend(second.map(|pane| ((section, a), pane)));
    }

    /// A pane moved to another section and has a new id there: its board,
    /// its view of the board and its text go with it.
    pub(super) fn move_storyboards(&mut self, from: crate::pane_state::PaneKey, to: crate::pane_state::PaneKey) {
        crate::pane_state::move_pane(&mut self.storyboards.panes, from, to);
    }

    fn toggle_storyboard_text(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        if let Some(pane) = self.storyboards.panes.get_mut(&(section, pane)) {
            pane.text_shown = !pane.text_shown;
            cx.notify();
        }
    }

    /// The body of a Storyboard pane.
    pub(super) fn render_storyboard(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        if self.storyboards.folder.is_none() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Open a folder to use the storyboard.")
                .into_any_element();
        }
        let Some(open) = self.storyboards.panes.get(&(section, pane)) else {
            return div().into_any_element();
        };
        let body = if open.text_shown {
            let border = cx.theme().border;
            let text = div()
                .size_full()
                .border_color(border)
                .children(open.text.as_ref().map(OpenNote::view));
            let id = SharedString::from(format!("storyboard-{section}-{pane}-{}", open.side_by_side));
            let (group, state, text) = if open.side_by_side {
                (h_resizable(id), &open.across, text.border_l(px(ui::HAIRLINE)))
            } else {
                (v_resizable(id), &open.down, text.border_t(px(ui::HAIRLINE)))
            };
            let room = || resizable_panel().size_range(px(ui::STORYBOARD_PART_MIN)..Pixels::MAX);
            group
                .with_state(state)
                .with_handle_appearance(ui::gap_handle())
                .child(room().child(open.board.clone()))
                .child(room().child(text))
                .into_any_element()
        } else {
            open.board.clone().into_any_element()
        };
        let shell = cx.entity().downgrade();
        div()
            .size_full()
            // Measures the pane, to fit the text beside the board or not.
            .on_prepaint(move |bounds, _, cx| {
                let side_by_side = f32::from(bounds.size.width) >= ui::STORYBOARD_SIDE_MIN_WIDTH;
                let shell = shell.clone();
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(open) = shell.storyboards.panes.get_mut(&(section, pane))
                            && open.side_by_side != side_by_side
                        {
                            open.side_by_side = side_by_side;
                            cx.notify();
                        }
                    });
                });
            })
            .child(body)
            .into_any_element()
    }

    /// The board switcher, at the left of the strip after the tab: the
    /// board the pane shows, and a press lists the others. `None` before
    /// the pane shows a board.
    pub(super) fn render_board_switcher(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.storyboards.panes.get(&(section, pane))?;
        let muted = cx.theme().muted_foreground;
        Some(
            div()
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .pl(px(ui::TAB_GAP))
                .min_w_0()
                // The strip's press focuses the pane; the button only lists.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(SharedString::from(format!("storyboard-boards-{section}-{pane}")))
                        .ghost()
                        .xsmall()
                        .tooltip("Boards of this folder")
                        .child(
                            h_flex()
                                .gap(px(ui::BOARD_SWITCHER_GAP))
                                .items_center()
                                .max_w(px(ui::BOARD_SWITCHER_MAX_WIDTH))
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(open.name.clone()),
                                )
                                .child(Icon::default().path("icons/chevron-down.svg").xsmall().text_color(muted)),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_pane(section, pane, cx);
                            this.list_boards(cx);
                            if let Some(open) = this.storyboards.panes.get(&(section, pane)) {
                                open.board.update(cx, |view, cx| view.toggle_list(ListKind::Boards, window, cx));
                            }
                        })),
                )
                .into_any_element(),
        )
    }

    /// The switch of the text side, in the strip. `None` without a folder:
    /// there is no text to show.
    pub(super) fn render_storyboard_toggle(
        &self,
        section: u32,
        pane: u32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.storyboards.panes.get(&(section, pane))?;
        // Shows what a press does.
        let (icon, tip) = if open.text_shown {
            ("icons/panel-right-close.svg", "Hide text")
        } else {
            ("icons/panel-right-open.svg", "Show text")
        };
        Some(
            div()
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                // The strip's press focuses the pane; the button only toggles.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(SharedString::from(format!("storyboard-text-{section}-{pane}")))
                        .ghost()
                        .xsmall()
                        .icon(Icon::default().path(icon))
                        .tooltip(tip)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.focus_pane(section, pane, cx);
                            this.toggle_storyboard_text(section, pane, cx);
                        })),
                )
                .into_any_element(),
        )
    }
}
