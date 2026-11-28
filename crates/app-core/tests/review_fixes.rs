//! Regression tests for the second review (one section per finding).
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use app_core::{EntryKind, FsError, NameError, WatchConfig, WatchEvent, Workspace, plain_path};
use common::*;

fn invalid_op<T: std::fmt::Debug>(what: &str, r: Result<T, FsError>) {
    match r {
        Err(FsError::InvalidOperation { .. }) => {}
        other => panic!("{what}: expected InvalidOperation, got {other:?}"),
    }
}

fn rels(paths: &[app_core::RelPath]) -> Vec<&str> {
    paths.iter().map(|p| p.as_str()).collect()
}

// --- Trash with names Win32 would rewrite (trailing dot or space) ---------

#[cfg(windows)]
#[test]
fn trash_refuses_names_that_win32_parsing_would_change() {
    let (dir, ws) = workspace();
    let root = ws.root().to_path_buf(); // verbatim: keeps `victim.` as is
    fs::write(root.join("victim"), "v").unwrap();
    fs::write(root.join("victim."), "dot").unwrap();
    fs::write(root.join("trail "), "space").unwrap();
    fs::create_dir(root.join("dir")).unwrap();
    fs::write(root.join("dir").join("x.md"), "keep").unwrap();
    fs::create_dir(root.join("dir.")).unwrap();
    fs::write(root.join("dir.").join("x.md"), "dotted").unwrap();
    touch(dir.path(), "ok.md");

    for bad in ["victim.", "trail ", "dir.", "dir./x.md"] {
        invalid_op(bad, ws.trash([bad]));
    }
    // One bad path stops the whole call.
    invalid_op("mixed", ws.trash(["ok.md", "victim."]));
    assert!(exists(dir.path(), "ok.md"));
    for p in [
        &["victim"][..],
        &["victim."],
        &["trail "],
        &["dir", "x.md"],
        &["dir.", "x.md"],
    ] {
        let abs = p.iter().fold(root.clone(), |a, c| a.join(c));
        assert!(fs::symlink_metadata(&abs).is_ok(), "{p:?} must survive");
    }
    assert_eq!(fs::read_to_string(root.join("victim")).unwrap(), "v");

    // The other operations address the right entry; after a rename it can go.
    assert_eq!(ws.entry("victim.").unwrap().name, "victim.");
    let renamed = ws.rename("victim.", "victim2").unwrap();
    assert_eq!(ws.trash([renamed.as_str()]).unwrap().len(), 1);
    assert_eq!(fs::read_to_string(root.join("victim")).unwrap(), "v");
}

// --- Trash: one entry under several spellings ------------------------------

#[test]
fn trash_counts_each_entry_once_whatever_the_spelling() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a.md");
    write(root, "dir/x.md", "x");
    write(root, "real/inside.md", "i");
    touch(root, "keep.md");

    if cfg!(windows) {
        // Case-insensitive file system: `A.md` is `a.md`.
        let trashed = ws.trash(["a.md", "A.md"]).unwrap();
        assert_eq!(rels(&trashed), vec!["a.md"]);
        assert!(!exists(root, "a.md"));
        let trashed = ws.trash(["dir", "DIR/x.md"]).unwrap();
        assert_eq!(rels(&trashed), vec!["dir"], "folded into the folder");
        assert!(!exists(root, "dir"));
    }
    if try_dir_link(&abs(root, "real"), &abs(root, "in-link")) {
        // A path through a link inside the root names the real entry.
        let trashed = ws.trash(["real", "in-link/inside.md"]).unwrap();
        assert_eq!(rels(&trashed), vec!["real"]);
        assert!(!exists(root, "real"));
    }
    assert!(exists(root, "keep.md"));
}

// --- resolve(): the last component -----------------------------------------

#[test]
fn resolve_checks_the_last_component() {
    let (dir, ws) = workspace();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "private.txt", "keep me");
    let root = dir.path();
    write(root, "real/inside.md", "x");
    touch(root, "f.md");

    // A link pointing outside is refused, whatever it is used for next.
    if try_dir_link(outside.path(), &abs(root, "out")) {
        assert!(matches!(ws.resolve("out"), Err(FsError::OutsideRoot(_))));
        assert!(matches!(
            ws.resolve("out/private.txt"),
            Err(FsError::OutsideRoot(_))
        ));
    }
    if try_file_link(&abs(outside.path(), "private.txt"), &abs(root, "flink")) {
        assert!(matches!(ws.resolve("flink"), Err(FsError::OutsideRoot(_))));
    }
    // A link inside the root resolves to its target.
    if try_dir_link(&abs(root, "real"), &abs(root, "in-link")) {
        let target = ws.resolve("in-link").unwrap();
        assert_eq!(target, fs::canonicalize(abs(root, "real")).unwrap());
    }
    // A link whose target is gone can not be resolved.
    mkdir(root, "gone");
    if try_dir_link(&abs(root, "gone"), &abs(root, "dangling")) {
        fs::remove_dir(abs(root, "gone")).unwrap();
        invalid_op("dangling", ws.resolve("dangling"));
    }
    // The parent must be a folder.
    assert!(matches!(
        ws.resolve("f.md/x"),
        Err(FsError::NotADirectory(_))
    ));
    // `.git` is out of bounds.
    touch(root, ".git/config");
    invalid_op(".git/config", ws.resolve(".git/config"));
}

#[test]
fn resolve_validates_new_names() {
    let (dir, ws) = workspace();
    mkdir(dir.path(), "notes");
    for (name, reason) in [
        ("notes/trail.", NameError::TrailingDotOrSpace),
        ("notes/trail ", NameError::TrailingDotOrSpace),
        ("notes/CON", NameError::ReservedDeviceName),
        ("notes/nul.txt", NameError::ReservedDeviceName),
        ("notes/what?.md", NameError::ReservedChar('?')),
    ] {
        match ws.resolve(name) {
            Err(FsError::InvalidName { reason: got, .. }) => assert_eq!(got, reason, "{name}"),
            other => panic!("{name}: {other:?}"),
        }
    }
    assert!(ws.resolve("notes/new.md").unwrap().ends_with("new.md"));
}

// --- .git through 8.3 names and links --------------------------------------

#[test]
fn git_is_protected_through_links() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".git/HEAD", "ref");
    touch(root, "a.md");
    if !try_dir_link(&abs(root, ".git"), &abs(root, "g")) {
        eprintln!("skipping: the OS does not allow directory links here");
        return;
    }
    invalid_op("list", ws.list_dir("g"));
    invalid_op("entry", ws.entry("g/HEAD"));
    invalid_op("rename", ws.rename("g/HEAD", "HEAD.bak"));
    invalid_op("create", ws.create_file("g", "planted"));
    invalid_op("mkdir", ws.create_dir("g", "planted"));
    invalid_op("move in", ws.move_to("a.md", "g"));
    invalid_op("move out", ws.move_to("g/HEAD", ""));
    invalid_op("duplicate", ws.duplicate("g/HEAD"));
    invalid_op("resolve", ws.resolve("g/HEAD"));
    invalid_op("trash", ws.trash(["g/HEAD"]));
    assert_eq!(read(root, ".git/HEAD"), "ref");
    assert!(!exists(root, ".git/planted"));
    // The link itself is an ordinary entry; trashing it keeps `.git`.
    assert_eq!(ws.trash(["g"]).unwrap().len(), 1);
    assert_eq!(read(root, ".git/HEAD"), "ref");
}

#[cfg(windows)]
#[test]
fn git_is_protected_through_short_names() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".git/HEAD", "ref");
    touch(root, "a.md");
    let Some(short) = short_name(&abs(root, ".git")) else {
        eprintln!("skipping: no 8.3 names on this volume");
        return;
    };
    let inside = format!("{short}/HEAD");
    invalid_op("list", ws.list_dir(&short));
    invalid_op("entry", ws.entry(&short));
    invalid_op("entry inside", ws.entry(&inside));
    invalid_op("rename", ws.rename(&inside, "HEAD.bak"));
    invalid_op("rename dir", ws.rename(&short, "git"));
    invalid_op("create", ws.create_file(&short, "planted"));
    invalid_op("move", ws.move_to("a.md", &short));
    invalid_op("duplicate", ws.duplicate(&short));
    invalid_op("trash", ws.trash([short.as_str()]));
    invalid_op("resolve", ws.resolve(&inside));
    assert_eq!(read(root, ".git/HEAD"), "ref");
    assert_eq!(names(&ws.list_dir("").unwrap()), vec!["a.md"]);
}

#[cfg(windows)]
#[test]
fn ignore_rules_apply_through_short_names() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".gitignore", "node_modules/\n");
    touch(root, "node_modules/pkg/index.js");
    let Some(short) = short_name(&abs(root, "node_modules")) else {
        eprintln!("skipping: no 8.3 names on this volume");
        return;
    };
    let listed = ws.list_dir(&short).unwrap();
    assert_eq!(names(&listed), vec!["pkg"]);
    assert!(listed[0].is_ignored, "{listed:?}");
    assert_eq!(listed[0].path.as_str(), format!("{short}/pkg"));
}

// --- duplicate() with junctions, and rollback ------------------------------

#[cfg(windows)]
#[test]
fn duplicate_recreates_junctions_as_junctions() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "target/t.md", "t");
    write(root, "proj/a.md", "a");
    write(root, "proj/z.md", "z");
    assert!(try_junction(&abs(root, "target"), &abs(root, "proj/link")));

    let copy = ws.duplicate("proj").unwrap();
    assert_eq!(copy.as_str(), "proj copy");
    assert_eq!(
        names(&ws.list_dir("proj copy").unwrap()),
        vec!["a.md", "link", "z.md"]
    );
    assert_eq!(ws.entry("proj copy/link").unwrap().kind, EntryKind::Symlink);
    assert_eq!(
        fs::read_link(abs(root, "proj copy/link")).unwrap(),
        fs::read_link(abs(root, "proj/link")).unwrap()
    );
    assert_eq!(read(root, "proj copy/link/t.md"), "t");

    let link_copy = ws.duplicate("proj/link").unwrap();
    assert_eq!(link_copy.as_str(), "proj/link copy");
    assert_eq!(ws.entry("proj/link copy").unwrap().kind, EntryKind::Symlink);
    assert_eq!(read(root, "proj/link copy/t.md"), "t");
    // The target was not copied or touched.
    assert_eq!(names(&ws.list_dir("target").unwrap()), vec!["t.md"]);
}

#[cfg(windows)]
#[test]
fn failed_folder_copy_leaves_nothing_behind() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "proj/a/x.md", "x");
    write(root, "proj/b.md", "b");
    write(root, "proj/z/locked.md", "locked");
    let guard = lock(&abs(root, "proj/z/locked.md"));

    match ws.duplicate("proj") {
        Err(FsError::Io { path, .. }) => assert_eq!(path, "proj/z/locked.md"),
        other => panic!("expected an I/O error, got {other:?}"),
    }
    drop(guard);
    assert!(!exists(root, "proj copy"), "the partial copy was removed");
    assert_eq!(names(&ws.list_dir("").unwrap()), vec!["proj"]);
    assert_eq!(read(root, "proj/z/locked.md"), "locked");
    // It works once the file is free again.
    assert_eq!(ws.duplicate("proj").unwrap().as_str(), "proj copy");
}

// --- The watcher and .git/info/exclude, new repositories --------------------

fn wait_subtree(rx: &Receiver<WatchEvent>, want: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = BTreeSet::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(WatchEvent::Changed(c)) => {
                seen.extend(c.subtrees.iter().map(|s| s.as_str().to_owned()));
                if seen.contains(want) {
                    return;
                }
            }
            Ok(WatchEvent::Rescan) => return,
            Err(_) => panic!("no subtree {want:?}; saw {seen:?}"),
        }
    }
}

#[test]
fn watcher_reports_exclude_edits_and_new_repositories() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n");
    mkdir(root, ".git/info");
    touch(root, "a.md");
    touch(root, "sub/b.log");
    let (_watcher, rx) = ws
        .watch(WatchConfig {
            debounce: Duration::from_millis(80),
        })
        .unwrap();
    assert!(!find(&ws.list_dir("").unwrap(), "a.md").is_ignored);
    assert!(find(&ws.list_dir("sub").unwrap(), "b.log").is_ignored);

    write(root, ".git/info/exclude", "a.md\n");
    wait_subtree(&rx, "");
    assert!(find(&ws.list_dir("").unwrap(), "a.md").is_ignored);

    mkdir(root, "sub/.git");
    wait_subtree(&rx, "sub");
    assert!(!find(&ws.list_dir("sub").unwrap(), "b.log").is_ignored);

    fs::remove_dir(abs(root, "sub/.git")).unwrap();
    wait_subtree(&rx, "sub");
    assert!(find(&ws.list_dir("sub").unwrap(), "b.log").is_ignored);
}

/// While watched, listings trust the cache; the events keep it right,
/// also when a folder is replaced by another one with other rules.
#[test]
fn watched_rules_follow_renamed_folders() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "docs/.gitignore", "*.tmp\n");
    touch(root, "docs/x.tmp");
    write(root, "other/.gitignore", "*.md\n");
    touch(root, "other/x.tmp");
    let (_watcher, rx) = ws
        .watch(WatchConfig {
            debounce: Duration::from_millis(80),
        })
        .unwrap();
    assert!(find(&ws.list_dir("docs").unwrap(), "x.tmp").is_ignored);
    fs::rename(abs(root, "docs"), abs(root, "old")).unwrap();
    fs::rename(abs(root, "other"), abs(root, "docs")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while let Ok(event) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if let WatchEvent::Changed(c) = &event
            && c.dirs.iter().any(|d| d.is_root())
        {
            break;
        }
    }
    assert!(!find(&ws.list_dir("docs").unwrap(), "x.tmp").is_ignored);
}

// --- Rules from folders above the root ---------------------------------------

#[test]
fn rules_of_the_enclosing_repository_apply() {
    let outer = tempfile::tempdir().unwrap();
    let o = outer.path();
    mkdir(o, ".git/info");
    write(
        o,
        ".gitignore",
        "build/\n*.log\n/proj/secret.md\n/other.md\n",
    );
    write(o, ".git/info/exclude", "*.bak\n");
    for f in [
        "proj/build/out.bin",
        "proj/x.log",
        "proj/secret.md",
        "proj/other.md",
    ] {
        touch(o, f);
    }
    touch(o, "proj/a.bak");
    touch(o, "proj/sub/secret.md");
    let ws = Workspace::open(abs(o, "proj")).unwrap();
    let top = ws.list_dir("").unwrap();
    assert!(find(&top, "build").is_ignored);
    assert!(find(&top, "x.log").is_ignored);
    assert!(
        find(&top, "a.bak").is_ignored,
        "info/exclude of the repository"
    );
    assert!(
        find(&top, "secret.md").is_ignored,
        "anchored at the repository root"
    );
    assert!(!find(&top, "other.md").is_ignored, "anchored elsewhere");
    assert!(!find(&ws.list_dir("sub").unwrap(), "secret.md").is_ignored);
    assert!(ws.list_dir("build").unwrap().iter().all(|e| e.is_ignored));
    assert!(ws.entry("x.log").unwrap().is_ignored);
}

#[test]
fn an_ignored_root_is_not_ignored_as_a_whole() {
    let outer = tempfile::tempdir().unwrap();
    let o = outer.path();
    mkdir(o, ".git");
    write(o, ".gitignore", "proj/\n");
    touch(o, "proj/a.md");
    let ws = Workspace::open(abs(o, "proj")).unwrap();
    assert!(!find(&ws.list_dir("").unwrap(), "a.md").is_ignored);
}

#[test]
fn parent_rules_without_a_repository() {
    let outer = tempfile::tempdir().unwrap();
    let o = outer.path();
    write(o, ".gitignore", "*.log\n");
    write(o, ".ignore", "*.mp4\n");
    touch(o, "proj/x.log");
    touch(o, "proj/v.mp4");
    let ws = Workspace::open(abs(o, "proj")).unwrap();
    let top = ws.list_dir("").unwrap();
    assert!(
        !find(&top, "x.log").is_ignored,
        "no repository above: .gitignore is not used"
    );
    assert!(
        find(&top, "v.mp4").is_ignored,
        ".ignore applies from every parent"
    );
}

#[test]
fn a_root_repository_cuts_parent_git_rules_but_not_dot_ignore() {
    let outer = tempfile::tempdir().unwrap();
    let o = outer.path();
    mkdir(o, ".git");
    write(o, ".gitignore", "*.log\n");
    write(o, ".ignore", "*.mp4\n");
    mkdir(o, "proj/.git");
    touch(o, "proj/x.log");
    touch(o, "proj/v.mp4");
    let ws = Workspace::open(abs(o, "proj")).unwrap();
    let top = ws.list_dir("").unwrap();
    assert!(!find(&top, "x.log").is_ignored);
    assert!(find(&top, "v.mp4").is_ignored);
}

// --- .ignore across a nested repository --------------------------------------

#[test]
fn dot_ignore_still_applies_inside_a_nested_repository() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".ignore", "*.mp4\n");
    write(root, ".gitignore", "*.log\n");
    mkdir(root, "vendor/.git");
    touch(root, "vendor/big.mp4");
    touch(root, "vendor/a.log");
    let vendor = ws.list_dir("vendor").unwrap();
    assert!(
        find(&vendor, "big.mp4").is_ignored,
        ".ignore crosses the boundary"
    );
    assert!(!find(&vendor, "a.log").is_ignored, ".gitignore stops at it");
}

// --- Errors carry no absolute paths ---------------------------------------

#[cfg(windows)]
#[test]
fn trash_errors_name_the_item_without_absolute_paths() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "free.md");
    touch(root, "locked.txt");
    let guard = lock(&abs(root, "locked.txt"));
    let err = ws.trash(["free.md", "locked.txt"]).unwrap_err();
    drop(guard);
    let text = err.to_string();
    match &err {
        FsError::Io { path, source } => {
            assert_eq!(path, "locked.txt");
            assert_eq!(source.kind(), std::io::ErrorKind::ResourceBusy, "{text}");
        }
        other => panic!("expected an I/O error, got {other:?}"),
    }
    let root_text = root.to_string_lossy();
    assert!(!text.contains(root_text.as_ref()), "{text}");
    let user_dir = root
        .ancestors()
        .nth(4)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(!text.contains(&user_dir), "{text}");
}

// --- move_to() returns a path that exists -----------------------------------

#[test]
fn move_through_a_link_returns_the_real_path() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a/x.md");
    mkdir(root, "c");
    if !try_dir_link(&abs(root, "c"), &abs(root, "a/b")) {
        eprintln!("skipping: the OS does not allow directory links here");
        return;
    }
    let moved = ws.move_to("a", "a/b").unwrap();
    assert_eq!(moved.as_str(), "c/a");
    assert_eq!(ws.entry(moved.as_str()).unwrap().kind, EntryKind::Dir);
    assert!(exists(root, "c/a/x.md"));
}

// --- duplicate() of a long name ----------------------------------------------

#[test]
fn duplicate_shortens_long_names() {
    let (dir, ws) = workspace();
    let name = format!("{}.md", "a".repeat(250));
    write(dir.path(), &name, "body");
    let copy = ws.duplicate(&name).unwrap();
    let copy_name = copy.name().unwrap();
    assert!(app_core::validate_name(copy_name).is_ok());
    assert!(copy_name.ends_with(" copy.md"), "{copy_name}");
    assert_eq!(read(dir.path(), copy.as_str()), "body");
    let second = ws.duplicate(&name).unwrap();
    assert!(second.as_str().ends_with(" copy 2.md"));
}

// --- plain_path() for other programs ----------------------------------------

#[test]
fn plain_paths_for_other_programs() {
    let (dir, ws) = workspace();
    touch(dir.path(), "note.md");
    let plain = plain_path(&ws.resolve("note.md").unwrap());
    assert!(plain.exists());
    if cfg!(windows) {
        assert!(!plain.to_string_lossy().starts_with(r"\\?\"), "{plain:?}");
        // A name the plain form would change keeps the verbatim form.
        let odd = ws.root().join("odd.");
        assert_eq!(plain_path(&odd), odd);
    }
    assert_eq!(
        fs::canonicalize(&plain).unwrap(),
        fs::canonicalize(ws.root().join("note.md")).unwrap()
    );
}
