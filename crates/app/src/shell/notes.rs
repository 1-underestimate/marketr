//! Notes panes: the open notes of each pane as tabs, and each note as an
//! editor with a rendered preview.
//!
//! A note is a Markdown or text file of the open folder. The file on disk
//! is the note: what is typed is saved a moment after typing pauses, through
//! `crate::note_io` (one writer thread, atomic replace, never over a change
//! made from outside). A note with unsaved text that changed on disk shows
//! both choices instead of picking one.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Editor, EditorState, InputEvent},
    text::TextView,
    v_flex,
};
use gpui_kit::*;

use app_core::RelPath;

use super::Shell;
use super::browser::PageTab;
use super::index::Index;
use super::overlays;
use crate::note_view::{self, LinkTarget};
use futures::channel::oneshot;

use crate::note_io::{Closed, Format, LoadError, Loaded, NoteId, NotePath, NoteWriter, OnDisk, Saved};
use crate::pane_state::{self, PaneKey};
use crate::panes::PaneKind;
use crate::persist::SavedNotes;
use crate::tabs::{self, TabSet};
use crate::tree_model;
use crate::ui;
use crate::viewer::{self, FileKind};

/// Quiet time after the last keystroke before the note is written.
const SAVE_DELAY: Duration = Duration::from_millis(800);
/// How often an open note looks at its file for changes from outside.
const DISK_CHECK: Duration = Duration::from_secs(2);
/// A tab that holds no note yet.
const EMPTY_TAB_TITLE: &str = "Notes";

/// How a note shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoteMode {
    /// The Markdown source, editable.
    Edit,
    /// The rendered note.
    Preview,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LoadState {
    Loading,
    Ready,
    Failed(String),
}

/// What is wrong between the note and its file, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trouble {
    /// The file changed on disk while the note has unsaved text.
    ChangedOnDisk,
    /// The file is gone (deleted, moved or renamed).
    Missing,
}

/// Whether a read of the note's file may replace its text: always for the
/// first read; for a reload (`shown`, the note had loaded) only while
/// nothing was typed since it was asked for at edit count `asked`.
fn applies_reload(shown: bool, asked: u64, revision: u64) -> bool {
    !shown || asked == revision
}

/// Why a note in trouble cannot be saved, as part of a sentence.
fn trouble_phrase(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::ChangedOnDisk => "it changed on disk while it has unsaved text",
        Trouble::Missing => "its file was deleted, moved or renamed outside the app",
    }
}

/// What a note tells the shell.
#[derive(Clone, Debug)]
pub(super) enum NoteEvent {
    /// The note's text is on disk.
    Saved,
    SaveFailed(String),
    /// The note and its file disagree; the user has to choose.
    Trouble(&'static str),
    /// A link to a note or a file was clicked: the target as written.
    OpenLink(String),
    /// A link to a web page was clicked.
    OpenUrl(String),
    /// A note was picked by its path (a backlink).
    OpenNote(String),
}

impl EventEmitter<NoteEvent> for NoteDoc {}

/// One open note: its file, its editor and its saving.
pub(super) struct NoteDoc {
    id: NoteId,
    /// The open folder the note belongs to.
    root: PathBuf,
    /// Path inside the open folder, with forward slashes.
    rel: String,
    name: String,
    abs: PathBuf,
    markdown: bool,
    /// The file need not exist: the note starts empty, in its source, and
    /// the file is created with the first text (the text beside a board).
    optional: bool,
    /// The file has been read or written; false while an optional one is
    /// still to be created.
    exists: bool,
    writer: Rc<NoteWriter>,
    /// The notes index, for what links here.
    index: Entity<Index>,
    editor: Entity<EditorState>,
    /// What the preview renders, and the edit count it was made at.
    preview: Option<(u64, SharedString)>,
    load: LoadState,
    format: Format,
    mode: NoteMode,
    /// Counts edits; `saved` is the count the file on disk holds.
    revision: u64,
    saved: u64,
    trouble: Option<Trouble>,
    /// Why the last save failed.
    save_error: Option<String>,
    /// The pause before a save; a new edit replaces it.
    save_timer: Option<Task<()>>,
    /// The editor takes the keyboard once the text is in (a note just made
    /// to be written in).
    focus_when_loaded: bool,
    /// A line (from 0) to show with the cursor at its start once the text
    /// is in (a note Search Everything found at that line).
    line_when_loaded: Option<usize>,
    _watch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl NoteDoc {
    fn new(
        folder: &str,
        rel: &str,
        optional: bool,
        writer: Rc<NoteWriter>,
        index: Entity<Index>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
        let abs = std::path::Path::new(folder).join(rel);
        let id = NoteId::next();
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .soft_wrap(true)
                .placeholder("Start writing...")
        });
        let subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::on_editor_event),
            // Backlinks change when other notes do.
            cx.observe(&index, |_, _, cx| cx.notify()),
        ];
        // Looks at the file now and then: a note without unsaved text
        // follows a change made from outside; one with unsaved text says so.
        let watch = cx.spawn_in(window, {
            let writer = writer.clone();
            async move |this, cx| {
                loop {
                    cx.background_executor().timer(DISK_CHECK).await;
                    // Where the note is now: it may have been renamed.
                    let Ok(path) = this.update(cx, |doc, _| doc.place()) else {
                        break;
                    };
                    let Ok(state) = writer.check(id, path).await else {
                        break;
                    };
                    let alive = this.update_in(cx, |doc, window, cx| doc.on_disk(state, window, cx));
                    if alive.is_err() {
                        break;
                    }
                }
            }
        });
        let mut doc = Self {
            id,
            root: PathBuf::from(folder),
            rel: rel.to_string(),
            markdown: viewer::classify(&name) == FileKind::Markdown,
            name,
            abs,
            optional,
            exists: !optional,
            writer,
            index,
            editor,
            preview: None,
            load: LoadState::Loading,
            format: Format::default(),
            mode: NoteMode::Preview,
            revision: 0,
            saved: 0,
            trouble: None,
            save_error: None,
            save_timer: None,
            focus_when_loaded: false,
            line_when_loaded: None,
            _watch: watch,
            _subscriptions: subscriptions,
        };
        doc.reload(window, cx);
        doc
    }

    pub(super) fn rel(&self) -> &str {
        &self.rel
    }

    /// The note's text as it is in the editor.
    pub(super) fn text(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }

    /// Where the note's file is, for the writer.
    fn place(&self) -> NotePath {
        NotePath::new(self.root.clone(), self.rel.clone())
    }

    /// The tab's name: the file name, without `.md`.
    fn title(&self) -> String {
        match self.name.rsplit_once('.') {
            Some((stem, _)) if self.markdown && !stem.is_empty() => stem.to_string(),
            _ => self.name.clone(),
        }
    }

    fn is_dirty(&self) -> bool {
        self.saved != self.revision
    }

    pub(super) fn mode(&self) -> NoteMode {
        self.mode
    }

    pub(super) fn toggle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = match self.mode {
            NoteMode::Edit => NoteMode::Preview,
            NoteMode::Preview => NoteMode::Edit,
        };
        if self.mode == NoteMode::Edit {
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    /// Shows the source with the keyboard in it.
    fn focus_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = NoteMode::Edit;
        self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
    }

    /// The editor takes the keyboard as soon as the note has loaded, or at
    /// once if it has: for a note just created to be written in.
    pub(super) fn focus_once_loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.load == LoadState::Ready {
            self.focus_editor(window, cx);
        } else {
            self.focus_when_loaded = true;
        }
    }

    /// Shows the source with the cursor at the start of `line` (from 0) and
    /// that line in view; once the text is in, for a note still loading.
    pub(super) fn reveal_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.load != LoadState::Ready {
            self.line_when_loaded = Some(line);
            return;
        }
        self.mode = NoteMode::Edit;
        let at = gpui_kit::component::input::Position::new(u32::try_from(line).unwrap_or(u32::MAX), 0);
        self.editor.update(cx, |editor, cx| editor.set_cursor_position(at, window, cx));
        // The editor scrolls to its cursor only once it has been laid out,
        // which a source just shown has not: again after the next frames.
        let editor = self.editor.downgrade();
        window.on_next_frame(move |window, cx| {
            let _ = editor.update(cx, |editor, cx| editor.set_cursor_position(at, window, cx));
            let editor = editor.clone();
            window.on_next_frame(move |window, cx| {
                let _ = editor.update(cx, |editor, cx| editor.set_cursor_position(at, window, cx));
            });
        });
        cx.notify();
    }

    /// Reads the file again and shows it, dropping unsaved text. Text
    /// typed while it is read is not dropped: see `loaded`.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.writer.load(self.id, self.place());
        let asked = self.revision;
        cx.spawn_in(window, async move |this, cx| {
            let Ok(loaded) = answer.await else {
                return;
            };
            let _ = this.update_in(cx, |doc, window, cx| doc.loaded(loaded, asked, window, cx));
        })
        .detach();
    }

    /// The file as read, for the text at edit count `asked`.
    fn loaded(&mut self, loaded: Result<Loaded, LoadError>, asked: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !applies_reload(self.load == LoadState::Ready, asked, self.revision) {
            // Typed while the file was read: the text stays, and the note
            // says the file changed, with both ways out.
            let trouble = if self.abs.is_file() {
                Trouble::ChangedOnDisk
            } else {
                Trouble::Missing
            };
            self.set_trouble(trouble, cx);
            return;
        }
        let focus = std::mem::take(&mut self.focus_when_loaded);
        let loaded = match loaded {
            // Nothing there yet: an empty note, which the first save creates.
            Err(_) if self.optional && !self.abs.exists() => {
                self.exists = false;
                self.writer.adopt(self.id, self.place());
                Ok(Loaded {
                    text: String::new(),
                    format: Format::default(),
                })
            }
            loaded => {
                self.exists = true;
                loaded
            }
        };
        match loaded {
            Ok(loaded) => {
                let first = self.load != LoadState::Ready;
                // An empty note is one to write in; one with text, to read.
                if first {
                    self.mode = if self.optional || loaded.text.trim().is_empty() {
                        NoteMode::Edit
                    } else {
                        NoteMode::Preview
                    };
                }
                self.format = loaded.format;
                // Silent: no change event, so this is not an edit.
                self.editor
                    .update(cx, |editor, cx| editor.set_value(loaded.text, window, cx));
                self.load = LoadState::Ready;
                self.preview = None;
                self.saved = self.revision;
                self.trouble = None;
                self.save_error = None;
                self.save_timer = None;
                if focus {
                    self.focus_editor(window, cx);
                }
                if let Some(line) = self.line_when_loaded.take() {
                    self.reveal_line(line, window, cx);
                }
            }
            Err(LoadError::TooLarge(bytes)) => {
                self.load = LoadState::Failed(format!(
                    "This file is {}; notes bigger than {} are not opened here.",
                    viewer::format_size(bytes),
                    viewer::format_size(crate::note_io::MAX_NOTE_BYTES)
                ));
            }
            // The reason is a sentence of its own (missing, not UTF-8...).
            Err(LoadError::Failed(reason)) => self.load = LoadState::Failed(reason),
        }
        cx.notify();
    }

    fn on_editor_event(
        &mut self,
        _: &Entity<EditorState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) && self.load == LoadState::Ready {
            self.revision += 1;
            self.save_later(cx);
            cx.notify();
        }
    }

    /// Saves once typing has paused.
    fn save_later(&mut self, cx: &mut Context<Self>) {
        self.save_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |doc, cx| doc.save(false, cx));
        }));
    }

    /// Queues the note's text to be written. `force` writes over a change
    /// made from outside (the user chose to keep their text).
    pub(super) fn save(&mut self, force: bool, cx: &mut Context<Self>) {
        self.save_timer = None;
        if self.load != LoadState::Ready {
            return;
        }
        if !force && (!self.is_dirty() || self.trouble.is_some()) {
            return;
        }
        let revision = self.revision;
        let text = self.editor.read(cx).value().to_string();
        // Typed and taken back before there was a file: none is needed.
        if !self.exists && text.is_empty() {
            self.saved = revision;
            return;
        }
        let answer = self.writer.save(self.id, self.place(), text, self.format, force);
        cx.spawn(async move |this, cx| {
            let Ok(saved) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| doc.finish_save(revision, saved, cx));
        })
        .detach();
    }

    fn finish_save(&mut self, revision: u64, saved: Saved, cx: &mut Context<Self>) {
        match saved {
            Saved::Written => {
                self.saved = self.saved.max(revision);
                self.exists = true;
                self.trouble = None;
                self.save_error = None;
                cx.emit(NoteEvent::Saved);
            }
            Saved::Conflict => {
                let trouble = if self.abs.is_file() {
                    Trouble::ChangedOnDisk
                } else {
                    Trouble::Missing
                };
                self.set_trouble(trouble, cx);
            }
            Saved::Failed(reason) => {
                // Said once per failure reason, not on every retry.
                if self.save_error.as_deref() != Some(reason.as_str()) {
                    cx.emit(NoteEvent::SaveFailed(reason.clone()));
                }
                self.save_error = Some(reason);
            }
        }
        cx.notify();
    }

    /// The periodic look at the file.
    fn on_disk(&mut self, state: OnDisk, window: &mut Window, cx: &mut Context<Self>) {
        if self.load != LoadState::Ready {
            return;
        }
        match state {
            OnDisk::Same => {}
            // Nothing of the user's is at stake: follow the file.
            OnDisk::Changed if !self.is_dirty() => self.reload(window, cx),
            OnDisk::Changed => self.set_trouble(Trouble::ChangedOnDisk, cx),
            // Not created yet.
            OnDisk::Missing if !self.exists => {}
            OnDisk::Missing => self.set_trouble(Trouble::Missing, cx),
        }
    }

    /// Marks the note as disagreeing with its file, and says so once.
    fn set_trouble(&mut self, trouble: Trouble, cx: &mut Context<Self>) {
        if self.trouble == Some(trouble) {
            return;
        }
        self.trouble = Some(trouble);
        cx.emit(NoteEvent::Trouble(match trouble {
            Trouble::ChangedOnDisk => "changed on disk while it has unsaved text",
            Trouble::Missing => "was deleted, moved or renamed outside the app",
        }));
        cx.notify();
    }

    /// The note's file is at `rel` now (renamed or moved in the file
    /// tree): the note follows it and goes on saving there.
    fn relocate(&mut self, folder: &str, rel: &str, cx: &mut Context<Self>) {
        self.root = PathBuf::from(folder);
        self.rel = rel.to_string();
        self.name = rel.rsplit('/').next().unwrap_or(rel).to_string();
        self.abs = std::path::Path::new(folder).join(rel);
        self.markdown = viewer::classify(&self.name) == FileKind::Markdown;
        self.writer.adopt(self.id, self.place());
        // Found again; a change made from outside still waits for the user.
        if self.trouble == Some(Trouble::Missing) {
            self.trouble = None;
        }
        if self.is_dirty() {
            self.save_later(cx);
        }
        cx.notify();
    }

    /// Before the note's file goes to the trash: unsaved text is written
    /// now. The answer is `Ok` once the text is on disk (or nothing was
    /// unsaved), else why it is not (it changed on disk, its file is gone,
    /// a save failed): then the file must not go.
    fn save_first(&mut self, cx: &mut Context<Self>) -> Task<Result<(), String>> {
        self.save_timer = None;
        if self.load != LoadState::Ready || !self.is_dirty() {
            return Task::ready(Ok(()));
        }
        if let Some(trouble) = self.trouble {
            return Task::ready(Err(trouble_phrase(trouble).to_string()));
        }
        let revision = self.revision;
        let text = self.text(cx);
        // Typed and taken back before there was a file: none is needed.
        if !self.exists && text.is_empty() {
            self.saved = revision;
            return Task::ready(Ok(()));
        }
        let answer = self.writer.save(self.id, self.place(), text, self.format, false);
        cx.spawn(async move |this, cx| {
            let saved = answer
                .await
                .unwrap_or_else(|_| Saved::Failed("the note writer stopped".to_string()));
            let _ = this.update(cx, |doc, cx| doc.finish_save(revision, saved.clone(), cx));
            match saved {
                Saved::Written => Ok(()),
                Saved::Conflict => Err("it changed on disk".to_string()),
                Saved::Failed(reason) => Err(reason),
            }
        })
    }

    /// The note's file went to the trash: nothing more is written to it.
    /// Text typed after its last save is kept in a new file beside it (see
    /// `close`).
    fn discard(&mut self, cx: &mut Context<Self>) -> Option<oneshot::Receiver<Closed>> {
        let why = format!("its file went to the {}", tree_model::trash_place());
        self.close_as(Some(why), cx)
    }

    /// The note is closing. Unsaved text is written to its file; when the
    /// file cannot take it (it changed on disk, it is gone, the save
    /// fails), to a new file beside it, `<name> (unsaved <time>).md`
    /// (`NoteWriter::close`). `None` when nothing was unsaved; else the
    /// answer says where the text went.
    fn close(&mut self, cx: &mut Context<Self>) -> Option<oneshot::Receiver<Closed>> {
        self.close_as(None, cx)
    }

    fn close_as(&mut self, gone: Option<String>, cx: &mut Context<Self>) -> Option<oneshot::Receiver<Closed>> {
        self.save_timer = None;
        let text = self.text(cx);
        // Typed and taken back before there was a file: nothing to keep.
        let unsaved = self.load == LoadState::Ready && self.is_dirty() && (self.exists || !text.is_empty());
        if !unsaved {
            self.writer.forget(self.id);
            return None;
        }
        // In the writer's hands now; it forgets the note after.
        self.saved = self.revision;
        Some(self.writer.close(self.id, self.place(), text, self.format, gone))
    }

    /// The source text with a task's `[ ]` or `[x]` replaced. `marker` is
    /// a range in the text the preview rendered, which differs from the
    /// source where wikilinks or frontmatter were rewritten: the marker is
    /// found again in the source by its line.
    fn toggle_task(
        &mut self,
        marker: std::ops::Range<usize>,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut text = self.editor.read(cx).value().to_string();
        let shown = match &self.preview {
            Some((revision, shown)) if *revision == self.revision => shown.to_string(),
            _ => text.clone(),
        };
        let Some(marker) = note_view::source_marker(&shown, &text, marker) else {
            return;
        };
        text.replace_range(marker, if checked { "[x]" } else { "[ ]" });
        // Kept in the undo history, and counted as an edit so it is saved.
        self.editor
            .update(cx, |editor, cx| editor.replace_all(text, window, cx));
        self.revision += 1;
        self.save_later(cx);
        cx.notify();
    }

    fn status(&self) -> &'static str {
        match (&self.load, self.trouble, &self.save_error) {
            (LoadState::Ready, None, Some(_)) => "Not saved",
            (LoadState::Ready, None, None) if self.is_dirty() => "Saving...",
            (LoadState::Ready, None, None) if !self.exists => "",
            (LoadState::Ready, None, None) => "Saved",
            _ => "",
        }
    }

    /// The band that says the note and its file disagree, with both ways
    /// out.
    fn render_trouble(&self, trouble: Trouble, cx: &mut Context<Self>) -> impl IntoElement {
        let warning = cx.theme().warning;
        let (text, keep) = match trouble {
            Trouble::ChangedOnDisk => (
                "This file changed on disk while you have unsaved text.",
                "Keep mine",
            ),
            Trouble::Missing => (
                "This file was deleted, moved or renamed.",
                "Save it here again",
            ),
        };
        let reload = (trouble == Trouble::ChangedOnDisk).then(|| {
            Button::new("note-reload")
                .outline()
                .xsmall()
                .label("Load the file")
                .on_click(cx.listener(|doc, _, window, cx| doc.reload(window, cx)))
        });
        h_flex()
            .flex_none()
            .px_3()
            .py_1()
            .gap_2()
            .items_center()
            .bg(warning.opacity(0.18))
            .text_xs()
            .child(div().flex_1().min_w_0().child(text))
            .children(reload)
            .child(
                Button::new("note-keep")
                    .outline()
                    .xsmall()
                    .label(keep)
                    .on_click(cx.listener(|doc, _, _, cx| doc.save(true, cx))),
            )
    }

    fn render_message(&self, text: impl Into<SharedString>, cx: &App) -> AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text.into())
            .into_any_element()
    }

    /// A link in the preview was clicked.
    fn link_clicked(&mut self, url: &str, cx: &mut Context<Self>) {
        match note_view::link_target(url) {
            LinkTarget::Note { target, .. } => cx.emit(NoteEvent::OpenLink(target)),
            LinkTarget::Web(url) => cx.emit(NoteEvent::OpenUrl(url)),
            LinkTarget::Nothing => {}
        }
    }

    /// The notes that link here, each with the line of its link; a click
    /// opens that note. `None` when nothing links here.
    fn render_backlinks(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let path = RelPath::new(&self.rel).ok()?;
        let links = self.index.read(cx).vault().backlinks(&path);
        if links.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (muted, border, hover) = (theme.muted_foreground, theme.border, theme.muted.opacity(0.4));
        let heading = match links.len() {
            1 => "1 link to this note".to_string(),
            count => format!("{count} links to this note"),
        };
        let mut list = v_flex()
            .mt_8()
            .pt_3()
            .gap_1()
            .border_t_1()
            .border_color(border)
            .child(div().pb_1().text_xs().text_color(muted).child(heading));
        for (index, link) in links.into_iter().enumerate() {
            let from = link.from.to_string();
            list = list.child(
                v_flex()
                    .id(("backlink", index))
                    .px_2()
                    .py_1()
                    .rounded(px(ui::ROW_RADIUS))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(NoteEvent::OpenNote(from.clone()))))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(link.from_title))
                    .child(div().text_xs().text_color(muted).child(link.context)),
            );
        }
        Some(list.into_any_element())
    }

    fn render_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let text = self.editor.read(cx).value();
        if text.trim().is_empty() {
            return self.render_message("This note is empty. Press Ctrl+E to write.", cx);
        }
        let backlinks = self.render_backlinks(cx);
        let content = if self.markdown {
            // Wikilinks made into links, the frontmatter left out; made
            // again only when the text changed.
            let shown = match &self.preview {
                Some((revision, shown)) if *revision == self.revision => shown.clone(),
                _ => {
                    let parsed = app_core::parse_note(&text);
                    let shown: SharedString = note_view::preview_markdown(&text, &parsed).into();
                    self.preview = Some((self.revision, shown.clone()));
                    shown
                }
            };
            let doc = cx.entity().downgrade();
            let clicked = doc.clone();
            // The id carries the path, so another note starts with fresh
            // scroll and selection state.
            TextView::markdown(SharedString::from(format!("note-preview-{}", self.rel)), shown)
                .selectable(true)
                .on_link_click(move |url, _, _, cx| {
                    let url = url.to_string();
                    let _ = clicked.update(cx, |doc, cx| doc.link_clicked(&url, cx));
                })
                .on_task_toggle(move |event, window, cx| {
                    let (marker, checked) = (event.marker_range(), event.checked());
                    let _ = doc.update(cx, |doc, cx| doc.toggle_task(marker, checked, window, cx));
                })
                .into_any_element()
        } else {
            let mut lines = v_flex().w_full().text_sm();
            for line in text.lines() {
                // An empty line still takes a line's height.
                lines = lines.child(div().min_h(px(20.)).child(line.to_string()));
            }
            lines.into_any_element()
        };
        div()
            .id(SharedString::from(format!("note-scroll-{}", self.rel)))
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(px(ui::NOTE_MAX_WIDTH))
                    .mx_auto()
                    .px(px(ui::NOTE_PADDING_X))
                    .py(px(ui::NOTE_PADDING_Y))
                    .child(content)
                    .children(backlinks),
            )
            .into_any_element()
    }

    fn render_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let font = cx.theme().font_family.clone();
        div()
            .size_full()
            .child(
                div()
                    .size_full()
                    .max_w(px(ui::NOTE_MAX_WIDTH))
                    .mx_auto()
                    .px(px(ui::NOTE_PADDING_X - ui::NOTE_EDITOR_INSET))
                    .child(
                        Editor::new(&self.editor)
                            .appearance(false)
                            .bordered(false)
                            .h(relative(1.))
                            // Prose, not code: the text font, a little larger.
                            .font_family(font)
                            .text_size(px(ui::NOTE_TEXT_SIZE)),
                    ),
            )
            .into_any_element()
    }
}

impl Render for NoteDoc {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let body = match &self.load {
            LoadState::Loading => self.render_message("Loading...", cx),
            LoadState::Failed(reason) => self.render_message(reason.clone(), cx),
            LoadState::Ready => match self.mode {
                NoteMode::Edit => self.render_editor(cx),
                NoteMode::Preview => self.render_preview(cx),
            },
        };
        let trouble = self.trouble.map(|trouble| self.render_trouble(trouble, cx).into_any_element());
        let error = self.save_error.clone().map(|reason| {
            div()
                .flex_none()
                .px_3()
                .py_1()
                .text_xs()
                .text_color(danger)
                .child(format!("Could not save. {reason} Your text is kept here; it is tried again on the next edit."))
        });
        v_flex()
            .size_full()
            // Where the note is and whether it is saved: one quiet line.
            .child(
                h_flex()
                    .flex_none()
                    .h(px(ui::NOTE_HEADER_HEIGHT))
                    .px_3()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.rel.clone()),
                    )
                    .child(div().flex_none().child(self.status())),
            )
            .children(trouble)
            .children(error)
            .child(div().flex_1().min_h_0().child(body))
    }
}

pub(super) struct OpenNote {
    doc: Entity<NoteDoc>,
    /// Told where a closing note's unsaved text went.
    shell: WeakEntity<Shell>,
    /// Redraws the shell when the note changes (its tab shows unsaved
    /// text), and hears what it reports.
    _subscriptions: [Subscription; 2],
}

impl OpenNote {
    pub(super) fn view(&self) -> Entity<NoteDoc> {
        self.doc.clone()
    }

    /// Closes the note (see `NoteDoc::close`); where unsaved text that
    /// its file could not take went is said in the log and a notification.
    pub(super) fn close(&self, cx: &mut App) {
        let rel = self.doc.read(cx).rel().to_string();
        let answer = self.doc.update(cx, |doc, cx| doc.close(cx));
        report_closed(self.shell.clone(), rel, answer, cx);
    }

    /// The note's file went to the trash (see `NoteDoc::discard`).
    fn discard(&self, cx: &mut App) {
        let rel = self.doc.read(cx).rel().to_string();
        let answer = self.doc.update(cx, |doc, cx| doc.discard(cx));
        report_closed(self.shell.clone(), rel, answer, cx);
    }
}

/// Hands where a closed note's text went to the shell once the writer has
/// answered. A writer that stopped (the app is going) answers nothing.
fn report_closed(shell: WeakEntity<Shell>, rel: String, answer: Option<oneshot::Receiver<Closed>>, cx: &mut App) {
    let Some(answer) = answer else {
        return;
    };
    cx.spawn(async move |cx| {
        let Ok(closed) = answer.await else {
            return;
        };
        let _ = shell.update(cx, |shell, cx| shell.note_closed(&rel, closed, cx));
    })
    .detach();
}

/// The sentence that says where a closed note's unsaved text went, and
/// whether it is lost; `None` when it is in its own file. `open`: the
/// folder open now, so a copy inside it is named by its path there.
fn closed_message(rel: &str, closed: Closed, open: Option<&std::path::Path>) -> Option<(String, bool)> {
    match closed {
        Closed::Saved => None,
        Closed::Kept { root, rel: kept, why } => {
            let place = if open == Some(root.as_path()) {
                kept
            } else {
                root.join(&kept).display().to_string()
            };
            Some((
                format!("Could not save {rel}: {why}. Its unsaved text is in \u{201c}{place}\u{201d}."),
                false,
            ))
        }
        Closed::Lost { why } => Some((format!("Could not save {rel}: {why}. Its unsaved text is lost."), true)),
    }
}

/// The open notes of every Notes pane.
pub(super) struct Notes {
    writer: Rc<NoteWriter>,
    /// The tabs of each Notes pane, by (section id, pane id).
    tabs: HashMap<(u32, u32), TabSet>,
    /// The tabs that hold a note, by (section id, pane id, tab id).
    docs: HashMap<(u32, u32, usize), OpenNote>,
    /// Notes from the saved layout, opened once the folder has opened and
    /// their files are found; saved with the layout as they were until
    /// then.
    restore: Vec<SavedNotes>,
    /// The look for the saved notes' files is under way.
    restoring: bool,
    /// The folder the open notes belong to, as last seen.
    folder: Option<String>,
    /// What closed notes left unsaved and where it went, to be shown as
    /// notifications with the next frame (which has the window); `true`
    /// when the text is lost.
    notices: Vec<(String, bool)>,
}

impl Notes {
    /// `restore`: the notes that were open when the layout was saved.
    pub(super) fn new(restore: Vec<SavedNotes>) -> Self {
        Self {
            writer: Rc::new(NoteWriter::spawn()),
            tabs: HashMap::new(),
            docs: HashMap::new(),
            restore,
            restoring: false,
            folder: None,
            notices: Vec::new(),
        }
    }

    /// The thread that writes the folder's files.
    pub(super) fn writer(&self) -> Rc<NoteWriter> {
        self.writer.clone()
    }
}

impl Shell {
    /// Keeps the tabs in step with the panes: every Notes pane has tabs,
    /// from one empty tab on, and a note whose pane or tab is gone is saved
    /// and closed. The first call also opens the notes of the saved layout.
    /// Called at the start of a frame.
    pub(super) fn sync_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Another folder: the open notes are paths inside the old one. They
        // are saved and closed, and every Notes pane starts over.
        let folder = self.file_tree.read(cx).folder().map(str::to_string);
        if self.notes.folder != folder {
            if self.notes.folder.is_some() {
                let closing: Vec<OpenNote> = self.notes.docs.drain().map(|(_, open)| open).collect();
                for open in closing {
                    open.close(cx);
                }
                for tabs in self.notes.tabs.values_mut() {
                    *tabs = TabSet::new();
                }
                self.notes.restore.clear();
            }
            self.notes.folder = folder;
        }
        let panes: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let id = section.id;
                section
                    .panes
                    .leaf_ids()
                    .into_iter()
                    .filter(|pane| section.panes.kind_of(*pane) == Some(PaneKind::Notes))
                    .map(move |pane| (id, pane))
            })
            .collect();
        self.notes.tabs.retain(|key, _| panes.contains(key));
        for key in &panes {
            self.notes.tabs.entry(*key).or_default();
        }
        let gone: Vec<(u32, u32, usize)> = self
            .notes
            .docs
            .keys()
            .filter(|key| {
                !self
                    .notes
                    .tabs
                    .get(&(key.0, key.1))
                    .is_some_and(|tabs| tabs.contains(key.2))
            })
            .copied()
            .collect();
        for key in gone {
            if let Some(open) = self.notes.docs.remove(&key) {
                open.close(cx);
            }
        }
        // What closed notes left unsaved, said where the window is.
        for (text, lost) in std::mem::take(&mut self.notes.notices) {
            window.defer(cx, move |window, cx| {
                if lost {
                    overlays::notify_error(text, window, cx);
                } else {
                    overlays::notify_warning(text, window, cx);
                }
            });
        }
        // The saved notes open once their folder has opened: a drive that
        // is slow to come, or not there at all, keeps them for later
        // instead of losing them from the layout.
        if !self.notes.restore.is_empty() && !self.notes.restoring && self.file_tree.read(cx).is_open() {
            self.find_saved_notes(window, cx);
        }
    }

    /// Looks for the saved notes' files off the UI thread, so a slow or
    /// sleeping drive does not hold the window, then opens the ones there.
    /// Until then the layout saves them as they were (`saved_notes`).
    fn find_saved_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            return;
        };
        self.notes.restoring = true;
        let rels: Vec<String> = self
            .notes
            .restore
            .iter()
            .flat_map(|entry| entry.files.iter().cloned())
            .collect();
        let task = cx.background_spawn({
            let folder = folder.clone();
            async move {
                rels.into_iter()
                    .filter(|rel| std::path::Path::new(&folder).join(rel).is_file())
                    .collect::<HashSet<String>>()
            }
        });
        cx.spawn_in(window, async move |shell, cx| {
            let found = task.await;
            let _ = shell.update_in(cx, |shell, window, cx| {
                shell.notes.restoring = false;
                // Another folder meanwhile: they went with the old one.
                if shell.file_tree.read(cx).folder() != Some(folder.as_str()) || shell.notes.restore.is_empty() {
                    return;
                }
                // Opening what the saved layout lists is no change of the
                // user's: a layout that was as saved stays so.
                let unchanged = shell.layout_unchanged(cx);
                let saved = std::mem::take(&mut shell.notes.restore);
                shell.restore_notes(saved, &found, window, cx);
                if unchanged {
                    shell.mark_saved(cx);
                }
            });
        })
        .detach();
    }

    /// Opens the notes of the saved layout in their panes, as they were.
    /// A pane that is no longer a Notes pane, and a file not `found`, are
    /// skipped.
    fn restore_notes(&mut self, saved: Vec<SavedNotes>, found: &HashSet<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            return;
        };
        for entry in saved {
            let key = (entry.section, entry.pane);
            if !self.notes.tabs.contains_key(&key) {
                continue;
            }
            let mut showing = None;
            for (index, rel) in entry.files.iter().enumerate() {
                if !found.contains(rel) {
                    continue;
                }
                let Some(tabs) = self.notes.tabs.get_mut(&key) else {
                    break;
                };
                // The pane's first, empty tab takes the first note.
                let first = !self.notes.docs.keys().any(|doc| (doc.0, doc.1) == key);
                let tab = if first { Some(tabs.active()) } else { tabs.add() };
                let Some(tab) = tab else {
                    break;
                };
                self.insert_note((key.0, key.1, tab), &folder, rel, window, cx);
                if index <= entry.active {
                    showing = Some(tab);
                }
            }
            if let (Some(tab), Some(tabs)) = (showing, self.notes.tabs.get_mut(&key)) {
                tabs.activate(tab);
            }
        }
        cx.notify();
    }

    /// Where `rel` is after `from` became `to`: itself, or inside it.
    fn renamed_path(rel: &str, from: &str, to: &str) -> Option<String> {
        if rel == from {
            return Some(to.to_string());
        }
        let inside = rel.strip_prefix(from)?.strip_prefix('/')?;
        Some(format!("{to}/{inside}"))
    }

    /// The file tree renamed or moved `from` to `to` (a file or a folder):
    /// the open notes there follow.
    pub(super) fn notes_renamed(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            return;
        };
        for open in self.notes.docs.values() {
            let moved = Self::renamed_path(open.doc.read(cx).rel(), from, to);
            if let Some(rel) = moved {
                open.doc.update(cx, |doc, cx| doc.relocate(&folder, &rel, cx));
            }
        }
        cx.notify();
    }

    /// The file tree is about to move `path` (a file or a folder) to the
    /// trash: the open notes under it are saved first, and the trash waits
    /// for them. A note that cannot be saved (it changed on disk, its file
    /// is gone, a save failed) stops it with a notification that says why,
    /// and nothing goes.
    pub(super) fn trash_when_saved(&mut self, path: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        let target = path.to_string();
        let docs: Vec<Entity<NoteDoc>> = self
            .notes
            .docs
            .values()
            .map(|open| open.doc.clone())
            .filter(|doc| Self::renamed_path(doc.read(cx).rel(), &target, &target).is_some())
            .collect();
        let saves: Vec<(String, Task<Result<(), String>>)> = docs
            .into_iter()
            .map(|doc| {
                let rel = doc.read(cx).rel().to_string();
                (rel, doc.update(cx, |doc, cx| doc.save_first(cx)))
            })
            .collect();
        cx.spawn_in(window, async move |shell, cx| {
            let mut problems = Vec::new();
            for (rel, save) in saves {
                if let Err(why) = save.await {
                    problems.push(format!("{rel}: {why}"));
                }
            }
            let _ = shell.update_in(cx, |shell, window, cx| {
                if problems.is_empty() {
                    shell
                        .file_tree
                        .update(cx, |tree, cx| tree.trash_saved(&path, window, cx));
                    return;
                }
                shell.file_tree.update(cx, |tree, _| tree.trash_refused(&path));
                let text = format!(
                    "Nothing was moved to the {}. An open note there could not be saved first ({}). \
                     Choose what to keep in the note, then try again.",
                    tree_model::trash_place(),
                    problems.join("; ")
                );
                shell.log_warning(&text, cx);
                overlays::notify_error(text, window, cx);
            });
        })
        .detach();
    }

    /// The file tree moved `path` to the trash (a file or a folder): the
    /// notes there close. Their tabs close too, except a pane's last one,
    /// which stays as an empty tab. Text typed after `trash_when_saved`
    /// saved it is kept in a new file (see `NoteDoc::discard`).
    pub(super) fn notes_trashed(&mut self, path: &str, cx: &mut Context<Self>) {
        let gone: Vec<(u32, u32, usize)> = self
            .notes
            .docs
            .iter()
            .filter(|(_, open)| Self::renamed_path(open.doc.read(cx).rel(), path, path).is_some())
            .map(|(key, _)| *key)
            .collect();
        for key in gone {
            if let Some(open) = self.notes.docs.remove(&key) {
                open.discard(cx);
            }
            if let Some(tabs) = self.notes.tabs.get_mut(&(key.0, key.1)) {
                tabs.close(key.2);
            }
        }
        cx.notify();
    }

    /// The open notes as they are saved with the layout: per Notes pane,
    /// the files in tab order and which one shows.
    pub(super) fn saved_notes(&self, cx: &App) -> Vec<SavedNotes> {
        let mut saved: Vec<SavedNotes> = self
            .notes
            .tabs
            .iter()
            .filter_map(|(key, tabs)| {
                let mut active = 0;
                let mut files = Vec::new();
                for tab in tabs.ids() {
                    if let Some(open) = self.notes.docs.get(&(key.0, key.1, *tab)) {
                        if *tab == tabs.active() {
                            active = files.len();
                        }
                        files.push(open.doc.read(cx).rel().to_string());
                    }
                }
                (!files.is_empty()).then(|| SavedNotes {
                    section: key.0,
                    pane: key.1,
                    files,
                    active,
                })
            })
            .collect();
        // Saved notes still waiting for their folder: kept as they were,
        // so a save meanwhile writes them back unchanged.
        for entry in &self.notes.restore {
            if !saved.iter().any(|open| (open.section, open.pane) == (entry.section, entry.pane)) {
                saved.push(entry.clone());
            }
        }
        // A stable order, so an unchanged layout saves as the same text.
        saved.sort_by_key(|entry| (entry.section, entry.pane));
        saved
    }

    /// Creates the note for `rel` and puts it in the tab `key`.
    fn insert_note(
        &mut self,
        key: (u32, u32, usize),
        folder: &str,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.open_note_doc(folder, rel, false, window, cx);
        self.notes.docs.insert(key, open);
    }

    /// Opens the note at `rel` and hears what it reports. `optional`: the
    /// file need not exist (see `NoteDoc`).
    pub(super) fn open_note_doc(
        &mut self,
        folder: &str,
        rel: &str,
        optional: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> OpenNote {
        let writer = self.notes.writer.clone();
        let index = self.index.clone();
        let doc = cx.new(|cx| NoteDoc::new(folder, rel, optional, writer, index, window, cx));
        let subscriptions = [
            cx.observe(&doc, |_, _, cx| cx.notify()),
            cx.subscribe_in(&doc, window, |shell, doc, event: &NoteEvent, window, cx| {
                let rel = doc.read(cx).rel().to_string();
                match event {
                    // Its links and text go into the index at once.
                    NoteEvent::Saved => {
                        let text = doc.read(cx).text(cx);
                        shell.index.update(cx, |index, cx| index.note_saved(&rel, &text, cx));
                    }
                    NoteEvent::SaveFailed(reason) => {
                        shell.log_error(format!("Could not save {rel}: {reason}"), cx);
                    }
                    NoteEvent::Trouble(what) => shell.log_warning(format!("{rel} {what}"), cx),
                    NoteEvent::OpenLink(target) => shell.open_link(&rel, target, window, cx),
                    NoteEvent::OpenUrl(url) => shell.open_url(url.clone(), cx),
                    NoteEvent::OpenNote(path) => shell.open_file(path.clone(), window, cx),
                }
            }),
        ];
        OpenNote {
            doc,
            shell: cx.weak_entity(),
            _subscriptions: subscriptions,
        }
    }

    /// Where a closed note's unsaved text went, when not to its own file:
    /// said in the log now, and as a notification with the next frame.
    fn note_closed(&mut self, rel: &str, closed: Closed, cx: &mut Context<Self>) {
        let open = self.file_tree.read(cx).folder().map(PathBuf::from);
        let Some((text, lost)) = closed_message(rel, closed, open.as_deref()) else {
            return;
        };
        if lost {
            self.log_error(&text, cx);
        } else {
            self.log_warning(&text, cx);
        }
        self.notes.notices.push((text, lost));
        cx.notify();
    }

    /// Before quitting: every note is closed, so its unsaved text goes to
    /// its file or, when the file cannot take it, to a new file beside it;
    /// the writer is waited for. Where text went is printed, since the
    /// window is going.
    pub(super) fn flush_notes(&mut self, cx: &mut Context<Self>) {
        let mut answers = Vec::new();
        for open in self.notes.docs.values() {
            let rel = open.doc.read(cx).rel().to_string();
            if let Some(answer) = open.doc.update(cx, |doc, cx| doc.close(cx)) {
                answers.push((rel, answer));
            }
        }
        if !self.notes.writer.flush() {
            // The app is going: the console is all that is left.
            eprintln!("the note writer did not finish before quitting");
        }
        let open = self.file_tree.read(cx).folder().map(PathBuf::from);
        for (rel, mut answer) in answers {
            if let Ok(Some(closed)) = answer.try_recv() {
                if let Some((text, _)) = closed_message(&rel, closed, open.as_deref()) {
                    eprintln!("{text}");
                }
            }
        }
    }

    /// The tabs of a Notes pane, left to right, for its strip.
    pub(super) fn note_tabs(&self, section: u32, pane: u32, cx: &App) -> Option<Vec<PageTab>> {
        let tabs = self.notes.tabs.get(&(section, pane))?;
        let pages = tabs
            .ids()
            .iter()
            .map(|id| {
                let title = match self.notes.docs.get(&(section, pane, *id)) {
                    Some(open) => {
                        let doc = open.doc.read(cx);
                        // A dot while there is text the file does not hold.
                        if doc.is_dirty() {
                            format!("\u{25CF} {}", doc.title())
                        } else {
                            doc.title()
                        }
                    }
                    None => EMPTY_TAB_TITLE.to_string(),
                };
                PageTab {
                    id: *id,
                    title: title.into(),
                    active: *id == tabs.active(),
                    mark: None,
                }
            })
            .collect();
        Some(pages)
    }

    /// The note a Notes pane shows (its showing tab), as its body. `None`
    /// for an empty tab.
    pub(super) fn note_view(&self, section: u32, pane: u32) -> Option<AnyElement> {
        let doc = self.showing_note(section, pane)?;
        Some(doc.into_any_element())
    }

    fn showing_note(&self, section: u32, pane: u32) -> Option<Entity<NoteDoc>> {
        let tab = self.notes.tabs.get(&(section, pane))?.active();
        Some(self.notes.docs.get(&(section, pane, tab))?.doc.clone())
    }

    /// The note of the focused pane, if that is a Notes pane showing one.
    fn focused_note(&self) -> Option<Entity<NoteDoc>> {
        let active = self.sections.active();
        self.showing_note(active.id, active.panes.focused())
    }

    /// The mode of the note a pane shows, for its strip's switch.
    pub(super) fn note_mode(&self, section: u32, pane: u32, cx: &App) -> Option<NoteMode> {
        Some(self.showing_note(section, pane)?.read(cx).mode())
    }

    pub(super) fn toggle_note_mode_in(
        &mut self,
        section: u32,
        pane: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(doc) = self.showing_note(section, pane) {
            doc.update(cx, |doc, cx| doc.toggle_mode(window, cx));
            cx.notify();
        }
    }

    /// Ctrl+E: the focused note between its source and its preview.
    pub fn toggle_note_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let (section, pane) = (active.id, active.panes.focused());
        self.toggle_note_mode_in(section, pane, window, cx);
    }

    /// Ctrl+S: the focused note is written now.
    pub fn save_note(&mut self, cx: &mut Context<Self>) {
        if let Some(doc) = self.focused_note() {
            doc.update(cx, |doc, cx| doc.save(false, cx));
        }
    }

    /// The Notes pane a note opens in: the focused pane if it is one, else
    /// the section's first, else a new one.
    fn notes_pane(&mut self, cx: &mut Context<Self>) -> (u32, u32) {
        let find = |shell: &Self| {
            let active = shell.sections.active();
            let focused = active.panes.focused();
            let is_notes = |pane: &u32| active.panes.kind_of(*pane) == Some(PaneKind::Notes);
            is_notes(&focused)
                .then_some(focused)
                .or_else(|| active.panes.leaf_ids().into_iter().find(is_notes))
        };
        let pane = match find(self) {
            Some(pane) => pane,
            None => {
                self.open(PaneKind::Notes, cx);
                find(self).unwrap_or_else(|| self.sections.active().panes.focused())
            }
        };
        let active = self.sections.active_mut();
        active.panes.focus(pane);
        (active.id, pane)
    }

    /// Shows the note at `rel` (inside the open folder) in a Notes pane:
    /// its tab if it is open there, else the pane's empty tab, else a new
    /// tab.
    pub fn open_note(&mut self, rel: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            return;
        };
        let (section, pane) = self.notes_pane(cx);
        let tabs = self.notes.tabs.entry((section, pane)).or_default();
        let open_already = tabs.ids().iter().copied().find(|tab| {
            self.notes
                .docs
                .get(&(section, pane, *tab))
                .is_some_and(|open| open.doc.read(cx).rel() == rel)
        });
        if let Some(tab) = open_already {
            tabs.activate(tab);
            cx.notify();
            return;
        }
        let showing = tabs.active();
        let tab = if self.notes.docs.contains_key(&(section, pane, showing)) {
            // A pane full of tabs shows the note in place of the showing one.
            tabs.add().unwrap_or(showing)
        } else {
            showing
        };
        if let Some(replaced) = self.notes.docs.remove(&(section, pane, tab)) {
            replaced.close(cx);
        }
        self.insert_note((section, pane, tab), &folder, &rel, window, cx);
        cx.notify();
    }

    /// The note at `rel`, just opened in the focused pane, shows its line
    /// `line` (from 0) with the cursor at its start (Search Everything).
    pub(super) fn reveal_note_line(&mut self, rel: &str, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.focused_note() else {
            return;
        };
        if doc.read(cx).rel() == rel {
            doc.update(cx, |doc, cx| doc.reveal_line(line, window, cx));
        }
    }

    /// A link in the note `from` was clicked: opens what `target` names,
    /// as the index resolves it. A note that does not exist yet is created
    /// beside `from`, as following a new link does in Obsidian.
    fn open_link(&mut self, from: &str, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        use app_core::Resolved;
        let Ok(from_path) = RelPath::new(from) else {
            return;
        };
        let (resolved, loading) = {
            let index = self.index.read(cx);
            (index.vault().resolve(&from_path, target), index.is_loading())
        };
        match resolved {
            Resolved::Note(path) | Resolved::File(path) => self.open_file(path.to_string(), window, cx),
            // Not indexed yet is not the same as not there.
            Resolved::Unresolved if loading => {
                overlays::notify_info("Still reading the notes. Try again in a moment.".to_string(), window, cx);
            }
            Resolved::Unresolved => self.create_linked_note(from, target, window, cx),
        }
    }

    /// Creates the note a link names, beside the note that links to it,
    /// and opens it. Only a plain note name is created: a target with a
    /// path, or with another file type, is reported instead.
    fn create_linked_note(&mut self, from: &str, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            return;
        };
        let name = target.trim();
        let name = name.strip_suffix(".md").unwrap_or(name);
        if name.contains(['/', '\\']) || name.contains('.') || app_core::validate_name(name).is_err() {
            overlays::notify_info(format!("There is no note or file named \u{201c}{target}\u{201d}."), window, cx);
            return;
        }
        let dir = from.rsplit_once('/').map(|(dir, _)| dir);
        let rel = match dir {
            Some(dir) => format!("{dir}/{name}.md"),
            None => format!("{name}.md"),
        };
        // `create_new` never replaces a file: one that exists is opened.
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(std::path::Path::new(&folder).join(&rel));
        match created {
            Ok(_) => {
                self.index.update(cx, |index, cx| index.note_saved(&rel, "", cx));
                self.open_note(rel, window, cx);
                self.focus_new_note(window, cx);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => self.open_note(rel, window, cx),
            Err(error) => {
                overlays::notify_error(format!("Could not create the note: {}", error.kind()), window, cx);
            }
        }
    }

    /// Creates the note `name` (the quick switcher's last row) beside the
    /// focused note, or in the folder's root, and opens it. A note of that
    /// name there is opened instead.
    pub fn create_note_named(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let beside = self.focused_note().map(|doc| doc.read(cx).rel().to_string());
        // A name with no folder of its own lands beside the focused note.
        let from = beside.unwrap_or_else(|| "new.md".to_string());
        self.create_linked_note(&from, name, window, cx);
    }

    /// A link to a web page was clicked in a note: it opens in the app's
    /// browser, as a new tab of the section's Browser pane if there is one.
    pub(super) fn open_url(&mut self, url: String, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let section = active.id;
        let browser = active
            .panes
            .leaf_ids()
            .into_iter()
            .find(|pane| active.panes.kind_of(*pane) == Some(PaneKind::Browser));
        match browser {
            Some(pane) if self.new_browser_tab(section, pane, Some(url.clone()), cx) => {
                self.sections.active_mut().panes.focus(pane);
                cx.notify();
            }
            _ => self.browse(url, cx),
        }
    }

    /// Ctrl+N: a new, empty note beside the focused one (or in the folder's
    /// root), open and ready to write in.
    pub fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            overlays::notify_info("Open a folder first.".to_string(), window, cx);
            return;
        };
        let beside = self
            .focused_note()
            .and_then(|doc| doc.read(cx).rel().rsplit_once('/').map(|(dir, _)| dir.to_string()));
        let dir = match &beside {
            Some(dir) => std::path::Path::new(&folder).join(dir),
            None => PathBuf::from(&folder),
        };
        // The first free name; `create_new` never replaces a file.
        let created = (0..1000).find_map(|n| {
            let name = if n == 0 {
                "Untitled.md".to_string()
            } else {
                format!("Untitled {n}.md")
            };
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(&name))
            {
                Ok(_) => Some(Ok(name)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(error) => Some(Err(error)),
            }
        });
        match created {
            Some(Ok(name)) => {
                let rel = match &beside {
                    Some(dir) => format!("{dir}/{name}"),
                    None => name,
                };
                self.open_note(rel, window, cx);
                self.focus_new_note(window, cx);
            }
            Some(Err(error)) => {
                overlays::notify_error(format!("Could not create a note: {}", error.kind()), window, cx);
            }
            None => {}
        }
    }

    /// The note just created opens in the focused pane (`open_note` puts
    /// it there): its editor takes the keyboard once it has loaded.
    fn focus_new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(doc) = self.focused_note() {
            doc.update(cx, |doc, cx| doc.focus_once_loaded(window, cx));
        }
    }

    /// The + of a Notes pane's strip: an empty tab, showing.
    pub(super) fn new_note_tab(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        if let Some(tabs) = self.notes.tabs.get_mut(&(section, pane)) {
            if tabs.add().is_some() {
                cx.notify();
            }
        }
    }

    pub(super) fn activate_note_tab(&mut self, section: u32, pane: u32, tab: usize, cx: &mut Context<Self>) {
        if let Some(tabs) = self.notes.tabs.get_mut(&(section, pane)) {
            if tabs.active() != tab && tabs.activate(tab) {
                cx.notify();
            }
        }
    }

    /// A note's tab was dropped on another tab of its pane.
    pub(super) fn move_note_tab(&mut self, section: u32, pane: u32, tab: usize, target: usize, cx: &mut Context<Self>) {
        if let Some(tabs) = self.notes.tabs.get_mut(&(section, pane)) {
            if tabs.move_to(tab, target) {
                cx.notify();
            }
        }
    }

    pub(super) fn step_note_tab(&mut self, section: u32, pane: u32, forward: bool, cx: &mut Context<Self>) {
        if let Some(tabs) = self.notes.tabs.get_mut(&(section, pane)) {
            if tabs.step(forward) {
                cx.notify();
            }
        }
    }

    /// Closes a tab; its note is saved first. Closing the only tab closes
    /// the pane.
    pub(super) fn close_note_tab(&mut self, section: u32, pane: u32, tab: usize, cx: &mut Context<Self>) {
        let closed = self
            .notes
            .tabs
            .get_mut(&(section, pane))
            .map_or(tabs::Closed::Unknown, |tabs| tabs.close(tab));
        match closed {
            tabs::Closed::Tab => {
                if let Some(open) = self.notes.docs.remove(&(section, pane, tab)) {
                    open.close(cx);
                }
                cx.notify();
            }
            // The pane goes; `sync_notes` saves and closes its note.
            tabs::Closed::Last => self.close_pane(section, pane, cx),
            tabs::Closed::Unknown => {}
        }
    }

    /// Ctrl+W in a Notes pane with several tabs closes the showing tab.
    /// False when the focused pane has no tab to close.
    pub(super) fn close_focused_note_tab(&mut self, cx: &mut Context<Self>) -> bool {
        let active = self.sections.active();
        let (section, pane) = (active.id, active.panes.focused());
        match self.notes.tabs.get(&(section, pane)) {
            Some(tabs) if tabs.len() > 1 => {
                let tab = tabs.active();
                self.close_note_tab(section, pane, tab, cx);
                true
            }
            _ => false,
        }
    }

    /// Two panes swapped what they show: their notes go with it.
    pub(super) fn swap_notes(&mut self, section: u32, a: u32, b: u32) {
        let other = |pane: u32| if pane == a { b } else { a };
        let keys: Vec<(u32, u32, usize)> = self
            .notes
            .docs
            .keys()
            .filter(|key| key.0 == section && (key.1 == a || key.1 == b))
            .copied()
            .collect();
        let moved: Vec<_> = keys
            .into_iter()
            .filter_map(|key| Some((key, self.notes.docs.remove(&key)?)))
            .collect();
        for ((_, pane, tab), open) in moved {
            self.notes.docs.insert((section, other(pane), tab), open);
        }
        let first = self.notes.tabs.remove(&(section, a));
        let second = self.notes.tabs.remove(&(section, b));
        if let Some(tabs) = first {
            self.notes.tabs.insert((section, b), tabs);
        }
        if let Some(tabs) = second {
            self.notes.tabs.insert((section, a), tabs);
        }
        // Saved notes still waiting for their folder go along too.
        for entry in &mut self.notes.restore {
            if entry.section == section && (entry.pane == a || entry.pane == b) {
                entry.pane = other(entry.pane);
            }
        }
    }

    /// A pane moved to another section and has a new id there: its tabs
    /// and their open notes go with it, unsaved text and all.
    pub(super) fn move_notes(&mut self, from: PaneKey, to: PaneKey) {
        pane_state::move_pane_tabs(&mut self.notes.docs, from, to);
        pane_state::move_pane(&mut self.notes.tabs, from, to);
        // Saved notes still waiting for their folder open where it went.
        for entry in &mut self.notes.restore {
            if (entry.section, entry.pane) == from {
                (entry.section, entry.pane) = to;
            }
        }
    }

    /// The switch between a note's source and its preview, in the strip.
    pub(super) fn render_note_mode_toggle(
        &self,
        section: u32,
        pane: u32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mode = self.note_mode(section, pane, cx)?;
        // Shows what a press switches to.
        let (icon, tip) = match mode {
            NoteMode::Edit => ("icons/book-open.svg", "Show preview (Ctrl+E)"),
            NoteMode::Preview => ("icons/pencil.svg", "Edit (Ctrl+E)"),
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
                    Button::new(SharedString::from(format!("note-mode-{section}-{pane}")))
                        .ghost()
                        .xsmall()
                        .icon(gpui_kit::component::Icon::default().path(icon))
                        .tooltip(tip)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_pane(section, pane, cx);
                            this.toggle_note_mode_in(section, pane, window, cx);
                        })),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    // `gpui_kit::*` also exports GPUI's `test` attribute; keep the built-in one.
    use core::prelude::v1::test;

    #[test]
    fn a_reload_does_not_replace_text_typed_while_it_was_read() {
        // The first read always shows.
        assert!(applies_reload(false, 0, 0));
        assert!(applies_reload(false, 0, 3));
        // A reload shows the file only if nothing was typed meanwhile.
        assert!(applies_reload(true, 5, 5));
        assert!(!applies_reload(true, 5, 6));
    }

    #[test]
    fn where_unsaved_text_went_is_said_with_its_place() {
        let open = Path::new("D:/vault");
        assert_eq!(closed_message("a.md", Closed::Saved, Some(open)), None);
        let kept = Closed::Kept {
            root: PathBuf::from("D:/vault"),
            rel: "ideas/a (unsaved 2026-12-03 1530).md".to_string(),
            why: "it changed on disk".to_string(),
        };
        let (text, lost) = closed_message("ideas/a.md", kept.clone(), Some(open)).unwrap();
        assert!(!lost);
        assert_eq!(
            text,
            "Could not save ideas/a.md: it changed on disk. \
             Its unsaved text is in \u{201c}ideas/a (unsaved 2026-12-03 1530).md\u{201d}."
        );
        // Another folder is open now (the note closed as it changed): the
        // copy is named by its whole path.
        let (text, _) = closed_message("ideas/a.md", kept, Some(Path::new("E:/other"))).unwrap();
        assert!(text.contains("vault"), "{text}");
        let (text, lost) = closed_message(
            "a.md",
            Closed::Lost {
                why: "its file is gone, and no new file could be made (no space)".to_string(),
            },
            Some(open),
        )
        .unwrap();
        assert!(lost);
        assert!(text.ends_with("Its unsaved text is lost."), "{text}");
    }

    #[test]
    fn a_note_in_trouble_says_why_it_cannot_be_saved() {
        assert!(trouble_phrase(Trouble::ChangedOnDisk).contains("changed on disk"));
        assert!(trouble_phrase(Trouble::Missing).contains("deleted"));
    }
}
