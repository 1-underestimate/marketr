//! The workspace root: lazy listing and confined file operations.

use std::fmt;
use std::fs::{self, DirEntry, FileType, Metadata, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::SystemTime;

use crate::error::{FsError, NameError, Result};
use crate::name::{copy_name, natural_cmp, validate_name};
use crate::path::{RelPath, is_git_name};
use crate::platform;
use crate::rules::{DirRules, RuleCache};
use crate::watch::{WatchConfig, WatchEvent, Watcher};

/// Give up generating copy names after this many attempts.
pub(crate) const MAX_COPY_ATTEMPTS: u32 = 10_000;

/// What an entry is on disk. Symlinks (and Windows junctions) are reported as
/// such and never followed by [`Workspace::list_dir`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Dir,
    File,
    Symlink,
}

impl EntryKind {
    fn of(ft: FileType) -> Self {
        if ft.is_symlink() {
            EntryKind::Symlink
        } else if ft.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::File
        }
    }
}

/// One row of a folder listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// File or folder name, as stored on disk.
    pub name: String,
    /// Workspace-relative path.
    pub path: RelPath,
    pub kind: EntryKind,
    /// Matched by `.gitignore` / `.ignore` / `.git/info/exclude` rules that
    /// apply here, or inside an ignored folder.
    pub is_ignored: bool,
    /// Dotfile, or the Windows hidden attribute is set.
    pub is_hidden: bool,
    /// Size in bytes (files only).
    pub size: Option<u64>,
    /// Last modification time (files only).
    pub modified: Option<SystemTime>,
}

/// A folder opened as the workspace root.
///
/// All paths in the API are relative to the root (see [`RelPath`]); nothing
/// can address a location outside it, also not through symlinks. The type
/// is `Send + Sync`: share it with `Arc` and call it from background threads.
/// Every method does blocking I/O; keep it off the UI thread.
pub struct Workspace {
    /// Canonical root (on Windows a verbatim `\\?\` path, which also lifts
    /// the 260-character limit).
    root: PathBuf,
    rules: Arc<RuleCache>,
}

impl fmt::Debug for Workspace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Workspace")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

/// An existing entry, found without following its last component.
struct Located {
    /// The canonical parent joined with `name`.
    abs: PathBuf,
    /// The name as stored on disk (real case; the long name for an 8.3 alias).
    name: String,
    meta: Metadata,
}

impl Workspace {
    /// Opens an existing folder as the workspace root.
    ///
    /// Errors name `path` as given (there is no root to be relative to yet).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let label = path.display().to_string();
        let root = fs::canonicalize(path).map_err(|e| FsError::from_io(label.clone(), e))?;
        let meta = fs::metadata(&root).map_err(|e| FsError::from_io(label.clone(), e))?;
        if !meta.is_dir() {
            return Err(FsError::NotADirectory(label));
        }
        Ok(Workspace {
            rules: Arc::new(RuleCache::new(&root)),
            root,
        })
    }

    /// The canonical absolute root. On Windows this is a verbatim `\\?\`
    /// path; give other programs [`crate::plain_path`] of it.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Absolute path for `path`, for opening or saving a file.
    ///
    /// The parent must be an existing folder inside the root (links
    /// resolved). The last component need not exist; a new name must pass
    /// [`validate_name`]. An existing link is resolved and its target must
    /// exist inside the root. Paths inside `.git` are refused.
    ///
    /// Use the result as is: components appended to it are not checked, so
    /// resolve the longer path instead. On Windows the result is a verbatim
    /// path; give other programs [`crate::plain_path`] of it.
    pub fn resolve(&self, path: impl AsRef<str>) -> Result<PathBuf> {
        let rel = RelPath::new(path.as_ref())?;
        self.guard_git(&rel)?;
        let (Some(parent), Some(name)) = (rel.parent(), rel.name()) else {
            return Ok(self.root.clone());
        };
        let dir = self.existing_dir(&parent)?;
        let abs = dir.join(name);
        let meta = match fs::symlink_metadata(&abs) {
            Ok(meta) => meta,
            Err(e) => {
                // A name that can not exist is refused as such.
                check_name(name)?;
                if e.kind() == io::ErrorKind::NotFound {
                    return Ok(abs);
                }
                return Err(FsError::from_io(rel.label(), e));
            }
        };
        if meta.file_type().is_symlink() {
            let target = fs::canonicalize(&abs).map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => {
                    FsError::invalid(rel.label(), "the target of the link does not exist")
                }
                _ => FsError::from_io(rel.label(), e),
            })?;
            self.check_inside(&target, &rel)?;
            return Ok(target);
        }
        let disk = self.disk_name(&abs, &meta, &rel)?;
        if is_git_name(&disk) {
            return Err(git_error(&rel));
        }
        Ok(if disk == name { abs } else { dir.join(disk) })
    }

    /// Lists one level of `dir` (`""` for the root).
    ///
    /// Directories come first, then files and symlinks, each in
    /// case-insensitive natural order. Ignored and hidden entries are
    /// included with their flags; `.git` is never returned. File contents
    /// are never read. Names that are not valid Unicode are skipped.
    ///
    /// Ignore rules apply where the folder really is: a folder reached
    /// through a link, another case or an 8.3 name gets the rules of its
    /// real location, while the returned paths keep the spelling of `dir`.
    pub fn list_dir(&self, dir: impl AsRef<str>) -> Result<Vec<Entry>> {
        let dir = RelPath::new(dir.as_ref())?;
        self.guard_git(&dir)?;
        let abs = self.dir_abs(&dir)?;
        let read = fs::read_dir(&abs).map_err(|e| FsError::from_io(dir.label(), e))?;
        let real = self.rel_of(&abs, &dir);
        let rules = self.rules.for_dir(&real);
        let real = (real != dir).then_some(real);
        let mut entries = Vec::new();
        for item in read {
            let item = item.map_err(|e| FsError::from_io(dir.label(), e))?;
            if let Some(entry) = read_entry(&dir, real.as_ref(), &item, &rules) {
                entries.push(entry);
            }
        }
        sort_entries(&mut entries);
        Ok(entries)
    }

    /// The listing row for a single path (for example right after creating it).
    pub fn entry(&self, path: impl AsRef<str>) -> Result<Entry> {
        let rel = RelPath::new(path.as_ref())?;
        self.guard_git(&rel)?;
        let loc = self.locate(&rel)?;
        let (parent, _) = split(&rel);
        let kind = EntryKind::of(loc.meta.file_type());
        let info = platform::info_from(&loc.meta, kind);
        let real_parent = self.rel_of(loc.abs.parent().unwrap_or(&self.root), &parent);
        let rules = self.rules.for_dir(&real_parent);
        Ok(Entry {
            is_ignored: rules.is_ignored(
                real_parent.child(&loc.name).as_str(),
                kind == EntryKind::Dir,
            ),
            is_hidden: loc.name.starts_with('.') || info.hidden_attr,
            path: parent.child(&loc.name),
            name: loc.name,
            kind,
            size: info.size,
            modified: info.modified,
        })
    }

    /// Creates an empty file `name` in the folder `parent`.
    pub fn create_file(&self, parent: impl AsRef<str>, name: &str) -> Result<RelPath> {
        let (target, rel) = self.new_child(parent.as_ref(), name)?;
        match create_new_file(&target) {
            Err(e) if is_taken(&e, &target) => Err(FsError::AlreadyExists(rel.label())),
            Err(e) => Err(FsError::from_io(rel.label(), e)),
            Ok(()) => Ok(rel),
        }
    }

    /// Creates the folder `name` in the folder `parent`.
    pub fn create_dir(&self, parent: impl AsRef<str>, name: &str) -> Result<RelPath> {
        let (target, rel) = self.new_child(parent.as_ref(), name)?;
        fs::create_dir(&target).map_err(|e| FsError::from_io(rel.label(), e))?;
        Ok(rel)
    }

    /// Creates the folder `dir` and the folders above it, where missing.
    pub fn create_dir_all(&self, dir: &RelPath) -> Result<()> {
        let mut parent = RelPath::root();
        for name in dir.components() {
            match self.create_dir(&parent, name) {
                Ok(_) | Err(FsError::AlreadyExists(_)) => {}
                Err(e) => return Err(e),
            }
            parent = parent.child(name);
        }
        Ok(())
    }

    /// Renames an entry inside its folder. A case-only change (`a.md` to
    /// `A.md`) is allowed; an existing different target is never replaced.
    pub fn rename(&self, path: impl AsRef<str>, new_name: &str) -> Result<RelPath> {
        let rel = RelPath::new(path.as_ref())?;
        self.guard_git(&rel)?;
        check_name(new_name)?;
        let (parent, _) = split(&rel);
        let new_rel = parent.child(new_name);
        self.guard_git(&new_rel)?;
        let loc = self.locate(&rel)?;
        if loc.name == new_name {
            return Ok(new_rel);
        }
        platform::rename_noreplace(&loc.abs, &loc.abs.with_file_name(new_name))
            .map_err(|e| move_error(&rel, &new_rel, e))?;
        Ok(new_rel)
    }

    /// Moves an entry into the folder `dest_dir`, keeping its name. Moving
    /// into the folder it is already in changes nothing.
    ///
    /// Returns the new path spelled from the destination's real location
    /// (links in `dest_dir` resolved), so it stays valid after the move.
    pub fn move_to(&self, path: impl AsRef<str>, dest_dir: impl AsRef<str>) -> Result<RelPath> {
        let rel = RelPath::new(path.as_ref())?;
        let dest = RelPath::new(dest_dir.as_ref())?;
        self.guard_git(&rel)?;
        self.guard_git(&dest)?;
        let loc = self.locate(&rel)?;
        let dest_abs = self.existing_dir(&dest)?;
        // `loc.abs` is canonical for a real folder (it is not a link).
        if loc.meta.is_dir() && dest_abs.starts_with(&loc.abs) {
            return Err(FsError::invalid(
                dest.label(),
                "can not move a folder into itself",
            ));
        }
        let new_rel = self.rel_of(&dest_abs, &dest).child(&loc.name);
        if loc.abs.parent() == Some(dest_abs.as_path()) {
            return Ok(new_rel);
        }
        platform::rename_noreplace(&loc.abs, &dest_abs.join(&loc.name))
            .map_err(|e| move_error(&rel, &new_rel, e))?;
        Ok(new_rel)
    }

    /// Copies an entry next to itself as `name copy.ext`, `name copy 2.ext`, ...
    ///
    /// Folders are copied recursively; links are recreated as links (not
    /// followed; a Windows junction as a junction). The first free name is
    /// taken atomically, so nothing is overwritten. If a folder copy fails
    /// part way, what this call created is removed again (its files and
    /// links, and its folders once empty) and the error names the source
    /// entry that could not be copied.
    pub fn duplicate(&self, path: impl AsRef<str>) -> Result<RelPath> {
        let rel = RelPath::new(path.as_ref())?;
        self.guard_git(&rel)?;
        let loc = self.locate(&rel)?;
        let (parent, _) = split(&rel);
        let dir = loc.abs.parent().unwrap_or(&self.root).to_path_buf();
        let ft = loc.meta.file_type();
        for n in 1..=MAX_COPY_ATTEMPTS {
            let candidate = copy_name(&loc.name, n, ft.is_dir());
            if let Err(reason) = validate_name(&candidate) {
                let why = match reason {
                    NameError::TooLong => "the name is too long to add a copy suffix",
                    _ => "no valid copy name can be made from this name",
                };
                return Err(FsError::invalid(rel.label(), why));
            }
            let new_rel = parent.child(&candidate);
            match copy_entry(&loc.abs, &dir.join(&candidate), ft) {
                Ok(true) => return Ok(new_rel),
                Ok(false) => continue,
                Err(CopyFailure { at: None, err }) => {
                    return Err(FsError::from_io(new_rel.label(), err));
                }
                Err(CopyFailure { at: Some(at), err }) => {
                    return Err(FsError::from_io(source_label(&rel, &loc.abs, &at), err));
                }
            }
        }
        Err(FsError::AlreadyExists(
            parent
                .child(&copy_name(&loc.name, MAX_COPY_ATTEMPTS, ft.is_dir()))
                .label(),
        ))
    }

    /// Sends entries to the OS recycle bin / trash. There is no permanent
    /// delete. Every path is checked first; if one is bad, nothing is sent.
    ///
    /// Paths that name the same entry (another case, an 8.3 name, a link in
    /// a parent folder) count once, and paths inside another listed folder
    /// are folded into it. Returns the trashed paths, spelled from their
    /// real location.
    ///
    /// On Windows the shell parses plain paths, which drop a trailing dot
    /// or space and treat device names specially; such an entry is refused
    /// (`InvalidOperation`) instead of trashing a different file. Renaming
    /// it first works.
    pub fn trash<I, S>(&self, paths: I) -> Result<Vec<RelPath>>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut items: Vec<(PathBuf, RelPath)> = Vec::new();
        for path in paths {
            let rel = RelPath::new(path.as_ref())?;
            self.guard_git(&rel)?;
            let loc = self.locate(&rel)?;
            if !platform::survives_win32_parsing(&loc.abs) {
                return Err(FsError::invalid(
                    rel.label(),
                    "the recycle bin can not take a name ending in a dot or space, or a device name",
                ));
            }
            let real = self.rel_of(&loc.abs, &rel);
            items.push((loc.abs, real));
        }
        // Canonical paths: one spelling per entry, parents before children.
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items.dedup_by(|a, b| a.0 == b.0);
        let mut kept: Vec<(PathBuf, RelPath)> = Vec::with_capacity(items.len());
        for item in items {
            if !kept.iter().any(|(k, _)| item.0.starts_with(k)) {
                kept.push(item);
            }
        }
        if !kept.is_empty() {
            trash::delete_all(kept.iter().map(|(abs, _)| abs))
                .map_err(|e| trash_failure(&e, &kept))?;
        }
        Ok(kept.into_iter().map(|(_, rel)| rel).collect())
    }

    /// Watches the whole root; events arrive on the returned channel.
    pub fn watch(&self, config: WatchConfig) -> Result<(Watcher, mpsc::Receiver<WatchEvent>)> {
        let (tx, rx) = mpsc::channel();
        let watcher = self.watch_with(config, move |event| {
            let _ = tx.send(event);
        })?;
        Ok((watcher, rx))
    }

    /// Watches the whole root; `on_event` runs on the watcher's thread.
    ///
    /// While a watcher runs, listings trust its events to keep the ignore
    /// rules current instead of checking the rule files every time.
    pub fn watch_with<F>(&self, config: WatchConfig, on_event: F) -> Result<Watcher>
    where
        F: FnMut(WatchEvent) + Send + 'static,
    {
        Watcher::start(self.root.clone(), config, Arc::clone(&self.rules), on_event)
    }

    /// Lexical `.git` check (cheap, and gives the right error for paths
    /// that do not exist). The resolved paths are checked again.
    pub(crate) fn guard_git(&self, rel: &RelPath) -> Result<()> {
        if rel.touches_git() {
            Err(git_error(rel))
        } else {
            Ok(())
        }
    }

    /// The canonical `abs` must lie inside the root and not inside `.git`.
    fn check_inside(&self, abs: &Path, rel: &RelPath) -> Result<()> {
        let Ok(rest) = abs.strip_prefix(&self.root) else {
            return Err(FsError::OutsideRoot(rel.label()));
        };
        let in_git = rest.components().any(|c| match c {
            Component::Normal(name) => name.to_str().is_some_and(is_git_name),
            _ => false,
        });
        if in_git {
            return Err(git_error(rel));
        }
        Ok(())
    }

    /// Root-relative form of a canonical path inside the root (`fallback`
    /// if it can not be spelled as a [`RelPath`]).
    fn rel_of(&self, abs: &Path, fallback: &RelPath) -> RelPath {
        let Ok(rest) = abs.strip_prefix(&self.root) else {
            return fallback.clone();
        };
        let mut out = String::new();
        for comp in rest.components() {
            let Component::Normal(name) = comp else {
                return fallback.clone();
            };
            let Some(name) = name.to_str() else {
                return fallback.clone();
            };
            if !out.is_empty() {
                out.push('/');
            }
            out.push_str(name);
        }
        RelPath::from_normalized(out)
    }

    /// Canonical path of a folder, verified to be inside the root and not
    /// inside `.git` (links, case and 8.3 names resolved).
    fn dir_abs(&self, rel: &RelPath) -> Result<PathBuf> {
        if rel.is_root() {
            return Ok(self.root.clone());
        }
        let canon = fs::canonicalize(rel.to_abs(&self.root))
            .map_err(|e| FsError::from_io(rel.label(), e))?;
        self.check_inside(&canon, rel)?;
        Ok(canon)
    }

    /// Like [`Self::dir_abs`], and the path must be a folder.
    pub(crate) fn existing_dir(&self, rel: &RelPath) -> Result<PathBuf> {
        let abs = self.dir_abs(rel)?;
        let meta = fs::metadata(&abs).map_err(|e| FsError::from_io(rel.label(), e))?;
        if !meta.is_dir() {
            return Err(FsError::NotADirectory(rel.label()));
        }
        Ok(abs)
    }

    pub(crate) fn disk_name(&self, abs: &Path, meta: &Metadata, rel: &RelPath) -> Result<String> {
        let name = platform::disk_name(abs, meta).map_err(|e| FsError::from_io(rel.label(), e))?;
        Ok(name
            .into_string()
            .unwrap_or_else(|_| rel.name().unwrap_or_default().to_owned()))
    }

    /// An existing entry (not the root). The parent is canonical and inside
    /// the root; the last component is not followed, so a symlink is the
    /// link itself. Its on-disk name must not be `.git`.
    fn locate(&self, rel: &RelPath) -> Result<Located> {
        let (Some(parent), Some(name)) = (rel.parent(), rel.name()) else {
            return Err(FsError::invalid(".", "not allowed on the workspace root"));
        };
        let dir = self.dir_abs(&parent)?;
        let given = dir.join(name);
        let meta = fs::symlink_metadata(&given).map_err(|e| FsError::from_io(rel.label(), e))?;
        let disk = self.disk_name(&given, &meta, rel)?;
        if is_git_name(&disk) {
            return Err(git_error(rel));
        }
        let abs = if disk == name { given } else { dir.join(&disk) };
        Ok(Located {
            abs,
            name: disk,
            meta,
        })
    }

    /// Validated target for a new entry `name` in `parent`.
    fn new_child(&self, parent: &str, name: &str) -> Result<(PathBuf, RelPath)> {
        check_name(name)?;
        let parent = RelPath::new(parent)?;
        let rel = parent.child(name);
        self.guard_git(&rel)?;
        let dir = self.existing_dir(&parent)?;
        Ok((dir.join(name), rel))
    }
}

pub(crate) fn git_error(rel: &RelPath) -> FsError {
    FsError::invalid(rel.label(), "not allowed inside .git")
}

pub(crate) fn check_name(name: &str) -> Result<()> {
    validate_name(name).map_err(|reason| FsError::InvalidName {
        name: name.to_owned(),
        reason,
    })
}

/// Parent and name of a non-root path (callers checked it is not the root).
fn split(rel: &RelPath) -> (RelPath, &str) {
    (
        rel.parent().unwrap_or_default(),
        rel.name().unwrap_or_default(),
    )
}

fn move_error(src: &RelPath, dst: &RelPath, e: io::Error) -> FsError {
    if e.kind() == io::ErrorKind::NotFound {
        FsError::NotFound(src.label())
    } else {
        FsError::from_io(dst.label(), e)
    }
}

/// Maps a trash failure to the item it concerns, without absolute paths.
fn trash_failure(err: &trash::Error, items: &[(PathBuf, RelPath)]) -> FsError {
    let mentioned = platform::trash_error_text(err).and_then(|text| {
        items
            .iter()
            .filter_map(|(abs, rel)| {
                let forms = [
                    abs.to_string_lossy().into_owned(),
                    platform::plain_path(abs).to_string_lossy().into_owned(),
                ];
                let longest = forms
                    .iter()
                    .filter(|f| text.contains(f.as_str()))
                    .map(String::len)
                    .max()?;
                Some((longest, rel))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, rel)| rel)
    });
    let rel = mentioned.or(items.first().map(|(_, rel)| rel));
    let label = rel.map(RelPath::label).unwrap_or_else(|| ".".to_owned());
    FsError::from_io(label, platform::trash_error(err))
}

fn read_entry(
    dir: &RelPath,
    real: Option<&RelPath>,
    item: &DirEntry,
    rules: &DirRules,
) -> Option<Entry> {
    let name = item.file_name().into_string().ok()?;
    if is_git_name(&name) {
        return None;
    }
    // An entry that vanished since the enumeration is skipped.
    let kind = EntryKind::of(item.file_type().ok()?);
    let info = platform::entry_info(item, kind);
    let path = dir.child(&name);
    let is_dir = kind == EntryKind::Dir;
    let is_ignored = match real {
        None => rules.is_ignored(path.as_str(), is_dir),
        Some(real) => rules.is_ignored(real.child(&name).as_str(), is_dir),
    };
    Some(Entry {
        is_ignored,
        is_hidden: name.starts_with('.') || info.hidden_attr,
        name,
        path,
        kind,
        size: info.size,
        modified: info.modified,
    })
}

/// Folders first, then natural case-insensitive order; ties broken by the
/// exact name so the order is total and independent of the OS.
pub(crate) fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        (a.kind != EntryKind::Dir)
            .cmp(&(b.kind != EntryKind::Dir))
            .then_with(|| natural_cmp(&a.name, &b.name))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// Creates an empty file; fails if anything exists at `path`.
fn create_new_file(path: &Path) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map(drop)
}

/// True if a create failed because the name is in use. Windows reports a
/// folder in the way as "access denied", so the path is checked too.
fn is_taken(e: &io::Error, path: &Path) -> bool {
    e.kind() == io::ErrorKind::AlreadyExists || fs::symlink_metadata(path).is_ok()
}

/// A failed copy; `at` is the source entry inside a folder copy that failed.
struct CopyFailure {
    at: Option<PathBuf>,
    err: io::Error,
}

/// Something a folder copy created, for undoing it.
enum Made {
    File(PathBuf),
    Link(PathBuf),
    Dir(PathBuf),
}

/// Copies `src` to the new path `dst`. `Ok(false)` means `dst` was taken.
fn copy_entry(src: &Path, dst: &Path, ft: FileType) -> std::result::Result<bool, CopyFailure> {
    let reserved = if ft.is_symlink() {
        platform::copy_link(src, dst)
    } else if ft.is_dir() {
        fs::create_dir(dst)
    } else {
        // Reserve the name atomically, then copy over the placeholder.
        create_new_file(dst)
    };
    match reserved {
        Err(e) if is_taken(&e, dst) => return Ok(false),
        Err(err) => return Err(CopyFailure { at: None, err }),
        Ok(()) => {}
    }
    if ft.is_dir() {
        let mut made = Vec::new();
        if let Err(failure) = copy_tree(src, dst, &mut made) {
            undo(&made);
            let _ = fs::remove_dir(dst);
            return Err(failure);
        }
    } else if !ft.is_symlink()
        && let Err(err) = fs::copy(src, dst)
    {
        // Only the placeholder created above is removed.
        let _ = fs::remove_file(dst);
        return Err(CopyFailure { at: None, err });
    }
    Ok(true)
}

/// Copies the contents of `src` into the new empty folder `dst`, recording
/// everything it creates in `made`.
fn copy_tree(src: &Path, dst: &Path, made: &mut Vec<Made>) -> std::result::Result<(), CopyFailure> {
    let fail = |at: &Path, err| CopyFailure {
        at: Some(at.to_path_buf()),
        err,
    };
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((from, to)) = stack.pop() {
        for item in fs::read_dir(&from).map_err(|e| fail(&from, e))? {
            let item = item.map_err(|e| fail(&from, e))?;
            let path = item.path();
            let ft = item.file_type().map_err(|e| fail(&path, e))?;
            let target = to.join(item.file_name());
            if ft.is_symlink() {
                platform::copy_link(&path, &target).map_err(|e| fail(&path, e))?;
                made.push(Made::Link(target));
            } else if ft.is_dir() {
                fs::create_dir(&target).map_err(|e| fail(&path, e))?;
                made.push(Made::Dir(target.clone()));
                stack.push((path, target));
            } else if let Err(e) = fs::copy(&path, &target) {
                // A partly written copy is ours too (the folder is new).
                if fs::symlink_metadata(&target).is_ok() {
                    made.push(Made::File(target));
                }
                return Err(fail(&path, e));
            } else {
                made.push(Made::File(target));
            }
        }
    }
    Ok(())
}

/// Best-effort removal of what a failed copy created, newest first. Folders
/// are only removed when empty, so nothing else can be lost.
fn undo(made: &[Made]) {
    for item in made.iter().rev() {
        let _ = match item {
            Made::File(p) => fs::remove_file(p),
            Made::Link(p) => platform::remove_link(p),
            Made::Dir(p) => fs::remove_dir(p),
        };
    }
}

/// Root-relative label of the source entry `at` inside the copied `base`.
fn source_label(rel: &RelPath, base: &Path, at: &Path) -> String {
    let mut out = rel.clone();
    if let Ok(rest) = at.strip_prefix(base) {
        for comp in rest.components() {
            if let Component::Normal(name) = comp {
                out = out.child(&name.to_string_lossy());
            }
        }
    }
    out.label()
}
