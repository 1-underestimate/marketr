mod common;

use std::fs;

use app_core::{FsError, NameError};
use common::*;

fn outside_root(r: Result<impl std::fmt::Debug, FsError>) {
    match r {
        Err(FsError::OutsideRoot(_)) => {}
        other => panic!("expected OutsideRoot, got {other:?}"),
    }
}

#[test]
fn dot_dot_and_absolute_paths_are_rejected_everywhere() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a.md");
    mkdir(root, "d");
    let parent_abs = root.parent().unwrap().to_string_lossy().into_owned();
    let root_abs = root.to_string_lossy().into_owned();

    let mut bad = vec![
        "..".to_owned(),
        "../x".to_owned(),
        "d/../..".to_owned(),
        "d/../../etc".to_owned(),
        "/".to_owned(),
        "/etc".to_owned(),
        parent_abs.clone(),
        root_abs.clone(),
    ];
    if cfg!(windows) {
        bad.extend(
            [
                "C:\\",
                "C:",
                "C:..",
                "\\\\?\\C:\\",
                "\\\\localhost\\c$",
                "d\\..\\..",
                "a.md:hidden",
            ]
            .map(String::from),
        );
    }
    for p in &bad {
        outside_root(ws.list_dir(p));
        outside_root(ws.resolve(p));
        outside_root(ws.entry(p));
        outside_root(ws.create_file(p, "x.md"));
        outside_root(ws.create_dir(p, "x"));
        outside_root(ws.rename(p, "x.md"));
        outside_root(ws.move_to("a.md", p));
        outside_root(ws.move_to(p, "d"));
        outside_root(ws.duplicate(p));
        outside_root(ws.trash([p.as_str()]));
    }
    // Nothing moved or appeared.
    assert_eq!(names(&ws.list_dir("").unwrap()), vec!["d", "a.md"]);
    assert!(ws.list_dir("d").unwrap().is_empty());
}

#[test]
fn names_with_separators_can_not_escape() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, "a.md");
    for name in ["../x.md", "..", "sub/x.md", "..\\x.md"] {
        assert!(matches!(
            ws.create_file("", name),
            Err(FsError::InvalidName { .. })
        ));
        assert!(matches!(
            ws.rename("a.md", name),
            Err(FsError::InvalidName { .. })
        ));
    }
    assert!(matches!(
        ws.create_dir("", "../evil"),
        Err(FsError::InvalidName {
            reason: NameError::Separator,
            ..
        })
    ));
    assert!(exists(root, "a.md"));
}

#[test]
fn links_pointing_outside_are_not_followed_by_operations() {
    let (dir, ws) = workspace();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "private.txt", "keep me");
    let root = dir.path();
    touch(root, "a.md");
    if !try_dir_link(outside.path(), &abs(root, "out")) {
        eprintln!("skipping: the OS does not allow directory links here");
        return;
    }
    outside_root(ws.create_file("out", "planted.md"));
    outside_root(ws.create_dir("out", "planted"));
    outside_root(ws.move_to("a.md", "out"));
    outside_root(ws.rename("out/private.txt", "renamed.txt"));
    outside_root(ws.duplicate("out/private.txt"));
    outside_root(ws.trash(["out/private.txt"]));
    outside_root(ws.entry("out/private.txt"));

    let names: Vec<_> = fs::read_dir(outside.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, vec!["private.txt"]);
    assert_eq!(read(outside.path(), "private.txt"), "keep me");
    assert!(exists(root, "a.md"));
}

#[test]
fn root_and_git_are_protected() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, ".git/HEAD");
    touch(root, "a.md");
    let invalid = |r: Result<_, FsError>| {
        assert!(
            matches!(r, Err(FsError::InvalidOperation { .. })),
            "expected InvalidOperation"
        );
    };
    // The root itself.
    invalid(ws.rename("", "x").map(|_| ()));
    invalid(ws.rename(".", "x").map(|_| ()));
    invalid(ws.move_to("", "a").map(|_| ()));
    invalid(ws.duplicate("").map(|_| ()));
    invalid(ws.trash([""]).map(|_| ()));
    invalid(ws.entry("").map(|_| ()));
    // .git (any case on Windows/macOS).
    invalid(ws.create_file(".git", "x").map(|_| ()));
    invalid(ws.create_file("", ".git").map(|_| ()));
    invalid(ws.create_dir("", ".git").map(|_| ()));
    invalid(ws.rename(".git", "git").map(|_| ()));
    invalid(ws.rename("a.md", ".git").map(|_| ()));
    invalid(ws.move_to("a.md", ".git").map(|_| ()));
    invalid(ws.move_to(".git/HEAD", "").map(|_| ()));
    invalid(ws.duplicate(".git").map(|_| ()));
    invalid(ws.trash([".git"]).map(|_| ()));
    invalid(ws.trash([".git/HEAD"]).map(|_| ()));
    if cfg!(windows) {
        invalid(ws.trash([".GIT"]).map(|_| ()));
    }
    assert!(exists(root, ".git/HEAD"));
}
