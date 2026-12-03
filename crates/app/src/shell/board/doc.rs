//! A board of the open folder: loaded, undone, saved by itself, and
//! followed when its file changes, moves or goes. Every Storyboard pane
//! that shows this board shows this one.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use app_core::FsError;
use app_core::boards::{Board, History, board_file};
use gpui_kit::*;

use crate::board_io::{self, Disk, Known};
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

/// What a board tells the shell. Each says which file it is about.
#[derive(Clone, Debug)]
pub(in crate::shell) enum BoardEvent {
    LoadFailed { file: String, reason: String },
    SaveFailed { file: String, reason: String },
    /// The board is called `to` now: renamed here, or its file moved
    /// outside the app (followed with what is unsaved).
    Renamed { from: String, to: String },
    /// A rename here did not happen; the board keeps its name.
    RenameFailed { name: String, reason: String },
    /// Its file was removed outside the app, and nothing here was unsaved.
    Gone(String),
}

impl EventEmitter<BoardEvent> for BoardDoc {}

pub(in crate::shell) struct BoardDoc {
    /// The open folder the board belongs to.
    root: PathBuf,
    /// Its name: the file is `boards/<name>.json`.
    name: String,
    /// The name its file has as the writer's thread sees it: a rename there
    /// changes it once the files are renamed, so a save queued after a
    /// rename goes to the file the board is in, whether the rename worked
    /// or not (a failed one must not let it write over the board it would
    /// have taken the name of).
    on_disk: Arc<Mutex<String>>,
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
    pub(in crate::shell) fn new(root: PathBuf, name: String, writer: Rc<NoteWriter>, cx: &mut Context<Self>) -> Self {
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DISK_CHECK).await;
                let Ok((name, answer)) = this.update(cx, |doc: &mut Self, _| {
                    let (known, name) = (doc.known.clone(), doc.name.clone());
                    let looked = name.clone();
                    let answer = doc
                        .writer
                        .with_folder(doc.root.clone(), move |folder| Ok(board_io::look(folder, &looked, &known)));
                    (name, answer)
                }) else {
                    break;
                };
                if let Ok(Ok(disk)) = answer.await {
                    let _ = this.update(cx, |doc, cx| doc.looked(&name, disk, cx));
                }
            }
        });
        let mut doc = Self {
            root,
            on_disk: Arc::new(Mutex::new(name.clone())),
            name,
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

    /// The folder the board belongs to.
    pub(super) fn root(&self) -> &std::path::Path {
        &self.root
    }

    pub(in crate::shell) fn name(&self) -> &str {
        &self.name
    }

    /// The board's file, as messages name it.
    pub(in crate::shell) fn file(&self) -> String {
        board_file(&self.name).map_or_else(|_| self.name.clone(), |path| path.to_string())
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

    /// What a look at the file of the board `name` found.
    fn looked(&mut self, name: &str, disk: Disk, cx: &mut Context<Self>) {
        // Renamed meanwhile: about another file.
        if name != self.name {
            return;
        }
        match disk {
            Disk::Same => {}
            Disk::Changed => self.file_changed(cx),
            Disk::Moved(to) => {
                // What is unsaved goes with it, to the new file.
                let from = std::mem::replace(&mut self.name, to.clone());
                *self.on_disk.lock().unwrap_or_else(PoisonError::into_inner) = to.clone();
                cx.emit(BoardEvent::Renamed { from, to });
                cx.notify();
            }
            Disk::Gone => {
                // Unsaved work is never lost: the next save writes it back.
                if self.is_dirty() {
                    return;
                }
                self.file_changed(cx);
                cx.emit(BoardEvent::Gone(self.name.clone()));
            }
        }
    }

    /// Renames the board to `to`: its file and the text beside it, once
    /// what is unsaved of the board is written. Its saves go to the new
    /// file once the files are renamed; when the rename fails, the old name
    /// comes back and they stay with the old file. The caller has saved and
    /// closed the text beside it.
    pub(in crate::shell) fn rename(&mut self, to: String, cx: &mut Context<Self>) {
        self.save(cx);
        let from = std::mem::replace(&mut self.name, to.clone());
        let renamed = {
            let (from, to, on_disk) = (from.clone(), to.clone(), self.on_disk.clone());
            self.writer.with_folder(self.root.clone(), move |folder| {
                folder.rename_board(&from, &to)?;
                *on_disk.lock().unwrap_or_else(PoisonError::into_inner) = to;
                Ok(())
            })
        };
        cx.spawn(async move |this, cx| {
            let done = renamed.await;
            let _ = this.update(cx, |doc, cx| match done {
                Ok(Ok(())) => cx.emit(BoardEvent::Renamed { from, to }),
                Ok(Err(error)) => {
                    let reason = tree_model::error_text(&error);
                    // Unless another rename came in between.
                    if doc.name == to {
                        doc.name = from.clone();
                    }
                    cx.emit(BoardEvent::RenameFailed { name: from, reason });
                }
                Err(_) => {}
            });
        })
        .detach();
        cx.notify();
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
        let name = self.name.clone();
        let answer = self
            .writer
            .with_folder(self.root.clone(), move |folder| board_io::load(folder, &name, &known));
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
                cx.emit(BoardEvent::LoadFailed {
                    file: self.file(),
                    reason: reason.clone(),
                });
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
        let on_disk = self.on_disk.clone();
        let answer = self.writer.with_folder(self.root.clone(), move |folder| {
            // Where the file is when this runs: after a rename queued before.
            let name = on_disk.lock().unwrap_or_else(PoisonError::into_inner).clone();
            board_io::save(folder, &name, &board, &known)
        });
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
                    cx.emit(BoardEvent::SaveFailed {
                        file: self.file(),
                        reason: reason.clone(),
                    });
                }
                self.save_error = Some(reason);
            }
        }
    }
}
