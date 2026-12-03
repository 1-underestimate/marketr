//! The posts of the open folder, shared by the Post Draft and Content
//! Calendar panes: listed from `posts/` off the UI thread, listed again
//! when the folder changes on disk, and kept up to date at once from what
//! is typed in a Post Draft pane.
//!
//! Each Post Draft pane has its own open post (`post_doc::PostDoc`); each
//! Content Calendar pane its own month. The panes themselves are drawn in
//! `post_draft` and `calendar`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use app_core::posts::{Day, Month, PostEntry};
use app_core::{RelPath, Workspace};
use gpui_kit::component::{
    ActiveTheme as _,
    input::{InputEvent, InputState},
};
use gpui_kit::*;

use super::Shell;
use super::overlays;
use super::post_doc::{PostDoc, PostEvent};
use crate::panes::PaneKind;
use crate::post_plan::{self, platforms};
use crate::{tree_model, ui};

/// Quiet time after a change on disk before the posts are listed again.
const RELIST_DELAY: Duration = Duration::from_millis(300);

/// A post open in a Post Draft pane, and what the shell hears from it.
pub(super) struct OpenPost {
    pub(super) doc: Entity<PostDoc>,
    _subscriptions: [Subscription; 2],
}

/// What a Post Draft pane holds.
pub(super) struct DraftPane {
    pub(super) open: Option<OpenPost>,
    pub(super) search: Entity<InputState>,
    /// Too narrow for the list beside the editor, as last measured.
    pub(super) narrow: bool,
    /// While narrow: the list shows, not the editor.
    pub(super) show_list: bool,
    _search: Subscription,
}

/// What a Content Calendar pane holds.
pub(super) struct CalendarPane {
    pub(super) month: Month,
    /// Room for the undated posts beside the grid, as last measured.
    pub(super) wide: bool,
    /// The size of a day of the grid, as last measured.
    pub(super) cell: (f32, f32),
}

#[derive(Default)]
pub(super) struct Posts {
    /// The folder they belong to.
    pub(super) folder: Option<String>,
    /// Newest change first.
    pub(super) entries: Vec<PostEntry>,
    /// The first listing of the folder has come in.
    pub(super) listed: bool,
    pub(super) list_error: Option<String>,
    generation: u64,
    listing: Option<Task<()>>,
    relist: Option<Task<()>>,
    pub(super) drafts: HashMap<(u32, u32), DraftPane>,
    pub(super) calendars: HashMap<(u32, u32), CalendarPane>,
    /// A short note in the status bar (a text was copied), and its timer.
    pub(super) notice: Option<SharedString>,
    notice_timer: Option<Task<()>>,
}

impl Shell {
    /// Keeps the posts in step with the folder and the panes: another
    /// folder is listed, a pane that shows for the first time gets its
    /// state, one that is gone is closed (its post saved). Called at the
    /// start of a frame.
    pub(super) fn sync_posts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.file_tree.read(cx).folder().map(str::to_string);
        if self.posts.folder != folder {
            for pane in self.posts.drafts.values_mut() {
                if let Some(open) = pane.open.take() {
                    open.doc.update(cx, |doc, cx| doc.close(cx));
                }
                pane.show_list = true;
            }
            self.posts.folder = folder;
            self.posts.entries.clear();
            self.posts.listed = false;
            self.posts.list_error = None;
            self.list_posts(cx);
        }
        let kind_panes = |shell: &Self, kind: PaneKind| -> HashSet<(u32, u32)> {
            shell
                .sections
                .items()
                .iter()
                .flat_map(|section| {
                    let id = section.id;
                    section
                        .panes
                        .leaf_ids()
                        .into_iter()
                        .filter(move |pane| section.panes.kind_of(*pane) == Some(kind))
                        .map(move |pane| (id, pane))
                })
                .collect()
        };
        let drafts = kind_panes(self, PaneKind::PostEditor);
        let gone: Vec<(u32, u32)> = self.posts.drafts.keys().filter(|key| !drafts.contains(key)).copied().collect();
        for key in gone {
            if let Some(open) = self.posts.drafts.remove(&key).and_then(|pane| pane.open) {
                open.doc.update(cx, |doc, cx| doc.close(cx));
            }
        }
        let calendars = kind_panes(self, PaneKind::Calendar);
        self.posts.calendars.retain(|key, _| calendars.contains(key));

        let active = self.sections.active().id;
        for key in drafts.into_iter().filter(|key| key.0 == active) {
            self.draft_pane(key, window, cx);
        }
        for key in calendars.into_iter().filter(|key| key.0 == active) {
            self.posts.calendars.entry(key).or_insert_with(|| CalendarPane {
                month: Month::of(post_plan::today()),
                wide: true,
                cell: (0., 0.),
            });
        }
    }

    /// The state of the Post Draft pane `key`, made the first time.
    pub(super) fn draft_pane(&mut self, key: (u32, u32), window: &mut Window, cx: &mut Context<Self>) -> &mut DraftPane {
        if !self.posts.drafts.contains_key(&key) {
            let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search posts"));
            let subscription = cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            self.posts.drafts.insert(
                key,
                DraftPane {
                    open: None,
                    search,
                    narrow: false,
                    show_list: true,
                    _search: subscription,
                },
            );
        }
        self.posts.drafts.get_mut(&key).expect("just made")
    }

    /// Lists the folder's posts again, off the UI thread.
    fn list_posts(&mut self, cx: &mut Context<Self>) {
        self.posts.generation += 1;
        let Some(folder) = self.posts.folder.clone() else {
            self.posts.listing = None;
            return;
        };
        let generation = self.posts.generation;
        let task = cx.background_spawn(async move {
            Workspace::open(&folder).and_then(|workspace| workspace.list_posts(platforms()))
        });
        self.posts.listing = Some(cx.spawn(async move |this, cx| {
            let listed = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.posts.generation != generation {
                    return;
                }
                match listed {
                    Ok(entries) => {
                        shell.posts.entries = entries;
                        shell.posts.list_error = None;
                        // Unsaved changes show over what the disk says.
                        shell.posts_from_open_docs(cx);
                    }
                    Err(error) => {
                        shell.posts.list_error = Some(tree_model::error_text(&error));
                    }
                }
                shell.posts.listed = true;
                cx.notify();
            });
        }));
    }

    /// Something in the folder changed on disk: the posts are listed again
    /// once the changes settle.
    pub(super) fn posts_disk_changed(&mut self, cx: &mut Context<Self>) {
        if self.posts.folder.is_none() {
            return;
        }
        self.posts.relist = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELIST_DELAY).await;
            let _ = this.update(cx, |shell, cx| shell.list_posts(cx));
        }));
    }

    /// The entries of the posts open with unsaved changes take what their
    /// fields say.
    fn posts_from_open_docs(&mut self, cx: &App) {
        for pane in self.posts.drafts.values() {
            let Some(open) = &pane.open else {
                continue;
            };
            let doc = open.doc.read(cx);
            if let (Some(rel), true) = (doc.rel(), doc.is_dirty())
                && let Some(entry) = self.posts.entries.iter_mut().find(|entry| entry.path.as_str() == rel)
            {
                entry.post = doc.post().clone();
            }
        }
    }

    /// Opens `doc` in the Post Draft pane `key`, closing what it showed.
    fn show_post_doc(&mut self, key: (u32, u32), doc: Entity<PostDoc>, window: &mut Window, cx: &mut Context<Self>) {
        let subscriptions = [
            cx.observe(&doc, |_, _, cx| cx.notify()),
            cx.subscribe_in(&doc, window, |shell, doc, event: &PostEvent, window, cx| {
                shell.on_post_event(doc, event, window, cx);
            }),
        ];
        let pane = self.draft_pane(key, window, cx);
        pane.show_list = false;
        let old = pane.open.replace(OpenPost {
            doc,
            _subscriptions: subscriptions,
        });
        if let Some(old) = old {
            old.doc.update(cx, |doc, cx| doc.close(cx));
        }
        cx.notify();
    }

    fn on_post_event(&mut self, doc: &Entity<PostDoc>, event: &PostEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rel = doc.read(cx).rel().map(str::to_string);
        match event {
            PostEvent::Changed => {
                if let Some(rel) = &rel {
                    let post = doc.read(cx).post().clone();
                    if let Some(entry) = self.posts.entries.iter_mut().find(|entry| entry.path.as_str() == rel) {
                        entry.post = post;
                    }
                }
            }
            PostEvent::Created(rel) => {
                let post = doc.read(cx).post().clone();
                if let Ok(path) = RelPath::new(rel)
                    && !self.posts.entries.iter().any(|entry| entry.path == path)
                {
                    self.posts.entries.insert(
                        0,
                        PostEntry {
                            path,
                            post,
                            modified: Some(SystemTime::now()),
                        },
                    );
                }
                self.log_info(format!("Created the post {rel}"), cx);
            }
            PostEvent::Saved => {
                // Newest change first.
                if let Some(rel) = &rel
                    && let Some(at) = self.posts.entries.iter().position(|entry| entry.path.as_str() == rel)
                {
                    let mut entry = self.posts.entries.remove(at);
                    entry.modified = Some(SystemTime::now());
                    self.posts.entries.insert(0, entry);
                }
            }
            PostEvent::SaveFailed(reason) => {
                let what = match &rel {
                    Some(rel) => format!("Could not save {rel}: {reason}"),
                    None => format!("Could not create the post: {reason}"),
                };
                self.log_error(&what, cx);
                overlays::notify_error(what, window, cx);
            }
            PostEvent::Trouble(what) => {
                self.log_warning(format!("{} {what}", rel.as_deref().unwrap_or("A post")), cx);
            }
            PostEvent::Copied(what) => {
                let text = if what == "base" {
                    "Copied the base text.".to_string()
                } else {
                    format!("Copied the {what} text. Paste it into {what} to post it.")
                };
                self.show_post_notice(text, cx);
            }
        }
        cx.notify();
    }

    /// A short note in the status bar, for a few seconds.
    fn show_post_notice(&mut self, text: String, cx: &mut Context<Self>) {
        self.posts.notice = Some(text.into());
        self.posts.notice_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ui::POST_NOTICE_MS)).await;
            let _ = this.update(cx, |shell, cx| {
                shell.posts.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The note in the status bar, while there is one.
    pub(super) fn render_posts_notice(&self, cx: &App) -> Option<impl IntoElement> {
        let notice = self.posts.notice.clone()?;
        Some(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(notice),
        )
    }

    /// Opens the post at `rel` in the Post Draft pane `key`.
    pub(super) fn open_post_in(&mut self, key: (u32, u32), rel: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.posts.folder.clone() else {
            return;
        };
        let pane = self.draft_pane(key, window, cx);
        if let Some(open) = &pane.open
            && open.doc.read(cx).rel() == Some(rel)
        {
            pane.show_list = false;
            cx.notify();
            return;
        }
        let writer = self.notes.writer();
        let rel = rel.to_string();
        let doc = cx.new(|cx| PostDoc::open(PathBuf::from(folder), rel, writer, window, cx));
        self.show_post_doc(key, doc, window, cx);
    }

    /// A new draft, planned for `date`, in the Post Draft pane `key`, with
    /// the cursor in its title.
    pub(super) fn new_draft_in(&mut self, key: (u32, u32), date: Option<Day>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.posts.folder.clone() else {
            overlays::notify_info("Open a folder first.".to_string(), window, cx);
            return;
        };
        let writer = self.notes.writer();
        let doc = cx.new(|cx| PostDoc::new_draft(PathBuf::from(folder), writer, date, window, cx));
        doc.update(cx, |doc, cx| doc.focus_title(window, cx));
        self.show_post_doc(key, doc, window, cx);
    }

    /// The Post Draft pane a post opens in: the focused pane if it is one,
    /// else the section's first, else a new one.
    fn post_draft_pane(&mut self, cx: &mut Context<Self>) -> (u32, u32) {
        let find = |shell: &Self| {
            let active = shell.sections.active();
            let focused = active.panes.focused();
            let is_draft = |pane: &u32| active.panes.kind_of(*pane) == Some(PaneKind::PostEditor);
            is_draft(&focused)
                .then_some(focused)
                .or_else(|| active.panes.leaf_ids().into_iter().find(is_draft))
        };
        let pane = match find(self) {
            Some(pane) => pane,
            None => {
                self.open(PaneKind::PostEditor, cx);
                find(self).unwrap_or_else(|| self.sections.active().panes.focused())
            }
        };
        (self.sections.active().id, pane)
    }

    /// A chip of the calendar was clicked: its post opens in a Post Draft
    /// pane of the section.
    pub(super) fn open_post(&mut self, rel: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.post_draft_pane(cx);
        self.open_post_in(key, rel, window, cx);
    }

    /// A day of the calendar was clicked: a new draft for that day.
    pub(super) fn new_draft_on(&mut self, day: Day, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.post_draft_pane(cx);
        self.new_draft_in(key, Some(day), window, cx);
    }

    /// A chip was dropped on a day (or on the undated posts): the post is
    /// planned for that day and saved. A post open in a Post Draft pane
    /// changes there, with its unsaved changes; any other is read again and
    /// only its `date` line is rewritten (a file that is no longer a post,
    /// or that changes between the read and the write, is left alone).
    pub(super) fn move_post(&mut self, rel: &str, day: Option<Day>, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.posts.drafts.values().find_map(|pane| {
            let open = pane.open.as_ref()?;
            (open.doc.read(cx).rel() == Some(rel)).then(|| open.doc.clone())
        });
        if let Some(doc) = open {
            doc.update(cx, |doc, cx| doc.set_date(day, window, cx));
            return;
        }
        let (Some(folder), Ok(path)) = (self.posts.folder.clone(), RelPath::new(rel)) else {
            return;
        };
        // Shown at once; the listing after the save confirms it. Dropped on
        // its own day, nothing changes.
        if let Some(entry) = self.posts.entries.iter_mut().find(|entry| entry.path == path) {
            if entry.post.date == day {
                return;
            }
            entry.post.date = day;
        }
        cx.notify();
        let answer = self
            .notes
            .writer()
            .with_folder(PathBuf::from(folder), move |workspace| workspace.set_post_date(&path, day, platforms()));
        let rel = rel.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(moved) = answer.await else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| match moved {
                Ok(_) => shell.list_posts(cx),
                Err(error) => {
                    let what = format!("Could not move {rel}: {}", tree_model::error_text(&error));
                    shell.log_error(&what, cx);
                    overlays::notify_error(what, window, cx);
                    shell.list_posts(cx);
                }
            });
        })
        .detach();
    }

    /// The file tree renamed or moved `from` to `to` (a file or a folder):
    /// the open posts there follow.
    pub(super) fn posts_renamed(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        for pane in self.posts.drafts.values() {
            let Some(open) = &pane.open else {
                continue;
            };
            let moved = open.doc.read(cx).rel().and_then(|rel| moved_path(rel, from, to));
            if let Some(rel) = moved {
                open.doc.update(cx, |doc, cx| doc.relocate(rel, cx));
            }
        }
        cx.notify();
    }

    /// The file tree moved `path` to the trash (a file or a folder): the
    /// posts there close without saving, and their panes show the list.
    pub(super) fn posts_trashed(&mut self, path: &str, cx: &mut Context<Self>) {
        for pane in self.posts.drafts.values_mut() {
            let gone = pane.open.as_ref().is_some_and(|open| {
                open.doc.read(cx).rel().and_then(|rel| moved_path(rel, path, path)).is_some()
            });
            if gone && let Some(open) = pane.open.take() {
                open.doc.update(cx, |doc, _| doc.discard());
                pane.show_list = true;
            }
        }
        cx.notify();
    }

    /// Before quitting, ahead of waiting for the writer: every open post's
    /// unsaved changes are queued to be written.
    pub(super) fn save_posts(&mut self, cx: &mut Context<Self>) {
        for pane in self.posts.drafts.values() {
            if let Some(open) = &pane.open {
                open.doc.update(cx, |doc, cx| doc.save(false, cx));
            }
        }
    }

    /// Two panes swapped what they show: their posts and months go with it.
    pub(super) fn swap_posts(&mut self, section: u32, a: u32, b: u32) {
        let drafts = &mut self.posts.drafts;
        let (first, second) = (drafts.remove(&(section, a)), drafts.remove(&(section, b)));
        drafts.extend(first.map(|pane| ((section, b), pane)));
        drafts.extend(second.map(|pane| ((section, a), pane)));
        let calendars = &mut self.posts.calendars;
        let (first, second) = (calendars.remove(&(section, a)), calendars.remove(&(section, b)));
        calendars.extend(first.map(|pane| ((section, b), pane)));
        calendars.extend(second.map(|pane| ((section, a), pane)));
    }
}

/// Where `rel` is after `from` became `to`: itself, or inside it.
fn moved_path(rel: &str, from: &str, to: &str) -> Option<String> {
    if rel == from {
        return Some(to.to_string());
    }
    let inside = rel.strip_prefix(from)?.strip_prefix('/')?;
    Some(format!("{to}/{inside}"))
}

#[cfg(test)]
mod tests {
    use super::moved_path;

    #[test]
    fn an_open_post_follows_its_file_or_folder() {
        assert_eq!(moved_path("posts/a.md", "posts/a.md", "posts/b.md").as_deref(), Some("posts/b.md"));
        assert_eq!(moved_path("posts/a.md", "posts", "drafts").as_deref(), Some("drafts/a.md"));
        assert_eq!(moved_path("posts/a.md", "post", "x"), None);
        assert_eq!(moved_path("posts/a.md", "posts/b.md", "posts/c.md"), None);
        // Trashed: a path is under itself.
        assert!(moved_path("posts/sub/a.md", "posts/sub", "posts/sub").is_some());
    }
}

/// The colour of a post's status: grey idea, amber draft, blue ready,
/// green posted (the theme's own colours).
pub(super) fn status_colour(status: app_core::posts::PostStatus, cx: &App) -> Hsla {
    use app_core::posts::PostStatus;
    let theme = cx.theme();
    match status {
        PostStatus::Idea => theme.muted_foreground,
        PostStatus::Draft => theme.warning,
        PostStatus::Ready => theme.info,
        PostStatus::Posted => theme.success,
    }
}
