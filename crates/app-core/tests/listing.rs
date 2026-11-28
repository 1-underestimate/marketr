mod common;

use std::fs;

use app_core::{EntryKind, FsError};
use common::*;

#[test]
fn sorts_dirs_first_then_natural_case_insensitive() {
    let (dir, ws) = workspace();
    let root = dir.path();
    for f in ["file10.md", "file2.md", "File1.md", "b.md", "A.md", "_x.md"] {
        touch(root, f);
    }
    for d in ["zdir", "Adir", "10 dir", "9 dir"] {
        mkdir(root, d);
    }
    let entries = ws.list_dir("").unwrap();
    assert_eq!(
        names(&entries),
        vec![
            "9 dir", "10 dir", "Adir", "zdir", "_x.md", "A.md", "b.md", "File1.md", "file2.md",
            "file10.md"
        ]
    );
    // Same result on a second call (stable, total order).
    assert_eq!(names(&ws.list_dir("").unwrap()), names(&entries));
}

#[test]
fn reports_kind_size_modified_and_paths() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "notes/hello.md", "hello");
    mkdir(root, "notes/sub");

    let top = ws.list_dir("").unwrap();
    let notes = find(&top, "notes");
    assert_eq!(notes.kind, EntryKind::Dir);
    assert_eq!(notes.path.as_str(), "notes");
    assert_eq!(notes.size, None);
    assert_eq!(notes.modified, None);

    let inner = ws.list_dir("notes").unwrap();
    assert_eq!(names(&inner), vec!["sub", "hello.md"]);
    let hello = find(&inner, "hello.md");
    assert_eq!(hello.kind, EntryKind::File);
    assert_eq!(hello.path.as_str(), "notes/hello.md");
    assert_eq!(hello.size, Some(5));
    assert!(hello.modified.is_some());
    assert!(!hello.is_hidden && !hello.is_ignored);

    // Backslashes and redundant separators are accepted and normalized.
    assert_eq!(ws.list_dir("./notes/").unwrap(), inner);
    #[cfg(windows)]
    assert_eq!(ws.list_dir("notes\\").unwrap(), inner);

    let single = ws.entry("notes/hello.md").unwrap();
    assert_eq!(&single, hello);
}

#[test]
fn never_returns_dot_git_but_keeps_other_dotfiles() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, ".git/HEAD");
    touch(root, ".github/workflows/ci.yml");
    touch(root, ".gitignore");
    touch(root, ".env");
    touch(root, "readme.md");

    let entries = ws.list_dir("").unwrap();
    assert_eq!(names(&entries), vec![".github", ".env", ".gitignore", "readme.md"]);
    assert!(find(&entries, ".github").is_hidden);
    assert!(find(&entries, ".env").is_hidden);
    assert!(!find(&entries, "readme.md").is_hidden);

    assert!(matches!(
        ws.list_dir(".git"),
        Err(FsError::InvalidOperation { .. })
    ));
}

#[cfg(windows)]
#[test]
fn windows_hidden_attribute_marks_hidden() {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};

    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "secret.txt");
    mkdir(root, "Hidden Folder");
    for name in ["secret.txt", "Hidden Folder"] {
        let wide: Vec<u16> = abs(root, name)
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: NUL-terminated path buffer.
        assert_ne!(unsafe { SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_HIDDEN) }, 0);
    }
    touch(root, "visible.txt");
    let entries = ws.list_dir("").unwrap();
    assert!(find(&entries, "secret.txt").is_hidden);
    assert!(find(&entries, "Hidden Folder").is_hidden);
    assert!(!find(&entries, "visible.txt").is_hidden);
}

#[test]
fn root_gitignore_patterns_and_negation() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(
        root,
        ".gitignore",
        "*.log\n!keep.log\nbuild/\n/anchored.txt\ndocs/*.tmp\n# comment\n",
    );
    for f in [
        "a.log",
        "keep.log",
        "anchored.txt",
        "plain.md",
        "build/out.bin",
        "build/keep.log",
        "docs/x.tmp",
        "docs/x.md",
        "sub/anchored.txt",
        "sub/deep/x.log",
        "sub/build/inner/y.txt",
    ] {
        touch(root, f);
    }

    let top = ws.list_dir("").unwrap();
    assert!(find(&top, "a.log").is_ignored);
    assert!(!find(&top, "keep.log").is_ignored, "negated");
    assert!(find(&top, "anchored.txt").is_ignored);
    assert!(!find(&top, "plain.md").is_ignored);
    assert!(find(&top, "build").is_ignored, "dir-only pattern");
    assert!(!find(&top, ".gitignore").is_ignored);

    // A root rule affects subdirectories.
    let docs = ws.list_dir("docs").unwrap();
    assert!(find(&docs, "x.tmp").is_ignored);
    assert!(!find(&docs, "x.md").is_ignored);
    let sub = ws.list_dir("sub").unwrap();
    assert!(!find(&sub, "anchored.txt").is_ignored, "anchored to root only");
    assert!(find(&sub, "build").is_ignored, "unanchored dir pattern");
    assert!(find(&ws.list_dir("sub/deep").unwrap(), "x.log").is_ignored);

    // Inside an ignored folder everything is ignored; a negation can not
    // re-include it (git semantics).
    let build = ws.list_dir("build").unwrap();
    assert!(build.iter().all(|e| e.is_ignored), "{build:?}");
    let inner = ws.list_dir("sub/build/inner").unwrap();
    assert!(inner.iter().all(|e| e.is_ignored));
}

#[test]
fn nested_gitignore_overrides_parent() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n");
    write(root, "sub/.gitignore", "!important.log\n*.md\n");
    for f in ["n.md", "sub/important.log", "sub/other.log", "sub/n.md", "sub/x/y.md"] {
        touch(root, f);
    }
    assert!(!find(&ws.list_dir("").unwrap(), "n.md").is_ignored);
    let sub = ws.list_dir("sub").unwrap();
    assert!(!find(&sub, "important.log").is_ignored, "deeper negation wins");
    assert!(find(&sub, "other.log").is_ignored, "parent rule still applies");
    assert!(find(&sub, "n.md").is_ignored, "nested rule");
    assert!(find(&ws.list_dir("sub/x").unwrap(), "y.md").is_ignored);
}

#[test]
fn dot_ignore_and_info_exclude() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n!keep.log\n");
    write(root, ".ignore", "keep.log\nrender/\n");
    write(root, ".git/info/exclude", "secret.txt\n");
    for f in ["keep.log", "secret.txt", "render/a.mp4", "ok.md"] {
        touch(root, f);
    }
    let top = ws.list_dir("").unwrap();
    assert!(find(&top, "keep.log").is_ignored, ".ignore beats .gitignore");
    assert!(find(&top, "render").is_ignored);
    assert!(find(&top, "secret.txt").is_ignored, "info/exclude");
    assert!(!find(&top, "ok.md").is_ignored);
}

#[test]
fn nested_repository_starts_fresh_rules() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n");
    mkdir(root, "vendor/lib/.git");
    write(root, "vendor/lib/.gitignore", "*.tmp\n");
    for f in ["vendor/a.log", "vendor/lib/b.log", "vendor/lib/c.tmp"] {
        touch(root, f);
    }
    assert!(find(&ws.list_dir("vendor").unwrap(), "a.log").is_ignored);
    let lib = ws.list_dir("vendor/lib").unwrap();
    assert!(!find(&lib, "b.log").is_ignored, "outer rules stop at a repo root");
    assert!(find(&lib, "c.tmp").is_ignored);
    assert_eq!(names(&lib), vec![".gitignore", "b.log", "c.tmp"]);
}

#[test]
fn rule_changes_are_picked_up() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a.md");
    touch(root, "b.md");
    assert!(ws.list_dir("").unwrap().iter().all(|e| !e.is_ignored));
    write(root, ".gitignore", "b.md\n");
    let top = ws.list_dir("").unwrap();
    assert!(find(&top, "b.md").is_ignored);
    write(root, ".gitignore", "a.md\n# now a\n");
    let top = ws.list_dir("").unwrap();
    assert!(find(&top, "a.md").is_ignored);
    assert!(!find(&top, "b.md").is_ignored);
    fs::remove_file(abs(root, ".gitignore")).unwrap();
    assert!(ws.list_dir("").unwrap().iter().all(|e| !e.is_ignored));
}

#[test]
fn list_errors() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "file.md");
    assert!(matches!(ws.list_dir("missing"), Err(FsError::NotFound(p)) if p == "missing"));
    assert!(matches!(
        ws.list_dir("file.md"),
        Err(FsError::NotADirectory(_))
    ));
    assert!(matches!(ws.list_dir("missing/deeper"), Err(FsError::NotFound(_))));
}

#[test]
fn symlinks_are_reported_and_not_followed_out_of_root() {
    let (dir, ws) = workspace();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "private.txt", "outside");
    let root = dir.path();
    write(root, "real/inside.md", "x");

    if !try_dir_link(outside.path(), &abs(root, "out-link")) {
        eprintln!("skipping: the OS does not allow directory links here");
        return;
    }
    let top = ws.list_dir("").unwrap();
    let link = find(&top, "out-link");
    assert_eq!(link.kind, EntryKind::Symlink);
    assert_eq!(link.size, None);
    // Symlinks sort with files, after folders.
    assert_eq!(names(&top), vec!["real", "out-link"]);

    assert!(matches!(ws.list_dir("out-link"), Err(FsError::OutsideRoot(_))));
    assert!(matches!(ws.resolve("out-link/private.txt"), Err(FsError::OutsideRoot(_))));

    // A link that stays inside the root can be listed through.
    assert!(try_dir_link(&abs(root, "real"), &abs(root, "in-link")));
    let through = ws.list_dir("in-link").unwrap();
    assert_eq!(names(&through), vec!["inside.md"]);
    assert_eq!(through[0].path.as_str(), "in-link/inside.md");

    // File symlinks need privileges on Windows; check them when allowed.
    if try_file_link(&abs(outside.path(), "private.txt"), &abs(root, "file-link")) {
        let top = ws.list_dir("").unwrap();
        let f = find(&top, "file-link");
        assert_eq!(f.kind, EntryKind::Symlink);
        assert_eq!(f.size, None);
    } else {
        eprintln!("note: file symlinks not allowed; skipped that part");
    }
}
