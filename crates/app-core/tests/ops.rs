mod common;

use app_core::{EntryKind, FsError, NameError};
use common::*;

#[test]
fn create_file_and_dir() {
    let (dir, ws) = workspace();
    let root = dir.path();
    mkdir(root, "notes");

    let f = ws.create_file("notes", "new.md").unwrap();
    assert_eq!(f.as_str(), "notes/new.md");
    assert_eq!(read(root, "notes/new.md"), "");
    let d = ws.create_dir("", "assets").unwrap();
    assert_eq!(d.as_str(), "assets");
    assert_eq!(ws.entry("assets").unwrap().kind, EntryKind::Dir);
    let nested = ws.create_dir("assets", "日本語").unwrap();
    assert_eq!(nested.as_str(), "assets/日本語");
    assert_eq!(names(&ws.list_dir("assets").unwrap()), vec!["日本語"]);
}

#[test]
fn create_never_overwrites() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "keep.md", "precious");
    mkdir(root, "folder");
    assert!(matches!(ws.create_file("", "keep.md"), Err(FsError::AlreadyExists(p)) if p == "keep.md"));
    assert!(matches!(ws.create_file("", "folder"), Err(FsError::AlreadyExists(_))));
    assert!(matches!(ws.create_dir("", "keep.md"), Err(FsError::AlreadyExists(_))));
    assert!(matches!(ws.create_dir("", "folder"), Err(FsError::AlreadyExists(_))));
    assert_eq!(read(root, "keep.md"), "precious");
    if cfg!(windows) {
        // Case-insensitive file system: a different case is the same file.
        assert!(matches!(ws.create_file("", "KEEP.md"), Err(FsError::AlreadyExists(_))));
        assert_eq!(read(root, "keep.md"), "precious");
    }
}

#[test]
fn create_errors() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "file.md");
    assert!(matches!(ws.create_file("missing", "x.md"), Err(FsError::NotFound(p)) if p == "missing"));
    assert!(matches!(ws.create_dir("missing/deep", "x"), Err(FsError::NotFound(_))));
    assert!(matches!(ws.create_file("file.md", "x.md"), Err(FsError::NotADirectory(_))));
    let cases = [
        ("", NameError::Empty),
        ("a/b", NameError::Separator),
        ("CON", NameError::ReservedDeviceName),
        ("nul.md", NameError::ReservedDeviceName),
        ("x.", NameError::TrailingDotOrSpace),
        ("x ", NameError::TrailingDotOrSpace),
        ("a:b", NameError::ReservedChar(':')),
        ("..", NameError::DotName),
    ];
    for (name, want) in cases {
        match ws.create_file("", name) {
            Err(FsError::InvalidName { reason, .. }) => assert_eq!(reason, want, "{name:?}"),
            other => panic!("{name:?}: {other:?}"),
        }
        assert!(matches!(ws.create_dir("", name), Err(FsError::InvalidName { .. })));
    }
}

#[test]
fn rename_in_place() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "d/old.md", "body");
    write(root, "d/other.md", "other");
    mkdir(root, "folder");

    let new = ws.rename("d/old.md", "new.md").unwrap();
    assert_eq!(new.as_str(), "d/new.md");
    assert!(!exists(root, "d/old.md"));
    assert_eq!(read(root, "d/new.md"), "body");

    // Same name: no-op.
    assert_eq!(ws.rename("d/new.md", "new.md").unwrap().as_str(), "d/new.md");

    // Existing target: refused, both intact.
    assert!(matches!(
        ws.rename("d/new.md", "other.md"),
        Err(FsError::AlreadyExists(p)) if p == "d/other.md"
    ));
    assert_eq!(read(root, "d/new.md"), "body");
    assert_eq!(read(root, "d/other.md"), "other");

    // Folder onto an existing folder name, and a folder rename.
    assert!(matches!(ws.rename("folder", "d"), Err(FsError::AlreadyExists(_))));
    assert_eq!(ws.rename("folder", "renamed").unwrap().as_str(), "renamed");
    assert_eq!(ws.entry("renamed").unwrap().kind, EntryKind::Dir);

    // Case-only rename works everywhere.
    let upper = ws.rename("d/new.md", "New.md").unwrap();
    assert_eq!(upper.as_str(), "d/New.md");
    assert!(names(&ws.list_dir("d").unwrap()).contains(&"New.md"));
    assert_eq!(read(root, "d/New.md"), "body");
}

#[test]
fn rename_errors() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a.md");
    assert!(matches!(ws.rename("missing.md", "x.md"), Err(FsError::NotFound(p)) if p == "missing.md"));
    assert!(matches!(ws.rename("nodir/a.md", "x.md"), Err(FsError::NotFound(_))));
    assert!(matches!(ws.rename("a.md", "b/c.md"), Err(FsError::InvalidName { .. })));
    assert!(matches!(ws.rename("a.md", "PRN"), Err(FsError::InvalidName { .. })));
    assert!(matches!(ws.rename("a.md", ""), Err(FsError::InvalidName { .. })));
    assert!(exists(root, "a.md"));
}

#[test]
fn move_between_folders() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "inbox/clip.md", "clip");
    mkdir(root, "archive/2026");
    write(root, "proj/sub/deep.md", "deep");

    let moved = ws.move_to("inbox/clip.md", "archive/2026").unwrap();
    assert_eq!(moved.as_str(), "archive/2026/clip.md");
    assert_eq!(read(root, "archive/2026/clip.md"), "clip");
    assert!(!exists(root, "inbox/clip.md"));

    // Folders move with their contents; the root is a valid destination.
    let moved = ws.move_to("proj/sub", "").unwrap();
    assert_eq!(moved.as_str(), "sub");
    assert_eq!(read(root, "sub/deep.md"), "deep");

    // Same folder: unchanged.
    assert_eq!(ws.move_to("sub", "").unwrap().as_str(), "sub");
    assert_eq!(
        ws.move_to("archive/2026/clip.md", "archive/2026/").unwrap().as_str(),
        "archive/2026/clip.md"
    );
}

#[test]
fn move_errors() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "a/x.md", "a");
    write(root, "b/x.md", "b");
    touch(root, "file.md");
    mkdir(root, "tree/child");

    assert!(matches!(
        ws.move_to("a/x.md", "b"),
        Err(FsError::AlreadyExists(p)) if p == "b/x.md"
    ));
    assert_eq!(read(root, "a/x.md"), "a");
    assert_eq!(read(root, "b/x.md"), "b");

    assert!(matches!(ws.move_to("missing.md", "b"), Err(FsError::NotFound(_))));
    assert!(matches!(ws.move_to("a/x.md", "nowhere"), Err(FsError::NotFound(p)) if p == "nowhere"));
    assert!(matches!(ws.move_to("a/x.md", "file.md"), Err(FsError::NotADirectory(_))));
    assert!(matches!(
        ws.move_to("tree", "tree"),
        Err(FsError::InvalidOperation { .. })
    ));
    assert!(matches!(
        ws.move_to("tree", "tree/child"),
        Err(FsError::InvalidOperation { .. })
    ));
    if cfg!(windows) {
        // Different case still refers to the same folder.
        assert!(matches!(
            ws.move_to("TREE", "tree/child"),
            Err(FsError::InvalidOperation { .. })
        ));
    }
    assert!(exists(root, "tree/child"));
}

#[test]
fn duplicate_naming_sequence() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "d/a.md", "A");
    write(root, "d/.env", "SECRET=1");

    let c1 = ws.duplicate("d/a.md").unwrap();
    assert_eq!(c1.as_str(), "d/a copy.md");
    let c2 = ws.duplicate("d/a.md").unwrap();
    assert_eq!(c2.as_str(), "d/a copy 2.md");
    let c3 = ws.duplicate("d/a copy.md").unwrap();
    assert_eq!(c3.as_str(), "d/a copy 3.md");
    for p in ["d/a.md", "d/a copy.md", "d/a copy 2.md", "d/a copy 3.md"] {
        assert_eq!(read(root, p), "A");
    }
    assert_eq!(ws.duplicate("d/.env").unwrap().as_str(), "d/.env copy");

    // A gap is filled first.
    std::fs::remove_file(abs(root, "d/a copy 2.md")).unwrap();
    assert_eq!(ws.duplicate("d/a.md").unwrap().as_str(), "d/a copy 2.md");

    // Any kind of entry occupying a candidate name is skipped, not replaced.
    write(root, "e/b.md", "B");
    mkdir(root, "e/b copy.md");
    assert_eq!(ws.duplicate("e/b.md").unwrap().as_str(), "e/b copy 2.md");
    assert!(ws.list_dir("e/b copy.md").unwrap().is_empty());
}

#[test]
fn duplicate_folder_recursively() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "kit/logo.svg", "<svg/>");
    write(root, "kit/fonts/a.ttf", "font");
    mkdir(root, "kit/empty");

    let copy = ws.duplicate("kit").unwrap();
    assert_eq!(copy.as_str(), "kit copy");
    assert_eq!(read(root, "kit copy/logo.svg"), "<svg/>");
    assert_eq!(read(root, "kit copy/fonts/a.ttf"), "font");
    assert!(exists(root, "kit copy/empty"));
    assert_eq!(ws.duplicate("kit").unwrap().as_str(), "kit copy 2");
    // The original is untouched.
    assert_eq!(names(&ws.list_dir("kit").unwrap()), vec!["empty", "fonts", "logo.svg"]);
}

#[test]
fn duplicate_errors() {
    let (_dir, ws) = workspace();
    assert!(matches!(ws.duplicate("missing.md"), Err(FsError::NotFound(_))));
    assert!(matches!(ws.duplicate(""), Err(FsError::InvalidOperation { .. })));
}

#[test]
fn trash_sends_to_recycle_bin() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "junk.txt", "junk");
    write(root, "old/inner.md", "x");
    touch(root, "keep.md");

    let trashed = ws.trash(["junk.txt"]).unwrap();
    assert_eq!(trashed.len(), 1);
    assert_eq!(trashed[0].as_str(), "junk.txt");
    assert!(!exists(root, "junk.txt"));

    // A path inside another trashed folder is folded into it.
    let trashed = ws.trash(["old/inner.md", "old", "old"]).unwrap();
    let got: Vec<&str> = trashed.iter().map(|p| p.as_str()).collect();
    assert_eq!(got, vec!["old"]);
    assert!(!exists(root, "old"));
    assert!(exists(root, "keep.md"));
    assert!(ws.trash(Vec::<&str>::new()).unwrap().is_empty());
}

#[test]
fn trash_validates_everything_first() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a.md");
    assert!(matches!(ws.trash(["a.md", "missing.md"]), Err(FsError::NotFound(p)) if p == "missing.md"));
    assert!(exists(root, "a.md"), "nothing trashed when one path is bad");
}

#[test]
fn resolve_gives_absolute_paths_inside_root() {
    let (dir, ws) = workspace();
    let root = dir.path();
    mkdir(root, "notes");
    let p = ws.resolve("notes/new.md").unwrap();
    assert!(p.starts_with(ws.root()));
    assert!(p.ends_with("new.md"));
    assert_eq!(ws.resolve("").unwrap(), ws.root());
    assert!(matches!(ws.resolve("nope/new.md"), Err(FsError::NotFound(_))));
}

#[test]
fn open_errors() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "f.md");
    assert!(matches!(
        app_core::Workspace::open(abs(dir.path(), "f.md")),
        Err(FsError::NotADirectory(_))
    ));
    assert!(matches!(
        app_core::Workspace::open(abs(dir.path(), "missing")),
        Err(FsError::NotFound(_))
    ));
}
