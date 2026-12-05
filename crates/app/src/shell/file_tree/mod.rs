//! The file tree in the sidebar card: the open folder, listed lazily from
//! app-core and drawn as a virtualised list (`render`).
//!
//! Every app-core call runs on the background executor (`crate::tree_io`);
//! results come back to the UI thread and go through `crate::tree_model`,
//! which drops stale ones. A result from a folder that is no longer open
//! is dropped here, by `generation`. A watcher re-lists what changed.

mod render;

use std::ops::Range;
use std::sync::Arc;

use app_core::{FsError, RelPath, WatchEvent, Watcher, Workspace};
use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedReceiver;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::overlays;
use crate::commands::{Command, FILE_TREE_CONTEXT};
use crate::tree_io::{self, FileOp, OpDone};
use crate::tree_model::{self, Listed, Reload, Step, TreeModel};

actions!(
    file_tree,
    [
        SelectPrevious,
        SelectNext,
        StepRight,
        StepLeft,
        Activate,
        CancelEdit
    ]
);

/// The tree's own keys, only while focus is in it. A name field inside it
/// takes the same keys first; these then do nothing while it is open.
pub(super) fn bind_keys(cx: &mut App) {
    let context = Some(FILE_TREE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, context),
        KeyBinding::new("down", SelectNext, context),
        KeyBinding::new("right", StepRight, context),
        KeyBinding::new("left", StepLeft, context),
        KeyBinding::new("enter", Activate, context),
        KeyBinding::new("escape", CancelEdit, context),
    ]);
}

/// Who asked for a folder; a failure is handled differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The saved folder at start-up. If it is gone the tree shows the empty
    /// state without a word, and the folder stays remembered.
    Restore,
    /// Picked by the user or given with `--folder`. A failure says why and
    /// keeps the folder that was open.
    User,
}

pub enum FileTreeEvent {
    /// A file was opened (activated); there are no viewers yet.
    OpenFile(RelPath),
    /// Another folder is shown, or none.
    FolderChanged,
    /// The tree renamed or moved a file or a folder.
    Renamed { from: RelPath, to: RelPath },
    /// The tree moved a file or a folder to the trash.
    Trashed(RelPath),
    /// The user asked to move this file or folder to the trash. Nothing has
    /// moved yet: the shell saves the open notes under it first, then calls
    /// `trash_saved` (or `trash_refused` when a note cannot be saved).
    Trashing(RelPath),
    /// Something in the folder changed on disk (seen by the watcher).
    DiskChanged,
}

impl EventEmitter<FileTreeEvent> for FileTree {}

/// A row being renamed, or a new entry being named.
struct Edit {
    target: EditTarget,
    input: Entity<InputState>,
    /// Why the typed name cannot be used; shown under the field.
    error: Option<String>,
    /// The change is on its way to disk.
    busy: bool,
    _subscription: Subscription,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum EditTarget {
    Rename { path: RelPath },
    New { parent: RelPath, is_dir: bool },
}

pub struct FileTree {
    /// The folder shown or being opened; saved as the last workspace. Kept
    /// when a saved folder could not be opened at start-up.
    folder: Option<String>,
    /// The open folder; `None` shows the empty state.
    workspace: Option<Arc<Workspace>>,
    /// Bumped whenever the open folder changes; older results are dropped.
    generation: u64,
    /// The newest open request; an older one that finishes later is dropped.
    open_request: u64,
    opening: bool,
    /// Commands that came while the folder was opening; they run once it
    /// is open and every listing asked for has come back.
    queued: Vec<Command>,
    /// Folders to open and an entry to select once the folder opens
    /// (`--expand`, `--select`).
    reveal_at_open: Option<(Vec<RelPath>, Option<RelPath>)>,
    model: TreeModel,
    watcher: Option<Watcher>,
    _watch_task: Option<Task<()>>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    edit: Option<Edit>,
    /// Scroll the selection into view once it shows (after a create or a
    /// rename lands).
    reveal_pending: bool,
    /// Trashes asked for and waiting for the shell to save the notes under
    /// them, each with the folder's `generation` it was asked in.
    trash_waiting: Vec<(RelPath, u64)>,
    _quit: Subscription,
}

impl FileTree {
    /// A tree that opens `folder` (the saved one) if it still exists.
    pub fn new(folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut tree = Self {
            folder: None,
            workspace: None,
            generation: 0,
            open_request: 0,
            opening: false,
            queued: Vec::new(),
            reveal_at_open: None,
            model: TreeModel::new(),
            watcher: None,
            _watch_task: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            edit: None,
            reveal_pending: false,
            trash_waiting: Vec::new(),
            // The watcher stops with the app, whatever else holds the tree.
            _quit: cx.on_app_quit(|tree, _| {
                tree.watcher = None;
                tree._watch_task = None;
                async {}
            }),
        };
        if let Some(folder) = folder {
            tree.open_folder(folder, Origin::Restore, window, cx);
        }
        tree
    }

    /// The folder to save as the last workspace.
    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    /// Whether a folder is open, not only remembered after it could not
    /// be opened.
    pub fn is_open(&self) -> bool {
        self.workspace.is_some()
    }

    /// Selects `path` with the folders above it open, scrolls to it and
    /// gives the tree the keyboard (Show in File Tree).
    pub fn reveal(&mut self, path: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() {
            return;
        }
        self.end_edit(window, cx);
        self.model.expand_ancestors(&path);
        self.model.select_expected(path);
        self.reveal_pending = true;
        self.focus.focus(window, cx);
        self.sync(window, cx);
        cx.notify();
    }

    /// Once the folder being opened is shown: opens `expand` (and the
    /// folders above), and selects `select`. For start-up flags.
    pub fn reveal_when_open(&mut self, expand: Vec<RelPath>, select: Option<RelPath>) {
        self.reveal_at_open = Some((expand, select));
    }

    /// Shows `path` (a file the app just wrote, such as an export): the
    /// folders above it open, and it is selected and scrolled to once it is
    /// listed.
    pub fn reveal(&mut self, path: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        let parent = path.parent().unwrap_or_default();
        self.model.expand_ancestors(&path);
        self.model.select_expected(path);
        self.reveal_pending = true;
        self.list(parent, window, cx);
        self.sync(window, cx);
        cx.notify();
    }

    // --- Opening a folder ---------------------------------------------

    /// Asks the system for a folder, then opens it.
    pub fn prompt_for_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = match answer.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    let _ = this.update_in(cx, |_, window, cx| {
                        overlays::notify_error(
                            format!("The folder picker failed: {error}"),
                            window,
                            cx,
                        );
                    });
                    None
                }
                // Cancelled.
                _ => None,
            };
            let Some(path) = picked else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                match path.into_os_string().into_string() {
                    Ok(folder) => this.open_folder(folder, Origin::User, window, cx),
                    Err(_) => overlays::notify_error(
                        "That folder's path is not valid Unicode.".to_string(),
                        window,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    /// Opens `folder` and starts watching it, off the UI thread. The folder
    /// that is open stays until the new one is ready.
    pub fn open_folder(
        &mut self,
        folder: String,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.folder.replace(folder.clone());
        self.open_request += 1;
        let request = self.open_request;
        self.opening = true;
        cx.notify();
        let task = cx.background_spawn({
            let folder = folder.clone();
            async move {
                let workspace = tree_io::open(&folder)?;
                let watch = tree_io::watch(&workspace);
                Ok::<_, FsError>((workspace, watch))
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.open_request != request {
                    return;
                }
                this.opening = false;
                match result {
                    Ok((workspace, watch)) => this.show_workspace(workspace, watch, window, cx),
                    Err(error) => {
                        if origin == Origin::User {
                            this.folder = previous;
                            overlays::notify_error(
                                format!(
                                    "Could not open {}: {}",
                                    tree_model::folder_label(&folder),
                                    tree_model::error_text(&error)
                                ),
                                window,
                                cx,
                            );
                        }
                        this.queued.clear();
                        this.reveal_at_open = None;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn show_workspace(
        &mut self,
        workspace: Arc<Workspace>,
        watch: Result<(Watcher, UnboundedReceiver<WatchEvent>), FsError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_workspace(cx);
        self.workspace = Some(workspace);
        match watch {
            Ok((watcher, events)) => {
                self.watcher = Some(watcher);
                self.follow_changes(events, window, cx);
            }
            Err(error) => overlays::notify_warning(
                format!(
                    "Changes on disk will show only after Refresh ({})",
                    tree_model::error_text(&error)
                ),
                window,
                cx,
            ),
        }
        if let Some((expand, select)) = self.reveal_at_open.take() {
            for dir in expand {
                self.model.expand_ancestors(&dir);
                self.model.expand(&dir);
            }
            if let Some(path) = select {
                self.model.expand_ancestors(&path);
                self.model.select_expected(path);
                self.reveal_pending = true;
            }
        }
        cx.emit(FileTreeEvent::FolderChanged);
        self.sync(window, cx);
        cx.notify();
    }

    /// Runs the commands that waited for the folder to open.
    fn run_queued(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for command in std::mem::take(&mut self.queued) {
            self.run(command, window, cx);
        }
    }

    /// Forgets the open folder: stops the watcher (off the UI thread) and
    /// drops everything listed. Results still on their way are dropped by
    /// the new generation.
    fn close_workspace(&mut self, cx: &mut Context<Self>) {
        if let Some(watcher) = self.watcher.take() {
            cx.background_spawn(async move { drop(watcher) }).detach();
        }
        self._watch_task = None;
        self.generation += 1;
        self.workspace = None;
        self.model = TreeModel::new();
        self.scroll = UniformListScrollHandle::new();
        self.edit = None;
        self.reveal_pending = false;
    }

    /// The open folder vanished (deleted, moved, or its drive is gone).
    fn lose_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .folder
            .as_deref()
            .map(tree_model::folder_label)
            .unwrap_or_default();
        self.close_workspace(cx);
        cx.emit(FileTreeEvent::FolderChanged);
        overlays::notify_warning(
            format!("\u{201c}{name}\u{201d} is no longer available."),
            window,
            cx,
        );
        cx.notify();
    }

    // --- Listing --------------------------------------------------------

    /// Re-lists what changed on disk, batch by batch, until the folder
    /// closes (dropping the task ends it).
    fn follow_changes(
        &mut self,
        mut events: UnboundedReceiver<WatchEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.generation;
        self._watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some(first) = events.next().await {
                // Whatever else is already waiting goes in the same reload.
                let mut batch = vec![first];
                while let Ok(more) = events.try_recv() {
                    batch.push(more);
                }
                let reload = tree_model::merge_events(batch);
                let alive = this.update_in(cx, |this, window, cx| {
                    if this.generation == generation {
                        this.reload(&reload, window, cx);
                        cx.emit(FileTreeEvent::DiskChanged);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn reload(&mut self, reload: &Reload, window: &mut Window, cx: &mut Context<Self>) {
        for dir in self.model.reload_targets(reload) {
            self.list(dir, window, cx);
        }
    }

    /// Lists `dir` on the background executor.
    fn list(&mut self, dir: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.clone() else {
            return;
        };
        let ticket = self.model.begin_listing(&dir);
        let generation = self.generation;
        let task = cx.background_spawn({
            let dir = dir.clone();
            async move { tree_io::list(&workspace, &dir) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation == generation {
                    this.listed(dir, ticket, result, window, cx);
                }
            });
        })
        .detach();
    }

    fn listed(
        &mut self,
        dir: RelPath,
        ticket: u64,
        result: Result<tree_model::Listing, FsError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.model.finish_listing(&dir, ticket, result) {
            // Nothing changed, unless commands wait for listings to settle.
            Listed::Stale if self.queued.is_empty() => return,
            Listed::Stale => {}
            Listed::Applied => {}
            Listed::Gone if dir.is_root() => return self.lose_root(window, cx),
            Listed::Gone => {}
            Listed::Failed(error) => {
                overlays::notify_error(
                    format!(
                        "Could not list a folder: {}",
                        tree_model::error_text(&error)
                    ),
                    window,
                    cx,
                );
            }
        }
        // Rows are rebuilt once per frame, however many listings land.
        cx.notify();
    }

    /// Brings the rows up to date and lists the folders they now need.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.is_dirty() {
            for dir in self.model.rebuild() {
                self.list(dir, window, cx);
            }
            if self.reveal_pending
                && let Some(ix) = self.model.selected_ix()
            {
                self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
                self.reveal_pending = false;
            }
        }
        if !self.queued.is_empty() && self.workspace.is_some() && self.model.is_settled() {
            // Not in the middle of drawing: a command may move focus.
            cx.defer_in(window, |this, window, cx| this.run_queued(window, cx));
        }
    }

    /// Follows up what a key, click or command did.
    fn after_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        match step {
            Step::Nothing => return,
            // Its cached listing shows at once; a fresh one follows.
            Step::Expanded { dir, cached: true } => self.list(dir, window, cx),
            Step::Open(path) => cx.emit(FileTreeEvent::OpenFile(path)),
            Step::Expanded { .. } | Step::Moved | Step::Collapsed => {}
        }
        self.sync(window, cx);
        if let Some(ix) = self.model.selected_ix() {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    /// Lists every loaded folder again, and retries any that failed.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.forget_failures();
        for dir in self.model.loaded() {
            self.list(dir, window, cx);
        }
        self.sync(window, cx);
        cx.notify();
    }

    // --- Keys and pointer -----------------------------------------------

    fn on_select_previous(
        &mut self,
        _: &SelectPrevious,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.key_step(window, cx, TreeModel::select_previous);
    }

    fn on_select_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        self.key_step(window, cx, TreeModel::select_next);
    }

    fn on_step_right(&mut self, _: &StepRight, window: &mut Window, cx: &mut Context<Self>) {
        self.key_step(window, cx, TreeModel::step_right);
    }

    fn on_step_left(&mut self, _: &StepLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.key_step(window, cx, TreeModel::step_left);
    }

    fn on_activate(&mut self, _: &Activate, window: &mut Window, cx: &mut Context<Self>) {
        self.key_step(window, cx, TreeModel::activate);
    }

    fn on_cancel_edit(&mut self, _: &CancelEdit, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() {
            self.end_edit(window, cx);
        } else {
            cx.propagate();
        }
    }

    /// A tree key. While a name field is open its own keys win; the same
    /// key then reaches the tree too, and does nothing.
    fn key_step(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        step: impl FnOnce(&mut TreeModel) -> Step,
    ) {
        if self.edit.is_some() {
            return;
        }
        self.sync(window, cx);
        let step = step(&mut self.model);
        self.after_step(step, window, cx);
    }

    fn click_row(&mut self, path: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_renaming(&path) {
            // A click inside the name field.
            return;
        }
        self.end_edit(window, cx);
        self.focus.focus(window, cx);
        self.sync(window, cx);
        let step = self.model.click(&path);
        self.after_step(step, window, cx);
    }

    /// A right click selects the row its menu will act on.
    fn select_for_menu(&mut self, path: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_renaming(&path) {
            return;
        }
        self.end_edit(window, cx);
        self.focus.focus(window, cx);
        self.sync(window, cx);
        if self.model.select(&path) {
            cx.notify();
        }
    }

    /// A click below the rows clears the selection, so New File and New
    /// Folder go to the root.
    fn click_blank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_edit(window, cx);
        self.focus.focus(window, cx);
        self.model.clear_selection();
        cx.notify();
    }

    // --- Commands -------------------------------------------------------

    /// Runs a file command from the registry (menus, keys, palette, the
    /// header's buttons and the row menu).
    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if command == Command::OpenFolder {
            return self.prompt_for_folder(window, cx);
        }
        if self.workspace.is_none() {
            if self.opening {
                self.queued.push(command);
            } else {
                overlays::notify_info("Open a folder first.".to_string(), window, cx);
            }
            return;
        }
        self.sync(window, cx);
        match command {
            Command::NewFile => self.begin_new(false, window, cx),
            Command::NewFolder => self.begin_new(true, window, cx),
            Command::RefreshFileTree => self.refresh(window, cx),
            Command::CollapseAllFolders => {
                let step = self.model.collapse_all();
                self.after_step(step, window, cx);
            }
            // Nothing selected: the folder itself.
            Command::RevealInFileManager if self.model.selected_entry().is_none() => {
                self.perform(
                    FileOp::Locate {
                        path: RelPath::root(),
                    },
                    window,
                    cx,
                );
            }
            _ => {
                let Some(entry) = self.model.selected_entry().cloned() else {
                    overlays::notify_info("Select a file or folder first.".to_string(), window, cx);
                    return;
                };
                // The row the user chose is gone and the selection slid to
                // another one: that one does not get a change it was not
                // chosen for.
                let changes = matches!(command, Command::Rename | Command::Duplicate | Command::Trash);
                if changes && self.model.is_displaced() {
                    overlays::notify_info(
                        format!(
                            "The folder changed on disk, so \u{201c}{}\u{201d} is selected now without being chosen. \
                             Select it again first.",
                            entry.name
                        ),
                        window,
                        cx,
                    );
                    return;
                }
                let path = entry.path.clone();
                match command {
                    Command::Rename => self.begin_rename(&entry.name, path, window, cx),
                    Command::Duplicate => self.perform(FileOp::Duplicate { path }, window, cx),
                    Command::Trash => self.ask_trash(path, cx),
                    Command::RevealInFileManager => {
                        self.perform(FileOp::Locate { path }, window, cx)
                    }
                    Command::CopyRelativePath => {
                        cx.write_to_clipboard(ClipboardItem::new_string(path.to_string()));
                    }
                    _ => {}
                }
            }
        }
    }

    /// Runs a command of a row's context menu on that row, `path`, the one
    /// that was right-clicked: it is selected again first. When it is gone
    /// (the disk changed while the menu was open), says so and does nothing.
    pub fn run_on(&mut self, command: Command, path: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() {
            return;
        }
        self.sync(window, cx);
        if !self.model.select(&path) {
            overlays::notify_info(
                format!(
                    "\u{201c}{}\u{201d} is no longer there, so nothing was done.",
                    path.name().unwrap_or_default()
                ),
                window,
                cx,
            );
            cx.notify();
            return;
        }
        cx.notify();
        self.run(command, window, cx);
    }

    /// Asks the shell to save the open notes under `path` before it goes to
    /// the trash (`FileTreeEvent::Trashing`).
    fn ask_trash(&mut self, path: RelPath, cx: &mut Context<Self>) {
        self.trash_waiting.push((path.clone(), self.generation));
        cx.emit(FileTreeEvent::Trashing(path));
    }

    /// The open notes under `path` are saved: it goes to the trash now,
    /// if it was asked for in the folder that is still open.
    pub fn trash_saved(&mut self, path: &RelPath, window: &mut Window, cx: &mut Context<Self>) {
        let asked = (path.clone(), self.generation);
        let Some(at) = self.trash_waiting.iter().position(|waiting| *waiting == asked) else {
            self.trash_waiting.retain(|(_, generation)| *generation == self.generation);
            return;
        };
        self.trash_waiting.remove(at);
        self.perform(FileOp::Trash { path: path.clone() }, window, cx);
    }

    /// A note under `path` could not be saved: it stays where it is.
    pub fn trash_refused(&mut self, path: &RelPath) {
        if let Some(at) = self.trash_waiting.iter().position(|(waiting, _)| waiting == path) {
            self.trash_waiting.remove(at);
        }
    }

    /// Runs a file operation off the UI thread and applies its result.
    fn perform(&mut self, op: FileOp, window: &mut Window, cx: &mut Context<Self>) {
        self.perform_then(op, window, cx, |this, result, window, cx| match result {
            Ok(done) => this.applied(done, window, cx),
            Err(error) => overlays::notify_error(tree_model::error_text(&error), window, cx),
        });
    }

    fn perform_then(
        &mut self,
        op: FileOp,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<OpDone, FsError>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(workspace) = self.workspace.clone() else {
            return;
        };
        let generation = self.generation;
        let task = cx.background_spawn(async move { tree_io::run(&workspace, op) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation == generation {
                    then(this, result, window, cx);
                }
            });
        })
        .detach();
    }

    /// Shows what an operation did. The watcher would catch it too; listing
    /// the folder now makes it show without waiting for it.
    fn applied(&mut self, done: OpDone, window: &mut Window, cx: &mut Context<Self>) {
        let parent_of = |path: &RelPath| path.parent().unwrap_or_default();
        match done {
            OpDone::Created(path) | OpDone::Duplicated(path) => {
                let parent = parent_of(&path);
                self.model.select_expected(path);
                self.reveal_pending = true;
                self.list(parent, window, cx);
            }
            OpDone::Renamed { from, to } => {
                self.model.renamed(&from, &to);
                self.reveal_pending = true;
                self.list(parent_of(&to), window, cx);
                cx.emit(FileTreeEvent::Renamed { from, to });
            }
            OpDone::Trashed(path) => {
                self.model.trashed(&path);
                self.list(parent_of(&path), window, cx);
                cx.emit(FileTreeEvent::Trashed(path.clone()));
                overlays::notify_info(
                    format!(
                        "Moved \u{201c}{}\u{201d} to the {}.",
                        path.name().unwrap_or_default(),
                        tree_model::trash_place()
                    ),
                    window,
                    cx,
                );
            }
            OpDone::Located(path) => cx.reveal_path(&path),
        }
        self.sync(window, cx);
        cx.notify();
    }

    // --- Naming: rename and new entries ----------------------------------

    fn is_renaming(&self, path: &RelPath) -> bool {
        matches!(
            &self.edit,
            Some(Edit { target: EditTarget::Rename { path: editing }, .. }) if editing == path
        )
    }

    fn begin_new(&mut self, is_dir: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.end_edit(window, cx);
        let (new, step) = self.model.begin_new_entry(is_dir);
        if let Step::Expanded { dir, cached: true } = step {
            self.list(dir, window, cx);
        }
        let target = EditTarget::New {
            parent: new.parent,
            is_dir,
        };
        self.start_edit(target, "", 0..0, window, cx);
        self.sync(window, cx);
        if let Some(ix) = self.model.new_entry_ix() {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    fn begin_rename(
        &mut self,
        name: &str,
        path: RelPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_edit(window, cx);
        let is_dir = self
            .model
            .selected_entry()
            .is_some_and(|entry| entry.kind == app_core::EntryKind::Dir);
        let selection = tree_model::rename_selection(name, is_dir);
        self.start_edit(EditTarget::Rename { path }, name, selection, window, cx);
        if let Some(ix) = self.model.selected_ix() {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    /// Opens the name field with `text`, `selection` selected, and focuses it.
    fn start_edit(
        &mut self,
        target: EditTarget,
        text: &str,
        selection: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text.to_string()));
        input.update(cx, |input, cx| {
            input.set_selected_range(selection, cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let name = input.read(cx).value();
                    this.name_typed(&name, cx);
                }
                InputEvent::PressEnter { .. } => this.confirm_edit(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        self.edit = Some(Edit {
            target,
            input,
            error: None,
            busy: false,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Checks the name as it is typed.
    fn name_typed(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(edit) = self.edit.as_mut() {
            edit.error = tree_model::name_problem(name);
            cx.notify();
        }
    }

    /// Enter in the name field: creates or renames, or says why not.
    fn confirm_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.as_mut() else {
            return;
        };
        if edit.busy {
            return;
        }
        let name = edit.input.read(cx).value().to_string();
        if let Some(problem) = tree_model::name_problem(&name) {
            edit.error = Some(problem);
            cx.notify();
            return;
        }
        let op = match &edit.target {
            EditTarget::Rename { path } if path.name() == Some(name.as_str()) => {
                return self.end_edit(window, cx);
            }
            EditTarget::Rename { path } => FileOp::Rename {
                path: path.clone(),
                name,
            },
            EditTarget::New {
                parent,
                is_dir: false,
            } => FileOp::NewFile {
                parent: parent.clone(),
                name,
            },
            EditTarget::New {
                parent,
                is_dir: true,
            } => FileOp::NewFolder {
                parent: parent.clone(),
                name,
            },
        };
        edit.busy = true;
        let field = edit.input.clone();
        let new_file = matches!(op, FileOp::NewFile { .. });
        self.perform_then(op, window, cx, move |this, result, window, cx| {
            // The field may have been closed meanwhile; the change still
            // happened on disk.
            let same = this.edit.as_ref().is_some_and(|edit| edit.input == field);
            match result {
                Ok(done) => {
                    if same {
                        this.end_edit(window, cx);
                    }
                    // A new file opens at once; a new folder only shows.
                    let opens = match &done {
                        OpDone::Created(path) if new_file => Some(path.clone()),
                        _ => None,
                    };
                    this.applied(done, window, cx);
                    if let Some(path) = opens {
                        cx.emit(FileTreeEvent::OpenFile(path));
                    }
                }
                Err(error) => match this.edit.as_mut().filter(|_| same) {
                    // The field stays open with the reason under it.
                    Some(edit) => {
                        edit.busy = false;
                        edit.error = Some(tree_model::error_text(&error));
                        cx.notify();
                    }
                    None => overlays::notify_error(tree_model::error_text(&error), window, cx),
                },
            }
        });
        cx.notify();
    }

    /// Closes the name field (Escape, or the user moved on) and gives focus
    /// back to the tree.
    fn end_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.take().is_none() {
            return;
        }
        self.model.end_new_entry();
        self.focus.focus(window, cx);
        cx.notify();
    }
}
