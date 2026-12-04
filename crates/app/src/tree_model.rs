//! The file tree's model: which folders are loaded and expanded, the flat
//! list of visible rows built from them, the selection, and the bookkeeping
//! that drops stale listings.
//!
//! Pure: no GPUI and no disk access. The view runs app-core on the
//! background executor (see `tree_io`) and hands the results in here; the
//! model decides what they change and which folders to list next.
//!
//! - Listing is lazy: a folder is listed when it is first shown expanded.
//!   `rebuild` reports those folders; the view lists them.
//! - Every listing request gets a ticket. A result is applied only if its
//!   ticket is the newest for that folder and the folder is still wanted
//!   (the root, expanded, or already loaded); anything else is stale.
//! - Selection is kept by path, so it survives re-listing and re-sorting.

use std::collections::{HashMap, HashSet};
use std::io;
use std::ops::Range;
use std::sync::Arc;

use app_core::{Entry, EntryKind, FsError, NameError, RelPath, WatchEvent, validate_name};

/// One folder's entries, in app-core's order (folders first, natural order).
pub type Listing = Vec<Arc<Entry>>;

/// A visible row of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Folders between the root and the row: 0 for the root's own entries.
    pub depth: usize,
    pub kind: RowKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowKind {
    /// A file, folder or link; `expanded` only for a folder showing its
    /// children.
    Entry { entry: Arc<Entry>, expanded: bool },
    /// The name field of a file or folder being created, first in its
    /// folder.
    NewEntry { is_dir: bool },
}

impl Row {
    pub fn entry(&self) -> Option<&Arc<Entry>> {
        match &self.kind {
            RowKind::Entry { entry, .. } => Some(entry),
            RowKind::NewEntry { .. } => None,
        }
    }

    pub fn path(&self) -> Option<&RelPath> {
        self.entry().map(|entry| &entry.path)
    }

    fn is_dir(&self) -> bool {
        self.entry()
            .is_some_and(|entry| entry.kind == EntryKind::Dir)
    }

    fn is_expanded(&self) -> bool {
        matches!(self.kind, RowKind::Entry { expanded: true, .. })
    }
}

/// A file or folder being created: where, and which.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEntry {
    pub parent: RelPath,
    pub is_dir: bool,
}

/// The rows and the expanded folders that have no listing yet.
#[derive(Debug, Default)]
pub struct Built {
    pub rows: Vec<Row>,
    pub missing: Vec<RelPath>,
}

/// The visible rows: the root's entries, and under every expanded folder
/// its own, depth first. A collapsed folder's descendants are skipped
/// whole. An expanded folder without a listing shows no children and is
/// reported in `missing`; so is the root.
pub fn build_rows(
    listings: &HashMap<RelPath, Listing>,
    expanded: &HashSet<RelPath>,
    new_entry: Option<&NewEntry>,
) -> Built {
    let mut built = Built::default();
    let new_row = |parent: &RelPath, depth: usize, rows: &mut Vec<Row>| {
        if let Some(new) = new_entry.filter(|new| new.parent == *parent) {
            rows.push(Row {
                depth,
                kind: RowKind::NewEntry { is_dir: new.is_dir },
            });
        }
    };
    let root = RelPath::root();
    new_row(&root, 0, &mut built.rows);
    // Each level: the entries still to emit, and their depth.
    let mut stack: Vec<(&[Arc<Entry>], usize)> = Vec::new();
    match listings.get(&root) {
        Some(listing) => stack.push((listing.as_slice(), 0)),
        None => built.missing.push(root),
    }
    while let Some(top) = stack.last_mut() {
        let (entries, depth) = *top;
        let Some((entry, rest)) = entries.split_first() else {
            stack.pop();
            continue;
        };
        top.0 = rest;
        let open = entry.kind == EntryKind::Dir && expanded.contains(&entry.path);
        built.rows.push(Row {
            depth,
            kind: RowKind::Entry {
                entry: Arc::clone(entry),
                expanded: open,
            },
        });
        if open {
            new_row(&entry.path, depth + 1, &mut built.rows);
            match listings.get(&entry.path) {
                Some(children) => stack.push((children.as_slice(), depth + 1)),
                None => built.missing.push(entry.path.clone()),
            }
        }
    }
    built
}

/// What a key, click or command did to the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// The selection moved.
    Moved,
    /// A folder opened. With `cached`, its old listing shows until a fresh
    /// one arrives; the view should list it again.
    Expanded {
        dir: RelPath,
        cached: bool,
    },
    Collapsed,
    /// A file was opened (activated).
    Open(RelPath),
}

/// What became of a listing handed to `finish_listing`.
#[derive(Debug)]
pub enum Listed {
    Applied,
    /// A newer request is out, or the folder is no longer wanted: dropped.
    Stale,
    /// The folder no longer exists; it and everything under it was dropped.
    Gone,
    /// The folder could not be listed. It is not listed again by itself
    /// (only when expanded again or refreshed).
    Failed(FsError),
}

/// Folders to list again after a file system change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reload {
    /// Everything that is loaded (events were lost).
    All,
    /// Folders whose listing changed, and folders whose ignore rules changed
    /// (everything loaded under them is listed again too).
    Dirs {
        dirs: Vec<RelPath>,
        subtrees: Vec<RelPath>,
    },
}

/// Merges watcher batches that arrived together into one reload.
pub fn merge_events(events: impl IntoIterator<Item = WatchEvent>) -> Reload {
    let mut dirs: Vec<RelPath> = Vec::new();
    let mut subtrees: Vec<RelPath> = Vec::new();
    for event in events {
        match event {
            WatchEvent::Rescan => return Reload::All,
            WatchEvent::Changed(changes) => {
                dirs.extend(changes.dirs);
                subtrees.extend(changes.subtrees);
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    subtrees.sort();
    subtrees.dedup();
    Reload::Dirs { dirs, subtrees }
}

/// The file tree's state. See the module comment.
#[derive(Debug, Default)]
pub struct TreeModel {
    listings: HashMap<RelPath, Listing>,
    expanded: HashSet<RelPath>,
    /// Newest ticket per folder with a listing on its way.
    pending: HashMap<RelPath, u64>,
    /// Folders whose last listing failed; not retried by themselves.
    failed: HashSet<RelPath>,
    next_ticket: u64,
    new_entry: Option<NewEntry>,
    rows: Vec<Row>,
    /// The rows no longer match the state; `rebuild` before reading them.
    dirty: bool,
    selected: Option<RelPath>,
    selected_ix: Option<usize>,
    /// The selected path is expected to appear (just created or renamed):
    /// keep it while it is not listed yet.
    awaiting: bool,
    /// The selected row went away and the selection slid to the row that
    /// took its place: nobody chose it, so it does not take a rename, a
    /// duplicate or a trash until it is selected again.
    displaced: bool,
    /// What the user just moved to the trash from the tree: the selection
    /// that slides off it was expected, as after a delete in a file
    /// manager, and is not `displaced`.
    trashed: Option<RelPath>,
}

impl TreeModel {
    pub fn new() -> Self {
        Self {
            dirty: true,
            ..Self::default()
        }
    }

    /// Whether the rows need `rebuild`.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Builds the rows again and places the selection. Returns the folders
    /// to list now: shown expanded (or the root), not loaded, not on their
    /// way and not failed.
    pub fn rebuild(&mut self) -> Vec<RelPath> {
        let Built { rows, missing } =
            build_rows(&self.listings, &self.expanded, self.new_entry.as_ref());
        self.rows = rows;
        self.dirty = false;
        self.place_selection();
        missing
            .into_iter()
            .filter(|dir| !self.pending.contains_key(dir) && !self.failed.contains(dir))
            .collect()
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn is_loaded(&self, dir: &RelPath) -> bool {
        self.listings.contains_key(dir)
    }

    /// Every loaded folder, sorted.
    pub fn loaded(&self) -> Vec<RelPath> {
        let mut dirs: Vec<RelPath> = self.listings.keys().cloned().collect();
        dirs.sort();
        dirs
    }

    #[cfg(test)]
    pub fn is_expanded(&self, dir: &RelPath) -> bool {
        self.expanded.contains(dir)
    }

    /// Whether the last listing of `dir` failed.
    pub fn has_failed(&self, dir: &RelPath) -> bool {
        self.failed.contains(dir)
    }

    // --- Listing -------------------------------------------------------

    /// Records a listing request for `dir`; the result must bring the ticket.
    pub fn begin_listing(&mut self, dir: &RelPath) -> u64 {
        self.next_ticket += 1;
        self.pending.insert(dir.clone(), self.next_ticket);
        self.next_ticket
    }

    /// Applies a listing unless it is stale (see `Listed`).
    pub fn finish_listing(
        &mut self,
        dir: &RelPath,
        ticket: u64,
        result: Result<Listing, FsError>,
    ) -> Listed {
        if self.pending.get(dir) != Some(&ticket) {
            return Listed::Stale;
        }
        self.pending.remove(dir);
        // Collapsed before its first listing came: nobody is waiting for it.
        let wanted =
            dir.is_root() || self.expanded.contains(dir) || self.listings.contains_key(dir);
        if !wanted {
            return Listed::Stale;
        }
        match result {
            Ok(listing) => {
                self.prune_vanished(dir, &listing);
                self.failed.remove(dir);
                self.listings.insert(dir.clone(), listing);
                self.dirty = true;
                Listed::Applied
            }
            Err(FsError::NotFound(_)) => {
                self.remove_subtree(dir);
                self.dirty = true;
                Listed::Gone
            }
            Err(error) => {
                self.failed.insert(dir.clone());
                self.dirty = true;
                Listed::Failed(error)
            }
        }
    }

    /// Drops what was loaded or expanded under child folders of `dir` that
    /// its new listing no longer has.
    fn prune_vanished(&mut self, dir: &RelPath, listing: &Listing) {
        let kept: HashSet<&str> = listing
            .iter()
            .filter(|entry| entry.kind == EntryKind::Dir)
            .map(|entry| entry.name.as_str())
            .collect();
        let vanished =
            |path: &RelPath| child_name(path, dir).is_some_and(|name| !kept.contains(name));
        self.listings.retain(|path, _| !vanished(path));
        self.expanded.retain(|path| !vanished(path));
        self.failed.retain(|path| !vanished(path));
        self.pending.retain(|path, _| !vanished(path));
    }

    /// Forgets `dir` and everything under it.
    fn remove_subtree(&mut self, dir: &RelPath) {
        let under = |path: &RelPath| path.starts_with(dir);
        self.listings.retain(|path, _| !under(path));
        self.expanded.retain(|path| !under(path));
        self.failed.retain(|path| !under(path));
        self.pending.retain(|path, _| !under(path));
    }

    /// Loaded folders a reload should list again, sorted.
    pub fn reload_targets(&self, reload: &Reload) -> Vec<RelPath> {
        let mut targets: Vec<RelPath> = match reload {
            Reload::All => self.listings.keys().cloned().collect(),
            Reload::Dirs { dirs, subtrees } => self
                .listings
                .keys()
                .filter(|loaded| {
                    dirs.iter().any(|dir| same_path(loaded, dir))
                        || subtrees.iter().any(|base| is_under(loaded, base))
                })
                .cloned()
                .collect(),
        };
        targets.sort();
        targets
    }

    /// Lets failed folders be listed again (a refresh).
    pub fn forget_failures(&mut self) {
        if !self.failed.is_empty() {
            self.failed.clear();
            self.dirty = true;
        }
    }

    // --- Expanding -----------------------------------------------------

    /// Shows a folder's children; lists it if it was not loaded.
    pub fn expand(&mut self, dir: &RelPath) -> Step {
        if dir.is_root() || !self.expanded.insert(dir.clone()) {
            return Step::Nothing;
        }
        // Expanding by hand retries a folder that failed.
        self.failed.remove(dir);
        self.dirty = true;
        Step::Expanded {
            dir: dir.clone(),
            cached: self.listings.contains_key(dir),
        }
    }

    /// Hides a folder's children. What was loaded stays, as a cache.
    pub fn collapse(&mut self, dir: &RelPath) -> Step {
        if self.expanded.remove(dir) {
            self.dirty = true;
            Step::Collapsed
        } else {
            Step::Nothing
        }
    }

    /// Opens every folder above `path`, so it shows once they are listed.
    pub fn expand_ancestors(&mut self, path: &RelPath) {
        for dir in ancestors_top_down(path) {
            self.expand(&dir);
        }
    }

    /// Whether every listing asked for has come back and the rows are
    /// current.
    pub fn is_settled(&self) -> bool {
        self.pending.is_empty() && !self.dirty
    }

    pub fn toggle(&mut self, dir: &RelPath) -> Step {
        if self.expanded.contains(dir) {
            self.collapse(dir)
        } else {
            self.expand(dir)
        }
    }

    /// Collapses every folder. A selection inside one moves to its
    /// top-level folder.
    pub fn collapse_all(&mut self) -> Step {
        if self.expanded.is_empty() {
            return Step::Nothing;
        }
        self.expanded.clear();
        self.dirty = true;
        Step::Collapsed
    }

    // --- Selection -----------------------------------------------------

    #[cfg(test)]
    pub fn selected(&self) -> Option<&RelPath> {
        self.selected.as_ref()
    }

    pub fn selected_ix(&self) -> Option<usize> {
        self.selected_ix
    }

    /// The selected row's entry, if the row is shown.
    pub fn selected_entry(&self) -> Option<&Arc<Entry>> {
        self.selected_ix
            .and_then(|ix| self.rows.get(ix))
            .and_then(Row::entry)
    }

    /// Selects a shown path. Returns whether it is shown.
    pub fn select(&mut self, path: &RelPath) -> bool {
        match self.position(path) {
            Some(ix) => {
                self.select_row(ix);
                true
            }
            None => false,
        }
    }

    /// Selects a path that may not be listed yet (just created or renamed);
    /// it takes the selection once it shows.
    pub fn select_expected(&mut self, path: RelPath) {
        self.selected_ix = self.position(&path);
        self.awaiting = self.selected_ix.is_none();
        self.selected = Some(path);
        self.displaced = false;
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.selected_ix = None;
        self.awaiting = false;
        self.displaced = false;
    }

    /// Whether the selection is on a row nobody chose: the chosen one went
    /// away on disk and this one took its place. Cleared by any selection.
    pub fn is_displaced(&self) -> bool {
        self.displaced
    }

    /// The tree moved `path` to the trash at the user's word: the
    /// selection may slide off it to the next row as chosen.
    pub fn trashed(&mut self, path: &RelPath) {
        self.trashed = Some(path.clone());
    }

    fn select_row(&mut self, ix: usize) {
        self.selected = self.rows.get(ix).and_then(Row::path).cloned();
        self.selected_ix = self.selected.as_ref().map(|_| ix);
        self.awaiting = false;
        self.displaced = false;
    }

    /// Row index of a shown entry.
    pub fn position(&self, path: &RelPath) -> Option<usize> {
        self.rows.iter().position(|row| row.path() == Some(path))
    }

    /// Down: the next entry row, or the first with nothing selected.
    pub fn select_next(&mut self) -> Step {
        let start = self.selected_ix.map_or(0, |ix| ix + 1);
        match (start..self.rows.len()).find(|&ix| self.rows[ix].entry().is_some()) {
            Some(ix) => {
                self.select_row(ix);
                Step::Moved
            }
            None => Step::Nothing,
        }
    }

    /// Up: the previous entry row, or the last with nothing selected.
    pub fn select_previous(&mut self) -> Step {
        let end = self.selected_ix.unwrap_or(self.rows.len());
        match (0..end).rev().find(|&ix| self.rows[ix].entry().is_some()) {
            Some(ix) => {
                self.select_row(ix);
                Step::Moved
            }
            None => Step::Nothing,
        }
    }

    /// Right: opens a closed folder, or moves into an open one.
    pub fn step_right(&mut self) -> Step {
        let Some(ix) = self.selected_ix else {
            return Step::Nothing;
        };
        let row = &self.rows[ix];
        if !row.is_dir() {
            return Step::Nothing;
        }
        if !row.is_expanded() {
            let dir = row.path().cloned().unwrap_or_default();
            return self.expand(&dir);
        }
        let depth = row.depth;
        let has_child = self
            .rows
            .get(ix + 1)
            .is_some_and(|child| child.depth > depth && child.entry().is_some());
        if has_child {
            self.select_row(ix + 1);
            Step::Moved
        } else {
            Step::Nothing
        }
    }

    /// Left: closes an open folder, or moves to the parent folder.
    pub fn step_left(&mut self) -> Step {
        let Some(ix) = self.selected_ix else {
            return Step::Nothing;
        };
        let row = &self.rows[ix];
        if row.is_dir() && row.is_expanded() {
            let dir = row.path().cloned().unwrap_or_default();
            return self.collapse(&dir);
        }
        let depth = row.depth;
        if depth == 0 {
            return Step::Nothing;
        }
        match (0..ix).rev().find(|&up| self.rows[up].depth < depth) {
            Some(parent) => {
                self.select_row(parent);
                Step::Moved
            }
            None => Step::Nothing,
        }
    }

    /// Enter: toggles a folder, opens anything else.
    pub fn activate(&mut self) -> Step {
        match self.selected_entry().cloned() {
            Some(entry) if entry.kind == EntryKind::Dir => self.toggle(&entry.path),
            Some(entry) => Step::Open(entry.path.clone()),
            None => Step::Nothing,
        }
    }

    /// A click on a shown row: selects it, then toggles a folder or opens
    /// anything else.
    pub fn click(&mut self, path: &RelPath) -> Step {
        if !self.select(path) {
            return Step::Nothing;
        }
        self.activate()
    }

    /// Where the selection goes after a rebuild: the same path; while it is
    /// hidden in a collapsed folder, that folder; while a folder above it is
    /// not loaded yet (or it is awaited), nowhere for now; when it is gone,
    /// the row that took its place.
    fn place_selection(&mut self) {
        let Some(selected) = self.selected.clone() else {
            self.selected_ix = None;
            return;
        };
        if let Some(ix) = self.position(&selected) {
            self.selected_ix = Some(ix);
            self.awaiting = false;
            return;
        }
        let ancestors = ancestors_top_down(&selected);
        for dir in &ancestors {
            if !self.expanded.contains(dir) {
                if let Some(ix) = self.position(dir) {
                    self.select_row(ix);
                    return;
                }
                break;
            }
        }
        let all_loaded = self.listings.contains_key(&RelPath::root())
            && ancestors.iter().all(|dir| self.listings.contains_key(dir));
        if self.awaiting || !all_loaded {
            self.selected_ix = None;
            return;
        }
        // Gone: the entry row now at its place, else the one before. Not
        // chosen by anyone: marked so.
        let at = self.selected_ix.unwrap_or(0);
        let replacement = (at..self.rows.len())
            .chain((0..at.min(self.rows.len())).rev())
            .find(|&ix| self.rows[ix].entry().is_some());
        let by_hand = self
            .trashed
            .take()
            .is_some_and(|trashed| selected.starts_with(&trashed));
        match replacement {
            Some(ix) => {
                self.select_row(ix);
                self.displaced = !by_hand;
            }
            None => self.clear_selection(),
        }
    }

    // --- Creating and renaming -----------------------------------------

    /// Starts a name field for a new file or folder: inside the selected
    /// folder, next to the selected file, or in the root. Opens that folder.
    pub fn begin_new_entry(&mut self, is_dir: bool) -> (NewEntry, Step) {
        let parent = creation_parent(self.selected_entry().map(Arc::as_ref));
        let step = self.expand(&parent);
        let new = NewEntry { parent, is_dir };
        self.new_entry = Some(new.clone());
        self.dirty = true;
        (new, step)
    }

    pub fn end_new_entry(&mut self) {
        if self.new_entry.take().is_some() {
            self.dirty = true;
        }
    }

    #[cfg(test)]
    pub fn new_entry(&self) -> Option<&NewEntry> {
        self.new_entry.as_ref()
    }

    /// Row index of the new entry's name field.
    pub fn new_entry_ix(&self) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| matches!(row.kind, RowKind::NewEntry { .. }))
    }

    /// After `from` was renamed to `to`: folders open under it stay open
    /// under the new name, its listings are dropped (their entries carry
    /// the old paths) and listed again, and the selection follows.
    pub fn renamed(&mut self, from: &RelPath, to: &RelPath) {
        let moved = |path: &RelPath| -> Option<RelPath> {
            if path == from {
                return Some(to.clone());
            }
            let rest = path
                .as_str()
                .strip_prefix(from.as_str())?
                .strip_prefix('/')?;
            to.join(rest).ok()
        };
        self.expanded = self
            .expanded
            .drain()
            .map(|path| moved(&path).unwrap_or(path))
            .collect();
        let under = |path: &RelPath| path.starts_with(from);
        self.listings.retain(|path, _| !under(path));
        self.failed.retain(|path| !under(path));
        self.pending.retain(|path, _| !under(path));
        if let Some(path) = self.selected.as_ref().and_then(moved) {
            self.select_expected(path);
        }
        self.dirty = true;
    }
}

/// The first component of `path` below `dir`, if `path` is strictly under
/// it.
fn child_name<'a>(path: &'a RelPath, dir: &RelPath) -> Option<&'a str> {
    let rest = if dir.is_root() {
        path.as_str()
    } else {
        path.as_str()
            .strip_prefix(dir.as_str())?
            .strip_prefix('/')?
    };
    rest.split('/').next().filter(|name| !name.is_empty())
}

/// The folders above `path`, from the top, without the root.
fn ancestors_top_down(path: &RelPath) -> Vec<RelPath> {
    let mut ancestors = Vec::new();
    let mut parent = path.parent();
    while let Some(dir) = parent {
        if dir.is_root() {
            break;
        }
        parent = dir.parent();
        ancestors.push(dir);
    }
    ancestors.reverse();
    ancestors
}

/// Whether two paths name the same entry. Watcher paths can differ in case
/// on file systems that ignore it.
fn same_path(a: &RelPath, b: &RelPath) -> bool {
    same_text(a.as_str(), b.as_str())
}

/// `path` is `base` or under it, in the same case rules as `same_path`.
fn is_under(path: &RelPath, base: &RelPath) -> bool {
    if base.is_root() {
        return true;
    }
    let (path, base) = (path.as_str(), base.as_str());
    let Some(head) = path.get(..base.len()) else {
        return false;
    };
    same_text(head, base) && matches!(path.as_bytes().get(base.len()), None | Some(b'/'))
}

fn same_text(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Where New File and New Folder create: inside a selected folder, next to
/// a selected file or link, or in the root.
pub fn creation_parent(selected: Option<&Entry>) -> RelPath {
    match selected {
        Some(entry) if entry.kind == EntryKind::Dir => entry.path.clone(),
        Some(entry) => entry.path.parent().unwrap_or_default(),
        None => RelPath::root(),
    }
}

/// What a rename field selects at first: a file's name without its
/// extension, a folder's or a dotfile's whole name.
pub fn rename_selection(name: &str, is_dir: bool) -> Range<usize> {
    if is_dir {
        return 0..name.len();
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => 0..dot,
        _ => 0..name.len(),
    }
}

/// Why a typed name cannot be used, for the line under the field.
pub fn name_problem(name: &str) -> Option<String> {
    validate_name(name).err().map(name_error_text)
}

fn name_error_text(error: NameError) -> String {
    match error {
        NameError::Empty => "Type a name.".into(),
        NameError::DotName => "\u{201c}.\u{201d} and \u{201c}..\u{201d} are not names.".into(),
        NameError::Separator => "A name cannot contain / or \\.".into(),
        NameError::ReservedChar(c) => format!("A name cannot contain {c}."),
        NameError::ControlChar => "A name cannot contain control characters.".into(),
        NameError::ReservedDeviceName => "Windows reserves this name.".into(),
        NameError::TrailingDotOrSpace => "A name cannot end with a dot or a space.".into(),
        NameError::TooLong => "The name is too long.".into(),
    }
}

/// A short sentence for an app-core error, for a notification or the
/// line under a name field.
pub fn error_text(error: &FsError) -> String {
    let quoted = |path: &str| format!("\u{201c}{path}\u{201d}");
    match error {
        FsError::NotFound(path) => format!("{} no longer exists.", quoted(path)),
        FsError::AlreadyExists(path) => format!("{} already exists.", quoted(path)),
        FsError::OutsideRoot(path) => format!("{} is outside the folder.", quoted(path)),
        FsError::InvalidName { reason, .. } => name_error_text(*reason),
        FsError::NotADirectory(path) => format!("{} is not a folder.", quoted(path)),
        FsError::InvalidOperation { path, reason } => {
            format!("{}: {reason}.", quoted(path))
        }
        FsError::Conflict(path) => format!("{} changed on disk.", quoted(path)),
        FsError::Io { path, source } => match source.kind() {
            io::ErrorKind::PermissionDenied => {
                format!("No permission for {}.", quoted(path))
            }
            io::ErrorKind::ResourceBusy => format!("{} is in use.", quoted(path)),
            _ => format!("{}: {source}.", quoted(path)),
        },
    }
}

/// The folder's own name for the tree's header (`C:` for a drive).
pub fn folder_label(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    let trimmed = if trimmed.is_empty() { path } else { trimmed };
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

/// What the system calls the place Move to Trash sends things.
pub fn trash_place() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_core::Changes;

    fn path(text: &str) -> RelPath {
        RelPath::new(text).unwrap()
    }

    fn entry(text: &str, kind: EntryKind) -> Arc<Entry> {
        let path = path(text);
        Arc::new(Entry {
            name: path.name().unwrap_or_default().to_string(),
            path,
            kind,
            is_ignored: false,
            is_hidden: false,
            size: None,
            modified: None,
        })
    }

    fn dir(text: &str) -> Arc<Entry> {
        entry(text, EntryKind::Dir)
    }

    fn file(text: &str) -> Arc<Entry> {
        entry(text, EntryKind::File)
    }

    /// A model whose listings are applied as if they came from disk.
    fn model(listings: &[(&str, Vec<Arc<Entry>>)]) -> TreeModel {
        let mut model = TreeModel::new();
        for (dir, entries) in listings {
            let dir = path(dir);
            if !dir.is_root() {
                model.expanded.insert(dir.clone());
            }
            let ticket = model.begin_listing(&dir);
            assert!(matches!(
                model.finish_listing(&dir, ticket, Ok(entries.clone())),
                Listed::Applied
            ));
        }
        model.rebuild();
        model
    }

    /// The rows as `depth:name`, with `+` on an open folder and `*` on a
    /// new entry.
    fn shown(model: &TreeModel) -> Vec<String> {
        model
            .rows()
            .iter()
            .map(|row| match &row.kind {
                RowKind::Entry { entry, expanded } => format!(
                    "{}:{}{}",
                    row.depth,
                    entry.name,
                    if *expanded { "+" } else { "" }
                ),
                RowKind::NewEntry { is_dir } => {
                    format!("{}:*{}", row.depth, if *is_dir { "dir" } else { "file" })
                }
            })
            .collect()
    }

    fn sample() -> TreeModel {
        model(&[
            ("", vec![dir("a"), dir("b"), file("readme.md")]),
            ("a", vec![dir("a/x"), file("a/one.md"), file("a/two.md")]),
            ("a/x", vec![file("a/x/deep.md")]),
        ])
    }

    #[test]
    fn rows_flatten_expanded_folders_depth_first() {
        let model = sample();
        assert_eq!(
            shown(&model),
            [
                "0:a+",
                "1:x+",
                "2:deep.md",
                "1:one.md",
                "1:two.md",
                "0:b",
                "0:readme.md"
            ]
        );
    }

    #[test]
    fn a_collapsed_folder_hides_its_whole_subtree() {
        let mut model = sample();
        model.collapse(&path("a"));
        model.rebuild();
        assert_eq!(shown(&model), ["0:a", "0:b", "0:readme.md"]);
        // Nested folders stay open and show again with their parent.
        model.expand(&path("a"));
        model.rebuild();
        assert_eq!(shown(&model)[1], "1:x+");
    }

    #[test]
    fn expanded_folders_without_a_listing_are_reported_once() {
        let mut model = model(&[("", vec![dir("a"), dir("b")])]);
        assert_eq!(
            model.expand(&path("b")),
            Step::Expanded {
                dir: path("b"),
                cached: false
            }
        );
        let missing = model.rebuild();
        assert_eq!(missing, [path("b")]);
        assert_eq!(shown(&model), ["0:a", "0:b+"]);
        // Once a listing is on its way it is not asked for again.
        model.begin_listing(&path("b"));
        assert!(model.rebuild().is_empty());
        // An empty model asks for the root.
        assert_eq!(TreeModel::new().rebuild(), [RelPath::root()]);
    }

    #[test]
    fn build_rows_skips_unexpanded_listings_and_places_the_new_entry() {
        let mut listings = HashMap::new();
        listings.insert(RelPath::root(), vec![dir("a"), file("z.md")]);
        listings.insert(path("a"), vec![file("a/in.md")]);
        let none = HashSet::new();
        let built = build_rows(&listings, &none, None);
        assert_eq!(built.rows.len(), 2);
        assert!(built.missing.is_empty());

        let open: HashSet<RelPath> = [path("a")].into();
        let new = NewEntry {
            parent: path("a"),
            is_dir: false,
        };
        let built = build_rows(&listings, &open, Some(&new));
        let kinds: Vec<(usize, bool)> = built
            .rows
            .iter()
            .map(|row| (row.depth, row.entry().is_none()))
            .collect();
        assert_eq!(kinds, [(0, false), (1, true), (1, false), (0, false)]);

        let at_root = NewEntry {
            parent: RelPath::root(),
            is_dir: true,
        };
        let built = build_rows(&listings, &none, Some(&at_root));
        assert_eq!(built.rows[0].kind, RowKind::NewEntry { is_dir: true });
    }

    #[test]
    fn ten_thousand_rows_build_with_every_row_once() {
        let files: Vec<Arc<Entry>> = (0..10_000).map(|n| file(&format!("f{n}.md"))).collect();
        let mut listings = HashMap::new();
        listings.insert(RelPath::root(), files);
        let built = build_rows(&listings, &HashSet::new(), None);
        assert_eq!(built.rows.len(), 10_000);
        assert_eq!(built.rows[9_999].path(), Some(&path("f9999.md")));
    }

    #[test]
    fn a_stale_ticket_or_an_unwanted_folder_is_dropped() {
        let mut model = model(&[("", vec![dir("a"), dir("b")])]);
        model.expand(&path("a"));
        let old = model.begin_listing(&path("a"));
        let new = model.begin_listing(&path("a"));
        assert!(matches!(
            model.finish_listing(&path("a"), old, Ok(vec![file("a/old.md")])),
            Listed::Stale
        ));
        assert!(matches!(
            model.finish_listing(&path("a"), new, Ok(vec![file("a/new.md")])),
            Listed::Applied
        ));
        model.rebuild();
        assert_eq!(shown(&model), ["0:a+", "1:new.md", "0:b"]);

        // Collapsed before its first listing arrived: dropped.
        model.expand(&path("b"));
        let ticket = model.begin_listing(&path("b"));
        model.collapse(&path("b"));
        assert!(matches!(
            model.finish_listing(&path("b"), ticket, Ok(vec![file("b/c.md")])),
            Listed::Stale
        ));
        assert!(!model.is_loaded(&path("b")));

        // A loaded folder is refreshed even while collapsed (a cache).
        model.collapse(&path("a"));
        let ticket = model.begin_listing(&path("a"));
        assert!(matches!(
            model.finish_listing(&path("a"), ticket, Ok(vec![])),
            Listed::Applied
        ));
        // A result without a request is stale too.
        assert!(matches!(
            model.finish_listing(&path("a"), 999, Ok(vec![])),
            Listed::Stale
        ));
    }

    #[test]
    fn a_folder_that_vanished_takes_its_subtree_with_it() {
        let mut model = sample();
        // `a` lost its subfolder `x`.
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![file("a/one.md")]));
        model.rebuild();
        assert!(!model.is_loaded(&path("a/x")));
        assert!(!model.is_expanded(&path("a/x")));
        assert_eq!(shown(&model), ["0:a+", "1:one.md", "0:b", "0:readme.md"]);

        // A folder reported missing is dropped with what is under it.
        let mut model = sample();
        let ticket = model.begin_listing(&path("a"));
        let gone = model.finish_listing(&path("a"), ticket, Err(FsError::NotFound("a".into())));
        assert!(matches!(gone, Listed::Gone));
        assert!(!model.is_loaded(&path("a/x")) && !model.is_expanded(&path("a")));
    }

    #[test]
    fn a_failed_folder_is_not_retried_until_expanded_again_or_refreshed() {
        let mut model = model(&[("", vec![dir("locked")])]);
        model.expand(&path("locked"));
        assert_eq!(model.rebuild(), [path("locked")]);
        let ticket = model.begin_listing(&path("locked"));
        let denied = FsError::Io {
            path: "locked".into(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        };
        assert!(matches!(
            model.finish_listing(&path("locked"), ticket, Err(denied)),
            Listed::Failed(_)
        ));
        assert!(model.rebuild().is_empty());
        model.collapse(&path("locked"));
        model.expand(&path("locked"));
        assert_eq!(model.rebuild(), [path("locked")]);
        let ticket = model.begin_listing(&path("locked"));
        model.finish_listing(
            &path("locked"),
            ticket,
            Err(FsError::Io {
                path: "locked".into(),
                source: io::Error::from(io::ErrorKind::PermissionDenied),
            }),
        );
        assert!(model.rebuild().is_empty());
        model.forget_failures();
        assert_eq!(model.rebuild(), [path("locked")]);
    }

    #[test]
    fn reloads_list_only_loaded_folders_that_changed() {
        let model = sample();
        let changed = Reload::Dirs {
            dirs: vec![path("a"), path("b"), path("not/loaded")],
            subtrees: vec![],
        };
        // `b` is shown but not loaded (collapsed), so it is not listed.
        assert_eq!(model.reload_targets(&changed), [path("a")]);
        let rules = Reload::Dirs {
            dirs: vec![],
            subtrees: vec![path("a")],
        };
        assert_eq!(model.reload_targets(&rules), [path("a"), path("a/x")]);
        let root = Reload::Dirs {
            dirs: vec![RelPath::root()],
            subtrees: vec![],
        };
        assert_eq!(model.reload_targets(&root), [RelPath::root()]);
        assert_eq!(
            model.reload_targets(&Reload::All),
            [RelPath::root(), path("a"), path("a/x")]
        );
        // `a/xy` is not under `a/x`.
        let prefix = Reload::Dirs {
            dirs: vec![],
            subtrees: vec![path("a/xy")],
        };
        assert!(model.reload_targets(&prefix).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn watcher_paths_match_loaded_folders_in_any_case_on_windows() {
        let model = sample();
        let changed = Reload::Dirs {
            dirs: vec![path("A/X")],
            subtrees: vec![],
        };
        assert_eq!(model.reload_targets(&changed), [path("a/x")]);
    }

    #[test]
    fn watcher_batches_merge_and_a_rescan_wins() {
        let batch = |dirs: &[&str], subtrees: &[&str]| {
            WatchEvent::Changed(Changes {
                dirs: dirs.iter().map(|d| path(d)).collect(),
                subtrees: subtrees.iter().map(|d| path(d)).collect(),
            })
        };
        assert_eq!(
            merge_events([batch(&["b", "a"], &[]), batch(&["a"], &["c"])]),
            Reload::Dirs {
                dirs: vec![path("a"), path("b")],
                subtrees: vec![path("c")],
            }
        );
        assert_eq!(
            merge_events([batch(&["a"], &[]), WatchEvent::Rescan]),
            Reload::All
        );
    }

    #[test]
    fn up_and_down_move_over_rows_and_stop_at_the_ends() {
        let mut model = sample();
        assert_eq!(model.select_next(), Step::Moved);
        assert_eq!(model.selected(), Some(&path("a")));
        model.select_next();
        model.select_next();
        assert_eq!(model.selected(), Some(&path("a/x/deep.md")));
        assert_eq!(model.select_previous(), Step::Moved);
        assert_eq!(model.selected(), Some(&path("a/x")));
        model.select(&path("readme.md"));
        assert_eq!(model.select_next(), Step::Nothing);
        model.select(&path("a"));
        assert_eq!(model.select_previous(), Step::Nothing);
        // Up with nothing selected starts from the bottom.
        model.clear_selection();
        model.select_previous();
        assert_eq!(model.selected(), Some(&path("readme.md")));
    }

    #[test]
    fn right_opens_then_enters_and_left_closes_then_climbs() {
        let mut model = model(&[("", vec![dir("a"), file("z.md")])]);
        model.select(&path("a"));
        assert_eq!(
            model.step_right(),
            Step::Expanded {
                dir: path("a"),
                cached: false
            }
        );
        // Loaded later; Right now moves to the first child.
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![file("a/in.md")]));
        model.rebuild();
        assert_eq!(model.step_right(), Step::Moved);
        assert_eq!(model.selected(), Some(&path("a/in.md")));
        // A file has nothing to the right.
        assert_eq!(model.step_right(), Step::Nothing);
        // Left from a child goes to its folder, then closes it.
        assert_eq!(model.step_left(), Step::Moved);
        assert_eq!(model.selected(), Some(&path("a")));
        assert_eq!(model.step_left(), Step::Collapsed);
        model.rebuild();
        assert_eq!(shown(&model), ["0:a", "0:z.md"]);
        // A top-level closed folder has nowhere to go.
        assert_eq!(model.step_left(), Step::Nothing);
        // An empty open folder: Right does nothing more.
        model.step_right();
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![]));
        model.rebuild();
        assert_eq!(model.step_right(), Step::Nothing);
    }

    #[test]
    fn enter_and_clicks_toggle_folders_and_open_files() {
        let mut model = sample();
        model.select(&path("a/one.md"));
        assert_eq!(model.activate(), Step::Open(path("a/one.md")));
        model.select(&path("a/x"));
        assert_eq!(model.activate(), Step::Collapsed);
        model.rebuild();
        assert_eq!(
            model.click(&path("a/x")),
            Step::Expanded {
                dir: path("a/x"),
                cached: true
            }
        );
        assert_eq!(
            model.click(&path("readme.md")),
            Step::Open(path("readme.md"))
        );
        assert_eq!(model.selected(), Some(&path("readme.md")));
        assert_eq!(model.click(&path("not/shown.md")), Step::Nothing);
        let mut empty = TreeModel::new();
        assert_eq!(empty.activate(), Step::Nothing);
    }

    #[test]
    fn collapsing_moves_a_hidden_selection_to_the_folder() {
        let mut model = sample();
        model.select(&path("a/x/deep.md"));
        model.collapse(&path("a"));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("a")));
        assert_eq!(model.selected_ix(), Some(0));

        let mut model = sample();
        model.select(&path("a/x/deep.md"));
        model.collapse_all();
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("a")));
        assert_eq!(shown(&model), ["0:a", "0:b", "0:readme.md"]);
        assert_eq!(model.collapse_all(), Step::Nothing);
    }

    #[test]
    fn a_deleted_selection_moves_to_the_row_in_its_place() {
        let mut model = sample();
        model.select(&path("a/one.md"));
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![dir("a/x"), file("a/two.md")]));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("a/two.md")));

        // The last row gone: the one before it.
        model.select(&path("readme.md"));
        let ticket = model.begin_listing(&RelPath::root());
        model.finish_listing(&RelPath::root(), ticket, Ok(vec![dir("a"), dir("b")]));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("b")));

        // Nothing left: no selection.
        let ticket = model.begin_listing(&RelPath::root());
        model.finish_listing(&RelPath::root(), ticket, Ok(vec![]));
        model.rebuild();
        assert_eq!(model.selected(), None);
    }

    #[test]
    fn a_selection_the_disk_moved_is_marked_until_one_is_chosen() {
        let mut model = sample();
        // A right click selected one.md; then something else deletes it.
        assert!(model.select(&path("a/one.md")));
        assert!(!model.is_displaced());
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![dir("a/x"), file("a/two.md")]));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("a/two.md")));
        // Nobody chose two.md: it does not take a rename or a trash.
        assert!(model.is_displaced());
        // Still so after another listing that keeps it.
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![dir("a/x"), file("a/two.md")]));
        model.rebuild();
        assert!(model.is_displaced());

        // Any choice clears it: a click, a key, a new selection.
        assert!(model.select(&path("a/two.md")));
        assert!(!model.is_displaced());
        model.displaced = true;
        model.select_next();
        assert!(!model.is_displaced());
        model.displaced = true;
        model.clear_selection();
        assert!(!model.is_displaced());
        model.displaced = true;
        model.select_expected(path("a/new.md"));
        assert!(!model.is_displaced());
    }

    #[test]
    fn after_a_trash_from_the_tree_the_next_row_counts_as_chosen() {
        let mut model = sample();
        assert!(model.select(&path("a/one.md")));
        model.trashed(&path("a/one.md"));
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![dir("a/x"), file("a/two.md")]));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("a/two.md")));
        assert!(!model.is_displaced());

        // That was used up: the next one the disk takes away is marked.
        let ticket = model.begin_listing(&path("a"));
        model.finish_listing(&path("a"), ticket, Ok(vec![dir("a/x")]));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("b")));
        assert!(model.is_displaced());
    }

    #[test]
    fn a_selection_folded_into_its_folder_by_hand_is_not_marked() {
        let mut model = sample();
        assert!(model.select(&path("a/x/deep.md")));
        model.collapse(&path("a"));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("a")));
        assert!(!model.is_displaced());
    }

    #[test]
    fn an_expected_path_keeps_the_selection_until_it_is_listed() {
        let mut model = sample();
        model.expand(&path("b"));
        model.select_expected(path("b/new.md"));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("b/new.md")));
        assert_eq!(model.selected_ix(), None);
        let ticket = model.begin_listing(&path("b"));
        model.finish_listing(&path("b"), ticket, Ok(vec![file("b/new.md")]));
        model.rebuild();
        assert_eq!(
            model.selected_entry().map(|e| e.path.clone()),
            Some(path("b/new.md"))
        );
        // A path below a folder that is still loading is kept too.
        model.select(&path("a/one.md"));
        model.renamed(&path("a"), &path("c"));
        model.rebuild();
        assert_eq!(model.selected(), Some(&path("c/one.md")));
        assert_eq!(model.selected_ix(), None);
    }

    #[test]
    fn a_renamed_folder_keeps_its_open_folders_and_is_listed_again() {
        let mut model = sample();
        model.select(&path("a/x"));
        model.renamed(&path("a"), &path("c"));
        assert!(model.is_expanded(&path("c")) && model.is_expanded(&path("c/x")));
        assert!(!model.is_expanded(&path("a")));
        assert!(!model.is_loaded(&path("a")) && !model.is_loaded(&path("a/x")));
        // The root still lists `a` until it is listed again.
        let ticket = model.begin_listing(&RelPath::root());
        model.finish_listing(
            &RelPath::root(),
            ticket,
            Ok(vec![dir("b"), dir("c"), file("readme.md")]),
        );
        assert_eq!(model.rebuild(), [path("c")]);
        let ticket = model.begin_listing(&path("c"));
        model.finish_listing(&path("c"), ticket, Ok(vec![dir("c/x")]));
        assert_eq!(model.rebuild(), [path("c/x")]);
        assert_eq!(model.selected(), Some(&path("c/x")));
        assert_eq!(model.selected_ix(), Some(2));
        // A file rename moves the selection with it.
        model.select(&path("readme.md"));
        model.renamed(&path("readme.md"), &path("README.md"));
        assert_eq!(model.selected(), Some(&path("README.md")));
    }

    #[test]
    fn new_entries_go_inside_a_folder_or_next_to_a_file() {
        let mut model = sample();
        model.select(&path("a/one.md"));
        let (new, step) = model.begin_new_entry(false);
        assert_eq!(new.parent, path("a"));
        assert_eq!(step, Step::Nothing);
        model.rebuild();
        assert_eq!(model.new_entry_ix(), Some(1));
        assert_eq!(shown(&model)[1], "1:*file");
        model.end_new_entry();
        model.rebuild();
        assert_eq!(model.new_entry_ix(), None);

        // In a closed folder: it opens.
        model.select(&path("b"));
        let (new, step) = model.begin_new_entry(true);
        assert_eq!(new.parent, path("b"));
        assert_eq!(
            step,
            Step::Expanded {
                dir: path("b"),
                cached: false
            }
        );
        assert_eq!(model.rebuild(), [path("b")]);
        assert_eq!(model.new_entry(), Some(&new));

        // Nothing selected: the root.
        model.end_new_entry();
        model.clear_selection();
        let (new, _) = model.begin_new_entry(false);
        assert!(new.parent.is_root());
        model.rebuild();
        assert_eq!(model.new_entry_ix(), Some(0));
    }

    #[test]
    fn expanding_ancestors_shows_a_deep_path_once_listed() {
        let mut model = model(&[("", vec![dir("a"), dir("b")])]);
        model.expand_ancestors(&path("a/x/deep.md"));
        model.select_expected(path("a/x/deep.md"));
        assert!(model.is_expanded(&path("a")) && model.is_expanded(&path("a/x")));
        assert!(!model.is_expanded(&path("a/x/deep.md")));
        assert!(!model.is_settled());
        assert_eq!(model.rebuild(), [path("a")]);
        assert!(model.is_settled());
        let ticket = model.begin_listing(&path("a"));
        assert!(!model.is_settled());
        model.finish_listing(&path("a"), ticket, Ok(vec![dir("a/x")]));
        assert_eq!(model.rebuild(), [path("a/x")]);
        let ticket = model.begin_listing(&path("a/x"));
        model.finish_listing(&path("a/x"), ticket, Ok(vec![file("a/x/deep.md")]));
        assert!(model.rebuild().is_empty());
        assert_eq!(model.selected_ix(), Some(2));
        assert!(model.is_settled());
    }

    #[test]
    fn creation_parent_follows_the_selection() {
        assert_eq!(creation_parent(None), RelPath::root());
        assert_eq!(creation_parent(Some(&dir("a/b"))), path("a/b"));
        assert_eq!(creation_parent(Some(&file("a/b.md"))), path("a"));
        assert_eq!(creation_parent(Some(&file("top.md"))), RelPath::root());
        assert_eq!(
            creation_parent(Some(&entry("a/link", EntryKind::Symlink))),
            path("a")
        );
    }

    #[test]
    fn rename_selects_the_stem_of_a_file() {
        assert_eq!(rename_selection("notes.md", false), 0..5);
        assert_eq!(rename_selection("a.tar.gz", false), 0..5);
        assert_eq!(rename_selection(".gitignore", false), 0..10);
        assert_eq!(rename_selection("plain", false), 0..5);
        assert_eq!(rename_selection("v1.2", true), 0..4);
    }

    #[test]
    fn names_are_checked_with_app_core_rules() {
        assert_eq!(name_problem("brief.md"), None);
        assert_eq!(name_problem(""), Some("Type a name.".into()));
        assert!(name_problem("a/b").unwrap().contains('/'));
        assert!(name_problem("trail.").unwrap().contains("dot"));
        assert!(name_problem("CON").unwrap().contains("Windows"));
        assert!(name_problem("what?").unwrap().contains('?'));
    }

    #[test]
    fn errors_read_as_short_sentences() {
        assert_eq!(
            error_text(&FsError::AlreadyExists("a/b.md".into())),
            "\u{201c}a/b.md\u{201d} already exists."
        );
        let busy = FsError::Io {
            path: "x.mp4".into(),
            source: io::Error::from(io::ErrorKind::ResourceBusy),
        };
        assert!(error_text(&busy).contains("in use"));
        let denied = FsError::Io {
            path: "x".into(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        };
        assert!(error_text(&denied).starts_with("No permission"));
        let invalid = FsError::InvalidName {
            name: "CON".into(),
            reason: NameError::ReservedDeviceName,
        };
        assert_eq!(error_text(&invalid), "Windows reserves this name.");
    }

    #[test]
    fn the_header_names_the_folder_itself() {
        assert_eq!(folder_label(r"C:\Users\me\Marketing"), "Marketing");
        assert_eq!(folder_label("/home/me/vault/"), "vault");
        assert_eq!(folder_label(r"D:\"), "D:");
        assert_eq!(folder_label("/"), "/");
        assert_eq!(folder_label("notes"), "notes");
    }
}
