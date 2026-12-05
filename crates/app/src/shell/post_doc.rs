//! One post open in a Post Draft pane: its fields, its texts and its file.
//!
//! The file on disk is the post (app-core's `posts`). What is changed is
//! saved half a second after the last change, through the notes' writer
//! (`crate::note_io`: one thread, atomic replace, never over a change made
//! elsewhere), and only the changed parts of the file are rewritten. A post
//! without unsaved changes follows its file; one with unsaved changes whose
//! file changed shows both choices instead of picking one.
//!
//! A new draft has no file. It gets one when there is a title or a text to
//! keep: after the title field is left (or Enter), or half a second after
//! a text changes. Not on each letter of the title, since the file is named
//! after it.
//!
//! Nothing here posts: Copy puts a platform's text on the clipboard for the
//! user to paste into the platform by hand, and Open shows the platform's
//! own page for writing a post (`flow`), where the user presses Post.

mod flow;
pub(super) mod results;

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use app_core::posts::sent::Sent;
use app_core::posts::{Day, Post, PostFile, PostStatus, count};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    calendar::Date as PickerDate,
    date_picker::{DatePicker, DatePickerEvent, DatePickerState},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::asset_library::Library;
use crate::note_io::{Format, LoadError, Loaded, NoteId, NotePath, NoteWriter, OnDisk, Saved};
use crate::post_flow::PostFacts;
use crate::post_plan::{self, platforms};
use crate::social::{self, Site};
use crate::{tree_model, ui};

/// Quiet time after the last change before the post is written.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How often an open post looks at its file for changes from elsewhere.
const DISK_CHECK: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
enum LoadState {
    Loading,
    Ready,
    Failed(String),
}

/// What is wrong between the post and its file, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trouble {
    /// The file changed on disk while the post has unsaved changes.
    ChangedOnDisk,
    /// The file is gone (deleted, moved or renamed).
    Missing,
}

/// What a post tells the shell.
#[derive(Clone, Debug)]
pub(super) enum PostEvent {
    /// What the post says changed (typed, or read again): the list and
    /// the calendar show it at once.
    Changed,
    /// The new draft has its file now, at this path.
    Created(String),
    /// The post is on disk.
    Saved,
    SaveFailed(String),
    /// The post and its file disagree; the user has to choose.
    Trouble(&'static str),
    /// A text was put on the clipboard: what it is for.
    Copied(String),
    /// Something was done that the status bar says.
    Note(String),
    /// Something could not be done; the post itself is unharmed.
    Failed(String),
    /// Open a platform's page for writing a post, in its SNS column or a
    /// Browser tab; `copy` goes on the clipboard (the text did not go in
    /// the address: too long, or `secret`, a link in it carries a
    /// password, a key or a token).
    Open {
        platform: &'static str,
        url: String,
        copy: Option<String>,
        secret: bool,
    },
    /// Open each platform's page in a Browser tab of its own; the first
    /// platform's text goes on the clipboard. `held`: the platforms whose
    /// text stayed out of the address for a secret in a link.
    OpenAll {
        pages: Vec<(&'static str, String)>,
        copy: Option<(&'static str, String)>,
        held: Vec<&'static str>,
    },
    /// A new draft of the post was made at this path (Plan again).
    Planned(String),
}

impl EventEmitter<PostEvent> for PostDoc {}

pub(super) struct PostDoc {
    id: NoteId,
    /// The open folder.
    root: PathBuf,
    /// The file, inside the folder; `None` for a new draft not saved yet.
    rel: Option<String>,
    writer: Rc<NoteWriter>,
    /// The file as last read or written: what a save rewrites.
    file: Option<PostFile>,
    format: Format,
    /// What the fields say now.
    post: Post,
    load: LoadState,
    title: Entity<InputState>,
    base: Entity<TextareaState>,
    /// The editors of the platforms' own texts.
    versions: HashMap<&'static str, Entity<TextareaState>>,
    date: Entity<DatePickerState>,
    /// The text that shows: the base text, or a platform's.
    tab: Option<&'static str>,
    /// Texts of versions taken away this time, so writing one again starts
    /// from it instead of the base text.
    removed: HashMap<&'static str, String>,
    /// Counts changes; `saved` is the count the file holds.
    revision: u64,
    saved: u64,
    /// A new draft's file is being made.
    creating: bool,
    trouble: Option<Trouble>,
    save_error: Option<String>,
    save_timer: Option<Task<()>>,
    /// A post's way out (`flow`): what the folder and the settings say, the
    /// campaign field, the replies, the files, the open helpers.
    way: flow::Way,
    /// A posted post's numbers, and the row to add one (`results`).
    pub(super) results: results::ResultsState,
    _watch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// What a Post Draft pane hands a post it opens: the shared thumbnails and
/// what the folder says.
#[derive(Clone)]
pub(super) struct Shared {
    pub(super) library: Entity<Library>,
    pub(super) facts: Rc<PostFacts>,
}

impl PostDoc {
    /// The post at `rel` in the folder `root`, read from its file.
    pub(super) fn open(
        root: PathBuf,
        rel: String,
        writer: Rc<NoteWriter>,
        shared: Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut doc = Self::new(root, Some(rel), writer, Post::default(), shared, window, cx);
        doc.reload(window, cx);
        doc
    }

    /// A new draft, planned for `date`. Nothing is on disk until there is
    /// a title or a text to keep.
    pub(super) fn new_draft(
        root: PathBuf,
        writer: Rc<NoteWriter>,
        date: Option<Day>,
        shared: Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let post = Post {
            date,
            ..Post::default()
        };
        let mut doc = Self::new(root, None, writer, post, shared, window, cx);
        doc.load = LoadState::Ready;
        doc.fill_fields(window, cx);
        doc
    }

    fn new(
        root: PathBuf,
        rel: Option<String>,
        writer: Rc<NoteWriter>,
        post: Post,
        shared: Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = NoteId::next();
        let (way, way_subscription) = flow::Way::new(shared, window, cx);
        let results = results::ResultsState::new(window, cx);
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title"));
        let base = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("Write the post once here; fit it to each platform in its tab.")
        });
        let date = cx.new(|cx| {
            DatePickerState::new(window, cx)
                .date_format("%Y-%m-%d")
                .first_day_of_week(jiff::civil::Weekday::Monday)
        });
        let subscriptions = vec![
            cx.subscribe_in(&title, window, |doc, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => doc.title_changed(cx),
                // The title is done: a new draft may get its file now.
                InputEvent::Blur | InputEvent::PressEnter { .. } => doc.save_new(cx),
                InputEvent::Focus => {}
            }),
            cx.subscribe_in(&base, window, |doc, base, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    doc.post.base = base.read(cx).value().to_string();
                    doc.edited(cx);
                }
            }),
            cx.subscribe_in(&date, window, |doc, _, event: &DatePickerEvent, _, cx| {
                let DatePickerEvent::Change(value) = event;
                let day = value.start().and_then(|value| from_picker(value.date()));
                if doc.post.date != day {
                    doc.post.date = day;
                    doc.edited(cx);
                }
            }),
            way_subscription,
        ];
        // The Postiz row follows the connection and its channels.
        let mut subscriptions = subscriptions;
        subscriptions.push(cx.observe_global::<super::publish::Publishing>(|_, cx| cx.notify()));
        // Looks at the file now and then: a post without unsaved changes
        // follows a change made elsewhere; one with unsaved changes says so.
        let watch = cx.spawn_in(window, {
            let writer = writer.clone();
            async move |this, cx| {
                loop {
                    cx.background_executor().timer(DISK_CHECK).await;
                    let Ok(place) = this.update(cx, |doc, _| doc.place()) else {
                        break;
                    };
                    // A new draft has no file to look at yet.
                    let Some(path) = place else {
                        continue;
                    };
                    let Ok(state) = writer.check(id, path).await else {
                        break;
                    };
                    if this.update_in(cx, |doc, window, cx| doc.on_disk(state, window, cx)).is_err() {
                        break;
                    }
                }
            }
        });
        Self {
            id,
            root,
            rel,
            writer,
            file: None,
            format: Format::default(),
            post,
            load: LoadState::Loading,
            title,
            base,
            versions: HashMap::new(),
            date,
            tab: None,
            removed: HashMap::new(),
            revision: 0,
            saved: 0,
            creating: false,
            trouble: None,
            save_error: None,
            save_timer: None,
            way,
            results,
            _watch: watch,
            _subscriptions: subscriptions,
        }
    }

    /// The file's path inside the folder; `None` for a new draft.
    pub(super) fn rel(&self) -> Option<&str> {
        self.rel.as_deref()
    }

    /// What the fields say now.
    pub(super) fn post(&self) -> &Post {
        &self.post
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.saved != self.revision
    }

    fn place(&self) -> Option<NotePath> {
        Some(NotePath::new(self.root.clone(), self.rel.clone()?))
    }

    /// What its file says about where the post went (Postiz).
    pub(super) fn sent(&self) -> Sent {
        self.file.as_ref().map(PostFile::sent).unwrap_or_default()
    }

    /// Whether the post can be handed to Postiz: it has its file, read and
    /// in step with it. Why not, in words.
    pub(super) fn ready_to_send(&self) -> Result<(), &'static str> {
        match (&self.load, self.trouble, &self.file, &self.rel) {
            (LoadState::Ready, None, Some(_), Some(_)) => Ok(()),
            (LoadState::Ready, Some(_), _, _) => Err("This post and its file disagree. Sort that out first."),
            (LoadState::Ready, None, _, _) => Err("Give the post a title or a text first, so it has its file."),
            _ => Err("The post is not loaded."),
        }
    }

    /// Records where the post went, as Postiz accepted it: its status, its
    /// day (`None` keeps it) and `sent` go into its file, which is saved at
    /// once. Unsaved changes of the user's are saved with it.
    pub(super) fn record_sent(&mut self, status: PostStatus, day: Option<Day>, sent: &Sent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = &self.file else {
            return;
        };
        let mut post = self.post.clone();
        post.status = status;
        if day.is_some() {
            post.date = day;
        }
        let text = file.render_sent(&post, sent, platforms());
        self.file = PostFile::parse(&text, platforms());
        self.post = post;
        if day.is_some() {
            self.date.update(cx, |date, cx| {
                date.set_date(PickerDate::Single(day.and_then(to_picker)), window, cx);
            });
        }
        self.revision += 1;
        cx.emit(PostEvent::Changed);
        self.save(false, cx);
        cx.notify();
    }

    /// Puts the cursor in the title.
    pub(super) fn focus_title(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.title.update(cx, |title, cx| title.focus(window, cx));
    }

    /// Reads the file again and shows it, dropping unsaved changes.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.place() else {
            return;
        };
        let answer = self.writer.load(self.id, path);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(loaded) = answer.await else {
                return;
            };
            let _ = this.update_in(cx, |doc, window, cx| doc.loaded(loaded, window, cx));
        })
        .detach();
    }

    fn loaded(&mut self, loaded: Result<Loaded, LoadError>, window: &mut Window, cx: &mut Context<Self>) {
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(LoadError::TooLarge(_)) => {
                self.load = LoadState::Failed("This file is too big to be a post.".to_string());
                cx.notify();
                return;
            }
            Err(LoadError::Failed(reason)) => {
                self.load = LoadState::Failed(reason);
                cx.notify();
                return;
            }
        };
        let Some(file) = PostFile::parse(&loaded.text, platforms()) else {
            // Not written to: it is someone else's kind of file now.
            self.load = LoadState::Failed(
                "This file is not a post: its frontmatter does not say \u{201c}type: post\u{201d}.".to_string(),
            );
            self.writer.forget(self.id);
            cx.notify();
            return;
        };
        self.format = loaded.format;
        self.post = file.post().clone();
        self.file = Some(file);
        self.load = LoadState::Ready;
        self.saved = self.revision;
        self.trouble = None;
        self.save_error = None;
        self.save_timer = None;
        self.fill_fields(window, cx);
        self.refresh_files(cx);
        cx.emit(PostEvent::Changed);
        cx.notify();
    }

    /// Shows `self.post` in the fields, without counting it as a change.
    fn fill_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let post = self.post.clone();
        self.title.update(cx, |title, cx| title.set_value(post.title.clone(), window, cx));
        self.base.update(cx, |base, cx| base.set_value(post.base.clone(), window, cx));
        self.date.update(cx, |date, cx| {
            date.set_date(PickerDate::Single(post.date.and_then(to_picker)), window, cx);
        });
        self.versions.retain(|id, _| post.version(id).is_some());
        for site in social::SITES {
            if let Some(text) = post.version(site.id) {
                let editor = self.version_editor(site.id, window, cx);
                editor.update(cx, |editor, cx| editor.set_value(text.to_string(), window, cx));
            }
        }
        self.fill_way(window, cx);
    }

    /// The editor of `platform`'s own text, made the first time.
    fn version_editor(&mut self, platform: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        if let Some(editor) = self.versions.get(platform) {
            return editor.clone();
        }
        let editor = cx.new(|cx| TextareaState::new(window, cx));
        let subscription = cx.subscribe_in(&editor, window, move |doc, editor, event: &InputEvent, _, cx| {
            // Only while it is still this platform's own text.
            if matches!(event, InputEvent::Change) && doc.post.version(platform).is_some() {
                let text = editor.read(cx).value().to_string();
                doc.post.set_version(platform, text);
                doc.edited(cx);
            }
        });
        self._subscriptions.push(subscription);
        self.versions.insert(platform, editor.clone());
        editor
    }

    fn title_changed(&mut self, cx: &mut Context<Self>) {
        self.post.title = self.title.read(cx).value().to_string();
        if self.rel.is_some() {
            self.edited(cx);
        } else {
            // A new draft is named after its title: it waits for the
            // title to be done (see the module's notes).
            self.revision += 1;
            cx.emit(PostEvent::Changed);
            cx.notify();
        }
    }

    /// A change by the user: counted, shown elsewhere at once, saved soon.
    fn edited(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.emit(PostEvent::Changed);
        if self.rel.is_some() || self.post.has_content() {
            self.save_later(cx);
        }
        cx.notify();
    }

    fn save_later(&mut self, cx: &mut Context<Self>) {
        // A result is being written: the post's own save would render a
        // file without it, over the one the writer is making.
        if self.results.saving {
            return;
        }
        self.save_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |doc, cx| doc.save(false, cx));
        }));
    }

    /// A new draft with something in it gets its file.
    fn save_new(&mut self, cx: &mut Context<Self>) {
        if self.rel.is_none() && self.post.has_content() {
            self.save(false, cx);
        }
    }

    /// Queues the post to be written: a new draft's file is made. `force`
    /// writes over a change made elsewhere (the user chose to keep theirs).
    pub(super) fn save(&mut self, force: bool, cx: &mut Context<Self>) {
        self.save_timer = None;
        if self.load != LoadState::Ready {
            return;
        }
        // The writer is adding a result to this post: its save would render
        // a file without the new row, over the one the writer is making.
        if self.results.saving && !force {
            return;
        }
        let Some(path) = self.place() else {
            self.create(cx);
            return;
        };
        if !force && (!self.is_dirty() || self.trouble.is_some()) {
            return;
        }
        let revision = self.revision;
        let generation = self.results.generation;
        let text = match &self.file {
            Some(file) => file.render(&self.post, platforms()),
            None => self.post.to_markdown(platforms()),
        };
        let answer = self.writer.save(self.id, path, text.clone(), self.format, force);
        cx.spawn(async move |this, cx| {
            let Ok(saved) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| doc.finish_save(revision, generation, text, saved, cx));
        })
        .detach();
    }

    fn finish_save(
        &mut self,
        revision: u64,
        generation: u64,
        text: String,
        saved: Saved,
        cx: &mut Context<Self>,
    ) {
        match saved {
            Saved::Written => {
                // A row was added while this save was in flight: its text
                // has no row, and the file now has one. Leave it be.
                if generation != self.results.generation {
                    return;
                }
                self.saved = self.saved.max(revision);
                self.file = PostFile::parse(&text, platforms());
                self.trouble = None;
                self.save_error = None;
                cx.emit(PostEvent::Saved);
            }
            Saved::Conflict => {
                let gone = !self.root.join(self.rel.as_deref().unwrap_or_default()).is_file();
                self.set_trouble(if gone { Trouble::Missing } else { Trouble::ChangedOnDisk }, cx);
            }
            Saved::Failed(reason) => self.failed(reason, cx),
        }
        cx.notify();
    }

    /// Makes the new draft's file, named after its title, in `posts/`.
    fn create(&mut self, cx: &mut Context<Self>) {
        if self.creating || self.rel.is_some() || !self.post.has_content() {
            return;
        }
        self.creating = true;
        let (post, revision) = (self.post.clone(), self.revision);
        let text = post.to_markdown(platforms());
        let answer = self
            .writer
            .with_folder(self.root.clone(), move |folder| folder.create_post(&post, platforms()));
        cx.spawn(async move |this, cx| {
            let Ok(made) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| {
                doc.creating = false;
                match made {
                    Ok(rel) => doc.created(rel.to_string(), revision, text, cx),
                    Err(error) => doc.failed(tree_model::error_text(&error), cx),
                }
            });
        })
        .detach();
    }

    fn created(&mut self, rel: String, revision: u64, text: String, cx: &mut Context<Self>) {
        self.rel = Some(rel.clone());
        self.file = PostFile::parse(&text, platforms());
        // What is there now is what this post last saw.
        self.writer.adopt(self.id, NotePath::new(self.root.clone(), rel.clone()));
        self.saved = self.saved.max(revision);
        self.save_error = None;
        cx.emit(PostEvent::Created(rel));
        // Typed on while the file was being made.
        if self.is_dirty() {
            self.save_later(cx);
        }
        cx.notify();
    }

    /// A save failed: said once per reason; the text stays here.
    fn failed(&mut self, reason: String, cx: &mut Context<Self>) {
        if self.save_error.as_deref() != Some(reason.as_str()) {
            cx.emit(PostEvent::SaveFailed(reason.clone()));
        }
        self.save_error = Some(reason);
        cx.notify();
    }

    /// The periodic look at the file.
    fn on_disk(&mut self, state: OnDisk, window: &mut Window, cx: &mut Context<Self>) {
        if self.load != LoadState::Ready || self.creating {
            return;
        }
        match state {
            OnDisk::Same => {}
            // Nothing of the user's is at stake: follow the file.
            OnDisk::Changed if !self.is_dirty() => self.reload(window, cx),
            OnDisk::Changed => self.set_trouble(Trouble::ChangedOnDisk, cx),
            OnDisk::Missing => self.set_trouble(Trouble::Missing, cx),
        }
    }

    fn set_trouble(&mut self, trouble: Trouble, cx: &mut Context<Self>) {
        if self.trouble == Some(trouble) {
            return;
        }
        self.trouble = Some(trouble);
        cx.emit(PostEvent::Trouble(match trouble {
            Trouble::ChangedOnDisk => "changed on disk while it has unsaved changes",
            Trouble::Missing => "was deleted, moved or renamed outside the app",
        }));
        cx.notify();
    }

    /// The post's file is at `rel` now (renamed or moved in the file tree):
    /// the post follows it and goes on saving there.
    pub(super) fn relocate(&mut self, rel: String, cx: &mut Context<Self>) {
        self.writer.adopt(self.id, NotePath::new(self.root.clone(), rel.clone()));
        self.rel = Some(rel);
        self.trouble = None;
        if self.is_dirty() {
            self.save_later(cx);
        }
        cx.notify();
    }

    /// The post's file went to the trash: nothing more is written.
    pub(super) fn discard(&mut self) {
        self.save_timer = None;
        self.saved = self.revision;
        self.writer.forget(self.id);
    }

    /// The post is closing: what is unsaved is written (a new draft with
    /// something in it gets its file), unless that would go over a change
    /// made elsewhere.
    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        self.save(false, cx);
        // Queued after the save, so the save still knows the file.
        self.writer.forget(self.id);
    }

    fn set_status(&mut self, status: PostStatus, cx: &mut Context<Self>) {
        if self.post.status != status {
            self.post.status = status;
            self.edited(cx);
            // Ready: what to look at first, in the status bar.
            if status == PostStatus::Ready {
                self.say_findings(cx);
            }
        }
    }

    /// Plans the post for `day` (the calendar moved it), and saves.
    pub(super) fn set_date(&mut self, day: Option<Day>, window: &mut Window, cx: &mut Context<Self>) {
        if self.load != LoadState::Ready || self.post.date == day {
            return;
        }
        self.post.date = day;
        self.date.update(cx, |date, cx| {
            date.set_date(PickerDate::Single(day.and_then(to_picker)), window, cx);
        });
        self.edited(cx);
    }

    /// Posted by hand: the status says so, and the day is today if it had
    /// none.
    fn mark_posted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.post.date.is_none() {
            self.set_date(Some(post_plan::today()), window, cx);
        }
        self.set_status(PostStatus::Posted, cx);
    }

    fn toggle_platform(&mut self, platform: &'static str, cx: &mut Context<Self>) {
        let on = !self.post.has_platform(platform);
        self.post.set_platform(platform, on);
        // A platform switched on shows its text; one switched off, the base.
        self.tab = if on {
            Some(platform)
        } else if self.tab == Some(platform) {
            None
        } else {
            self.tab
        };
        self.edited(cx);
    }

    fn show_tab(&mut self, tab: Option<&'static str>, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            cx.notify();
        }
    }

    /// Gives `platform` a text of its own, starting from the base text (or
    /// from the one it had this time).
    fn write_version(&mut self, platform: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self
            .removed
            .remove(platform)
            .unwrap_or_else(|| self.base.read(cx).value().to_string());
        self.post.set_version(platform, text.clone());
        let editor = self.version_editor(platform, window, cx);
        editor.update(cx, |editor, cx| {
            editor.set_value(text, window, cx);
            editor.focus(window, cx);
        });
        self.edited(cx);
    }

    /// `platform` goes back to the base text. Its own text is kept for this
    /// time, should it be written again.
    fn use_base(&mut self, platform: &'static str, cx: &mut Context<Self>) {
        if let Some(text) = self.post.remove_version(platform) {
            self.removed.insert(platform, text);
        }
        self.versions.remove(platform);
        self.edited(cx);
    }

    /// Puts the text that shows on the clipboard, as it goes out.
    fn copy(&mut self, cx: &mut Context<Self>) {
        let (text, what) = match self.tab.and_then(social::site) {
            Some(site) => (self.post.text_for(site.id).to_string(), site.name.to_string()),
            None => (self.post.base.trim().to_string(), "base".to_string()),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(PostEvent::Copied(what));
    }

    fn status(&self) -> &'static str {
        match (&self.load, self.trouble, &self.save_error) {
            (LoadState::Ready, None, Some(_)) => "Not saved",
            (LoadState::Ready, None, None) if self.creating => "Saving...",
            (LoadState::Ready, None, None) if self.rel.is_none() => "",
            (LoadState::Ready, None, None) if self.is_dirty() => "Saving...",
            (LoadState::Ready, None, None) => "Saved",
            _ => "",
        }
    }

    fn render_trouble(&self, trouble: Trouble, cx: &mut Context<Self>) -> impl IntoElement {
        let (text, keep) = match trouble {
            Trouble::ChangedOnDisk => ("This post changed on disk while you have unsaved changes.", "Keep mine"),
            Trouble::Missing => ("This post's file was deleted, moved or renamed.", "Save it here again"),
        };
        let reload = (trouble == Trouble::ChangedOnDisk).then(|| {
            Button::new("post-reload")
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
            .bg(cx.theme().warning.opacity(ui::POST_TROUBLE_ALPHA))
            .text_xs()
            .child(div().flex_1().min_w_0().child(text))
            .children(reload)
            .child(
                Button::new("post-keep")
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

    /// The statuses, the chosen one filled quietly (on, not orange:
    /// design.md section 5). Scheduled is set by posting through a service,
    /// so it shows only while a post has it.
    fn render_statuses(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.post.status;
        let shown = PostStatus::ALL
            .into_iter()
            .filter(move |status| *status != PostStatus::Scheduled || current == PostStatus::Scheduled);
        h_flex().flex_none().flex_wrap().gap_1().children(shown.map(|status| {
            Button::new(SharedString::from(format!("post-status-{}", status.id())))
                .ghost()
                .xsmall()
                .label(status.label())
                .selected(self.post.status == status)
                .on_click(cx.listener(move |doc, _, _, cx| doc.set_status(status, cx)))
        }))
    }

    /// A switch per platform: its mark and name, filled quietly while
    /// chosen (on, not orange: design.md section 5).
    fn render_platforms(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (on_fill, border, fg, muted, card) =
            (theme.secondary, theme.border, theme.foreground, theme.muted_foreground, ui::card(cx));
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(social::SITES.iter().map(|site| {
                let on = self.post.has_platform(site.id);
                let id = site.id;
                h_flex()
                    .id(SharedString::from(format!("post-platform-{id}")))
                    .flex_none()
                    .h(px(ui::POST_TOGGLE_HEIGHT))
                    .px_2()
                    .gap_1()
                    .items_center()
                    .rounded(px(ui::PILL_RADIUS))
                    .border_1()
                    .text_xs()
                    .cursor_pointer()
                    .map(|chip| {
                        if on {
                            chip.border_color(border).bg(on_fill).text_color(fg)
                        } else {
                            chip.border_color(border).text_color(muted)
                        }
                    })
                    .hover(move |style| style.text_color(fg))
                    .child(
                        mark(site, card, fg)
                            .when(!on, |icon| icon.opacity(ui::POST_MARK_OFF_OPACITY)),
                    )
                    .child(site.name)
                    .on_click(cx.listener(move |doc, _, _, cx| doc.toggle_platform(id, cx)))
            }))
    }

    /// The tabs of the texts: the base text, then each chosen platform. A
    /// platform whose text is over a limit has a warning dot.
    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (fg, muted, fill, warning, card) =
            (theme.foreground, theme.muted_foreground, theme.secondary, theme.warning, ui::card(cx));
        let tab = |id: SharedString, label: &'static str, site: Option<&'static Site>, over: bool, current: bool| {
            h_flex()
                .id(id)
                .flex_none()
                .h(px(ui::POST_TOGGLE_HEIGHT))
                .px_2()
                .gap_1()
                .items_center()
                .rounded(px(ui::ROW_RADIUS))
                .text_xs()
                .cursor_pointer()
                .map(|tab| if current { tab.bg(fill).text_color(fg) } else { tab.text_color(muted) })
                .hover(move |style| style.text_color(fg))
                .children(site.map(|site| mark(site, card, fg)))
                .child(label)
                .children(over.then(|| {
                    div()
                        .size(px(ui::POST_OVER_DOT))
                        .rounded_full()
                        .bg(warning)
                }))
        };
        let mut row = h_flex().flex_wrap().gap_1().child(
            tab("post-tab-base".into(), "Base text", None, false, self.tab.is_none())
                .on_click(cx.listener(|doc, _, _, cx| doc.show_tab(None, cx))),
        );
        for site in self.chosen() {
            let id = site.id;
            let over = count::count(id, self.post.text_for(id)).is_over();
            row = row.child(
                tab(format!("post-tab-{id}").into(), site.name, Some(site), over, self.tab == Some(id))
                    .on_click(cx.listener(move |doc, _, _, cx| doc.show_tab(Some(id), cx))),
            );
        }
        row
    }

    /// The chosen platforms that this version knows, in the sites' order.
    fn chosen(&self) -> impl Iterator<Item = &'static Site> + '_ {
        social::SITES.iter().filter(|site| self.post.has_platform(site.id))
    }

    /// The text that shows: the base text, a platform's own text, or the
    /// base text greyed with a way to write the platform's own.
    fn render_text(&self, cx: &mut Context<Self>) -> AnyElement {
        let editor = |state: &Entity<TextareaState>| {
            Textarea::new(state)
                .h(relative(1.))
                .text_size(px(ui::POST_TEXT_SIZE))
                .into_any_element()
        };
        let Some(site) = self.tab.and_then(social::site) else {
            return editor(&self.base);
        };
        if self.post.version(site.id).is_some()
            && let Some(state) = self.versions.get(site.id)
        {
            return editor(state);
        }
        let theme = cx.theme();
        let base = self.post.base.trim();
        let shown = if base.is_empty() {
            "The base text is empty.".to_string()
        } else {
            base.to_string()
        };
        let id = site.id;
        v_flex()
            .size_full()
            .gap(px(ui::POST_GAP))
            .child(
                div()
                    .id(SharedString::from(format!("post-base-shown-{id}")))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .rounded(px(ui::ROW_RADIUS))
                    .border_1()
                    .border_color(theme.border)
                    .text_size(px(ui::POST_TEXT_SIZE))
                    .text_color(theme.muted_foreground)
                    .whitespace_normal()
                    .child(shown),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("{} posts the base text.", site.name))
                    .child(
                        Button::new(SharedString::from(format!("post-write-{id}")))
                            .outline()
                            .xsmall()
                            .label(format!("Write a version for {}", site.name))
                            .on_click(cx.listener(move |doc, _, window, cx| doc.write_version(id, window, cx))),
                    ),
            )
            .into_any_element()
    }

    /// The counts under the text, and what to do with it.
    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let site = self.tab.and_then(social::site);
        let parts = match site {
            Some(site) => post_plan::count_parts(&count::count(site.id, self.post.text_for(site.id))),
            None => {
                let base = self.post.base.trim();
                post_plan::base_parts(count::characters(base), count::hashtags(base))
            }
        };
        let hint = site
            .filter(|site| count::limits(site.id).is_some_and(|limits| limits.parts.len() > 1))
            .map(|_| "The first line is the title.");
        let counts = h_flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap_x_3()
            .text_xs()
            .children(parts.into_iter().map(move |(text, over)| {
                div()
                    .text_color(if over { warning } else { muted })
                    .when(over, |part| part.font_weight(FontWeight::SEMIBOLD))
                    .child(text)
            }))
            .children(hint.map(|hint| div().text_color(muted).child(hint)));
        let own = site.filter(|site| self.post.version(site.id).is_some()).map(|site| {
            let id = site.id;
            Button::new("post-use-base")
                .ghost()
                .xsmall()
                .icon(Icon::default().path("icons/undo-2.svg"))
                .label("Use the base text")
                .tooltip(format!("{} posts the base text again", site.name))
                .on_click(cx.listener(move |doc, _, _, cx| doc.use_base(id, cx)))
        });
        // A platform's tab has its own row of what to do (`flow`); the base
        // text's has these two.
        let base_buttons = site.is_none().then(|| {
            [
                Button::new("post-copy")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path("icons/copy.svg"))
                    .label("Copy")
                    .tooltip("Copy the base text")
                    .on_click(cx.listener(|doc, _, _, cx| doc.copy(cx))),
                self.mark_posted_button(cx),
            ]
        });
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(counts)
            .children(own)
            .children(base_buttons.into_iter().flatten())
    }

    /// Mark as posted: asks first when posts need a yes and this one has
    /// none.
    fn mark_posted_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("post-mark-posted")
            .outline()
            .xsmall()
            .icon(Icon::default().path("icons/check.svg"))
            .label("Mark as posted")
            .disabled(self.post.status == PostStatus::Posted && self.post.date.is_some())
            .on_click(cx.listener(|doc, _, window, cx| doc.mark_posted_asking(window, cx)))
    }

    fn render_editor(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let fields = h_flex()
            .flex_none()
            .flex_wrap()
            .gap(px(ui::POST_GAP))
            .items_center()
            .child(self.render_statuses(cx))
            .child(
                div().flex_none().w(px(ui::POST_DATE_WIDTH)).child(
                    DatePicker::new(&self.date)
                        .small()
                        .cleanable(true)
                        .placeholder("No date"),
                ),
            )
            .child(self.render_campaign(cx));
        // A low pane scrolls the fields and the text instead of cutting off
        // the counts and the buttons under them (design.md section 6).
        v_flex()
            .id("post-editor")
            .size_full()
            .overflow_y_scroll()
            .max_w(px(ui::POST_EDITOR_MAX_WIDTH))
            .mx_auto()
            .p(px(ui::POST_PADDING))
            .gap(px(ui::POST_GAP))
            .child(
                Input::new(&self.title)
                    .flex_none()
                    .text_size(px(ui::POST_TITLE_TEXT_SIZE)),
            )
            .child(fields)
            .child(self.render_platforms(cx))
            .child(self.render_tabs(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(ui::POST_TEXT_MIN_HEIGHT))
                    .child(self.render_text(cx)),
            )
            .children(super::publish_view::row(self, cx))
            .child(self.render_footer(cx))
            .children(self.render_below_text(cx))
            .children(self.render_way_out(window, cx))
            .into_any_element()
    }
}

impl Render for PostDoc {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let body = match &self.load {
            LoadState::Loading => self.render_message("Loading...", cx),
            LoadState::Failed(reason) => self.render_message(reason.clone(), cx),
            LoadState::Ready => self.render_editor(window, cx),
        };
        let trouble = self.trouble.map(|trouble| self.render_trouble(trouble, cx).into_any_element());
        let error = self.save_error.clone().map(|reason| {
            div()
                .flex_none()
                .px_3()
                .py_1()
                .text_xs()
                .text_color(danger)
                .child(format!("Could not save. {reason} Your changes are kept here; they are tried again on the next change."))
        });
        let place = match &self.rel {
            Some(rel) => rel.clone(),
            None => "New draft: saved once it has a title or a text".to_string(),
        };
        v_flex()
            .size_full()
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
                            .child(place),
                    )
                    .child(div().flex_none().child(self.status())),
            )
            .children(trouble)
            .children(error)
            .child(div().flex_1().min_h_0().child(body))
    }
}

/// A site's mark in its own colour, or in the text colour where its own
/// would not show on `behind`.
fn mark(site: &Site, behind: Hsla, fallback: Hsla) -> Icon {
    Icon::default()
        .path(site.icon)
        .size(px(ui::POST_MARK_SIZE))
        .flex_none()
        .text_color(ui::mark_colour(site.accent, behind, fallback))
}

/// A day as the date picker holds it.
pub(super) fn to_picker(day: Day) -> Option<jiff::civil::Date> {
    let year = i16::try_from(day.year()).ok()?;
    let month = i8::try_from(day.month()).ok()?;
    let date = i8::try_from(day.day()).ok()?;
    jiff::civil::Date::new(year, month, date).ok()
}

/// A day from the date picker.
pub(super) fn from_picker(date: jiff::civil::Date) -> Option<Day> {
    Day::new(
        i32::from(date.year()),
        u32::try_from(date.month()).ok()?,
        u32::try_from(date.day()).ok()?,
    )
}
