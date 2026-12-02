//! The open folder's board: loaded, undone, saved by itself. Every
//! Storyboard pane shows this one.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use app_core::FsError;
use app_core::boards::{Board, History};
use gpui_kit::*;

use crate::board_io::{self, Known};
use crate::note_io::NoteWriter;
use crate::tree_model;

/// Quiet time after a change before the board is written.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How often the board looks at its file for changes from outside.
const DISK_CHECK: Duration = Duration::from_secs(2);

pub(in crate::shell) enum DocState {
    Loading,
    Ready(History),
    /// Not opened, and never written: why.
    Failed(String),
}

/// What a board tells the shell.
#[derive(Clone, Debug)]
pub(in crate::shell) enum BoardEvent {
    LoadFailed(String),
    SaveFailed(String),
}

impl EventEmitter<BoardEvent> for BoardDoc {}

pub(in crate::shell) struct BoardDoc {
    /// The open folder the board belongs to.
    root: PathBuf,
    writer: Rc<NoteWriter>,
    known: Known,
    state: DocState,
    /// Counts changes; `saved` is the count the file on disk holds.
    revision: u64,
    saved: u64,
    /// Gestures and texts in the making: changes that are not in yet.
    held: usize,
    /// The file changed under one of them.
    reload_after: bool,
    /// Why the last save failed.
    save_error: Option<String>,
    /// The pause before a save; a new change replaces it.
    save_timer: Option<Task<()>>,
    _watch: Task<()>,
}

impl BoardDoc {
    pub(in crate::shell) fn new(root: PathBuf, writer: Rc<NoteWriter>, cx: &mut Context<Self>) -> Self {
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DISK_CHECK).await;
                let Ok(answer) = this.update(cx, |doc: &mut Self, _| {
                    let known = doc.known.clone();
                    doc.writer
                        .with_folder(doc.root.clone(), move |folder| Ok(board_io::changed(folder, &known)))
                }) else {
                    break;
                };
                if let Ok(Ok(true)) = answer.await {
                    let _ = this.update(cx, |doc, cx| doc.file_changed(cx));
                }
            }
        });
        let mut doc = Self {
            root,
            writer,
            known: Known::default(),
            state: DocState::Loading,
            revision: 0,
            saved: 0,
            held: 0,
            reload_after: false,
            save_error: None,
            save_timer: None,
            _watch: watch,
        };
        doc.load(cx);
        doc
    }

    pub(in crate::shell) fn state(&self) -> &DocState {
        &self.state
    }

    pub(super) fn history(&self) -> Option<&History> {
        match &self.state {
            DocState::Ready(history) => Some(history),
            _ => None,
        }
    }

    pub(super) fn board(&self) -> Option<&Board> {
        self.history().map(History::board)
    }

    /// Whether the board takes changes.
    pub(super) fn is_editable(&self) -> bool {
        self.board().is_some_and(|board| !board.is_read_only())
    }

    /// One user action, one step to undo. False when it changed nothing.
    pub(super) fn change(&mut self, action: impl FnOnce(&mut Board), cx: &mut Context<Self>) -> bool {
        self.edit(|history| history.change(action), cx)
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        self.edit(History::undo, cx);
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        self.edit(History::redo, cx);
    }

    fn edit(&mut self, edit: impl FnOnce(&mut History) -> bool, cx: &mut Context<Self>) -> bool {
        let DocState::Ready(history) = &mut self.state else {
            return false;
        };
        if !edit(history) {
            return false;
        }
        self.revision += 1;
        self.save_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |doc, cx| doc.save(cx));
        }));
        cx.notify();
        true
    }

    /// A gesture or a text has begun: the board is not replaced under it.
    pub(super) fn hold(&mut self) {
        self.held += 1;
    }

    /// It has ended; what it changed, if anything, is in.
    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.held = self.held.saturating_sub(1);
        if self.held == 0 && std::mem::take(&mut self.reload_after) {
            self.file_changed(cx);
        }
    }

    fn is_dirty(&self) -> bool {
        self.saved != self.revision
    }

    /// The file holds something else than the app last saw. It is loaded,
    /// unless the board has changes of its own: then ours wins, and the
    /// next save writes over it. Version one: there is no merging, and no
    /// choice to make as there is for a note.
    fn file_changed(&mut self, cx: &mut Context<Self>) {
        if self.is_dirty() || matches!(self.state, DocState::Loading) {
            return;
        }
        if self.held == 0 {
            self.load(cx);
        } else {
            self.reload_after = true;
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let known = self.known.clone();
        let answer = self
            .writer
            .with_folder(self.root.clone(), move |folder| board_io::load(folder, &known));
        let revision = self.revision;
        cx.spawn(async move |this, cx| {
            let Ok(loaded) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| {
                // Changed meanwhile: ours wins, as above.
                if doc.revision == revision {
                    if doc.held == 0 {
                        doc.loaded(loaded, cx);
                    } else {
                        doc.reload_after = true;
                    }
                }
            });
        })
        .detach();
    }

    fn loaded(&mut self, loaded: Result<Board, FsError>, cx: &mut Context<Self>) {
        self.state = match loaded {
            Ok(board) => DocState::Ready(History::new(board)),
            Err(error) => {
                let reason = tree_model::error_text(&error);
                cx.emit(BoardEvent::LoadFailed(reason.clone()));
                DocState::Failed(reason)
            }
        };
        self.save_error = None;
        cx.notify();
    }

    /// Queues the board to be written now, if it changed.
    pub(in crate::shell) fn save(&mut self, cx: &mut Context<Self>) {
        self.save_timer = None;
        if !self.is_dirty() {
            return;
        }
        // Cheap: the copy shares the items.
        let Some(board) = self.board().cloned() else {
            return;
        };
        let known = self.known.clone();
        let revision = self.revision;
        let answer = self
            .writer
            .with_folder(self.root.clone(), move |folder| board_io::save(folder, &board, &known));
        cx.spawn(async move |this, cx| {
            let Ok(saved) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| doc.finish_save(revision, saved, cx));
        })
        .detach();
    }

    /// A failed save is tried again with the next change.
    fn finish_save(&mut self, revision: u64, saved: Result<(), FsError>, cx: &mut Context<Self>) {
        match saved {
            Ok(()) => {
                self.saved = self.saved.max(revision);
                self.save_error = None;
            }
            Err(error) => {
                let reason = tree_model::error_text(&error);
                // Said once per reason, not on every try.
                if self.save_error.as_ref() != Some(&reason) {
                    cx.emit(BoardEvent::SaveFailed(reason.clone()));
                }
                self.save_error = Some(reason);
            }
        }
    }
}
