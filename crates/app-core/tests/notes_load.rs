mod common;

use std::fs;

use app_core::{FsError, LoadControl, RelPath, Resolved, load_vault, load_vault_with};
use common::*;

fn rel(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

#[test]
fn loads_notes_and_files() {
    let (dir, _ws) = workspace();
    let root = dir.path();
    write(
        root,
        "index.md",
        "# Home\nSee [[Projects/plan]] and ![[diagram.png]] #home\n",
    );
    write(
        root,
        "Projects/plan.md",
        "---\naliases: [計画]\n---\nback to [[index]]\n",
    );
    write(root, "Projects/メモ.markdown", "日本語 [[計画]]\n");
    write(root, "diagram.png", "not really a png");
    write(root, "ignored-by-git.md", "still a note");
    write(root, ".gitignore", "ignored-by-git.md\n");
    write(root, ".hidden.md", "dotfiles are skipped");
    write(root, ".obsidian/workspace.json", "{}");
    write(root, ".trash/old.md", "deleted");
    write(root, ".git/HEAD", "ref");
    write(root, "node_modules/pkg/readme.md", "dependency");
    write(
        root,
        "build/target/CACHEDIR.TAG",
        "Signature: 8a477f597d28d172789f06886806bc55",
    );
    write(root, "build/target/debug/out.md", "build output");
    write(
        root,
        "target/personas.md",
        "a folder called target is user content",
    );
    write_bytes(root, "crlf.md", b"\xEF\xBB\xBFline one\r\n[[index]]\r\n");
    write_bytes(root, "broken.md", b"bad \xFF bytes [[index]]");

    let control = LoadControl::new();
    let vault = load_vault_with(root, &control).unwrap();
    let notes: Vec<&str> = vault.notes().map(|n| n.path.as_str()).collect();
    assert_eq!(
        notes,
        [
            "broken.md",
            "crlf.md",
            "ignored-by-git.md",
            "index.md",
            "Projects/plan.md",
            "Projects/メモ.markdown",
            "target/personas.md",
        ]
    );
    let files: Vec<&str> = vault.files().map(RelPath::as_str).collect();
    assert_eq!(files, ["diagram.png"]);
    assert_eq!(control.files(), 8);

    let index = vault.note(&rel("index.md")).unwrap();
    assert_eq!(index.title, "Home");
    assert!(index.modified.is_some());
    let out: Vec<Resolved> = vault
        .outgoing(&rel("index.md"))
        .into_iter()
        .map(|l| l.resolved)
        .collect();
    assert_eq!(
        out,
        [
            Resolved::Note(rel("Projects/plan.md")),
            Resolved::File(rel("diagram.png"))
        ]
    );
    let back: Vec<String> = vault
        .backlinks(&rel("index.md"))
        .into_iter()
        .map(|b| b.from.to_string())
        .collect();
    assert_eq!(back, ["broken.md", "crlf.md", "Projects/plan.md"]);
    // Aliases do not resolve links.
    assert_eq!(vault.unresolved()[0].0, "計画");
    // BOM dropped, CRLF turned into LF, invalid bytes replaced.
    assert_eq!(
        vault.note(&rel("crlf.md")).unwrap().text,
        "line one\n[[index]]\n"
    );
    assert!(
        vault
            .note(&rel("broken.md"))
            .unwrap()
            .text
            .contains('\u{FFFD}')
    );
    assert_eq!(vault.tags(), [("home".to_owned(), 1)]);
}

fn write_bytes(root: &std::path::Path, path: &str, bytes: &[u8]) {
    let p = abs(root, path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

#[test]
fn large_notes_are_indexed_by_name_only() {
    let (dir, _ws) = workspace();
    let root = dir.path();
    let big = format!("[[x]] {}", "y".repeat(app_core::notes::MAX_NOTE_TEXT));
    write(root, "big.md", &big);
    let vault = load_vault(root).unwrap();
    let note = vault.note(&rel("big.md")).unwrap();
    assert!(note.text_skipped && note.text.is_empty());
    assert_eq!(note.title, "big");
    assert!(vault.unresolved().is_empty());
}

#[test]
fn links_are_not_followed() {
    let (dir, _ws) = workspace();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("outside.md"), "[[x]]").unwrap();
    write(root, "inside.md", "");
    if !try_dir_link(outside.path(), &abs(root, "linked")) {
        eprintln!("skipped: no directory links on this system");
        return;
    }
    let vault = load_vault(root).unwrap();
    let notes: Vec<&str> = vault.notes().map(|n| n.path.as_str()).collect();
    assert_eq!(notes, ["inside.md"]);
    assert_eq!(vault.file_count(), 0);
}

#[test]
fn bad_roots_and_cancellation() {
    let (dir, _ws) = workspace();
    let root = dir.path();
    write(root, "a.md", "");
    assert!(matches!(
        load_vault(&root.join("missing")),
        Err(FsError::NotFound(_))
    ));
    assert!(matches!(
        load_vault(&root.join("a.md")),
        Err(FsError::NotADirectory(_))
    ));
    let control = LoadControl::new();
    control.cancel();
    match load_vault_with(root, &control) {
        Err(FsError::Io { source, .. }) => {
            assert_eq!(source.kind(), std::io::ErrorKind::Interrupted)
        }
        other => panic!("expected a cancelled load, got {other:?}"),
    }
    assert!(load_vault(root).unwrap().note(&rel("a.md")).is_some());
}

/// The loader works on the verbatim root a `Workspace` reports.
#[test]
fn loads_from_a_workspace_root() {
    let (dir, ws) = workspace();
    write(dir.path(), "sub/n.md", "#tag");
    let vault = load_vault(ws.root()).unwrap();
    assert_eq!(vault.notes_with_tag("tag"), [rel("sub/n.md")]);
}
