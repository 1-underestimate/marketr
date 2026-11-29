mod common;

use std::fs;
use std::path::Path;

use app_core::{FsError, LineEnding, RelPath, TextFile};
use common::*;

fn rel(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

fn write_bytes(root: &Path, path: &str, bytes: &[u8]) {
    let p = abs(root, path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn bytes(root: &Path, path: &str) -> Vec<u8> {
    fs::read(abs(root, path)).unwrap()
}

/// Names in a folder (to spot leftover temporary files).
fn listing(root: &Path, dir: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(abs(root, dir))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn round_trips_keep_the_bytes() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let cases: [(&str, &[u8]); 6] = [
        ("lf.md", b"one\ntwo\n"),
        ("crlf.md", b"one\r\ntwo\r\n"),
        ("bom.md", b"\xEF\xBB\xBFone\r\ntwo"),
        ("empty.md", b""),
        ("jp.md", "日本語のメモ\r\n二行目\r\n".as_bytes()),
        ("emoji.md", "🎉 party\n".as_bytes()),
    ];
    for (name, content) in cases {
        write_bytes(root, name, content);
        let file = ws.read_text(&rel(name)).unwrap();
        assert!(!file.text.contains('\r'), "{name}");
        let stamp = ws.write_text(&rel(name), &file, Some(&file.stamp)).unwrap();
        assert_eq!(bytes(root, name), content, "{name}");
        assert!(stamp.same_content(&file.stamp), "{name}");
        assert_eq!(stamp.size(), content.len() as u64);
    }
    let crlf = ws.read_text(&rel("crlf.md")).unwrap();
    assert_eq!(
        (crlf.text.as_str(), crlf.line_ending, crlf.bom),
        ("one\ntwo\n", LineEnding::CrLf, false)
    );
    let bom = ws.read_text(&rel("bom.md")).unwrap();
    assert!(bom.bom);
    assert_eq!(
        listing(root, ""),
        [
            "bom.md", "crlf.md", "emoji.md", "empty.md", "jp.md", "lf.md"
        ]
    );
}

#[test]
fn edits_are_written_with_the_files_line_ending() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write_bytes(root, "n.md", b"\xEF\xBB\xBFa\r\nb\r\n");
    let mut file = ws.read_text(&rel("n.md")).unwrap();
    file.text.push_str("日本語\n");
    let stamp = ws
        .write_text(&rel("n.md"), &file, Some(&file.stamp))
        .unwrap();
    assert_eq!(
        bytes(root, "n.md"),
        "\u{feff}a\r\nb\r\n日本語\r\n".as_bytes()
    );
    // The returned stamp is the new expected one.
    file.text.push_str("more\n");
    ws.write_text(&rel("n.md"), &file, Some(&stamp)).unwrap();
    assert_eq!(
        ws.stamp(&rel("n.md")).unwrap().unwrap().size(),
        bytes(root, "n.md").len() as u64
    );
}

#[test]
fn outside_changes_are_never_overwritten() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write_bytes(root, "notes/a.md", b"original");
    let mut file = ws.read_text(&rel("notes/a.md")).unwrap();
    file.text = "mine".into();

    // Changed on disk (same length, so only the hash tells).
    write_bytes(root, "notes/a.md", b"ORIGINAL");
    let err = ws.write_text(&rel("notes/a.md"), &file, Some(&file.stamp));
    assert!(
        matches!(err, Err(FsError::Conflict(ref p)) if p == "notes/a.md"),
        "{err:?}"
    );
    assert_eq!(bytes(root, "notes/a.md"), b"ORIGINAL");
    assert_eq!(listing(root, "notes"), ["a.md"]);

    // Deleted.
    fs::remove_file(abs(root, "notes/a.md")).unwrap();
    let err = ws.write_text(&rel("notes/a.md"), &file, Some(&file.stamp));
    assert!(matches!(err, Err(FsError::Conflict(_))), "{err:?}");
    assert_eq!(listing(root, "notes"), Vec::<String>::new());

    // Replaced by a folder.
    mkdir(root, "notes/a.md");
    let err = ws.write_text(&rel("notes/a.md"), &file, Some(&file.stamp));
    assert!(matches!(err, Err(FsError::Conflict(_))), "{err:?}");
    let err = ws.write_text(&rel("notes/a.md"), &file, None);
    assert!(
        matches!(err, Err(FsError::InvalidOperation { .. })),
        "{err:?}"
    );
    assert_eq!(listing(root, "notes"), ["a.md"]);

    // Its folder is gone.
    fs::remove_dir_all(abs(root, "notes")).unwrap();
    let err = ws.write_text(&rel("notes/a.md"), &file, Some(&file.stamp));
    assert!(matches!(err, Err(FsError::Conflict(_))), "{err:?}");
    let err = ws.write_text(&rel("notes/a.md"), &file, None);
    assert!(matches!(err, Err(FsError::NotFound(_))), "{err:?}");
    assert_eq!(listing(root, ""), Vec::<String>::new());
}

#[test]
fn touching_without_changing_is_not_a_conflict() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write_bytes(root, "a.md", b"same");
    let mut file = ws.read_text(&rel("a.md")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    write_bytes(root, "a.md", b"same");
    file.text = "new".into();
    ws.write_text(&rel("a.md"), &file, Some(&file.stamp))
        .unwrap();
    assert_eq!(bytes(root, "a.md"), b"new");
}

#[test]
fn creating_and_overwriting() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let file = TextFile::new("新しいメモ\n");
    let stamp = ws.write_text(&rel("新規.md"), &file, None).unwrap();
    assert_eq!(bytes(root, "新規.md"), "新しいメモ\n".as_bytes());
    assert_eq!(
        ws.stamp(&rel("新規.md"))
            .unwrap()
            .map(|s| s.same_content(&stamp)),
        Some(true)
    );
    // Overwrite without a check.
    ws.write_text(&rel("新規.md"), &TextFile::new("replaced"), None)
        .unwrap();
    assert_eq!(bytes(root, "新規.md"), b"replaced");
    // Expecting a file that is not there is a conflict.
    let err = ws.write_text(&rel("ghost.md"), &file, Some(&stamp));
    assert!(matches!(err, Err(FsError::Conflict(_))), "{err:?}");
    // A 0-byte file.
    ws.write_text(&rel("zero.md"), &TextFile::new(""), None)
        .unwrap();
    assert_eq!(bytes(root, "zero.md"), b"");
    let zero = ws.read_text(&rel("zero.md")).unwrap();
    assert_eq!((zero.text.as_str(), zero.stamp.size()), ("", 0));
    // New names are validated.
    let err = ws.write_text(&rel("bad."), &file, None);
    assert!(matches!(err, Err(FsError::InvalidName { .. })), "{err:?}");
    assert_eq!(listing(root, ""), ["zero.md", "新規.md"]);
}

#[test]
fn stamps_notice_outside_changes() {
    let (dir, ws) = workspace();
    let root = dir.path();
    assert_eq!(ws.stamp(&rel("missing.md")).unwrap(), None);
    assert_eq!(ws.stamp(&rel("no/such/dir.md")).unwrap(), None);
    write_bytes(root, "a.md", b"v1");
    let file = ws.read_text(&rel("a.md")).unwrap();
    let now = ws.stamp(&rel("a.md")).unwrap().unwrap();
    assert!(now.same_content(&file.stamp));
    write_bytes(root, "a.md", b"v2");
    assert!(
        !ws.stamp(&rel("a.md"))
            .unwrap()
            .unwrap()
            .same_content(&file.stamp)
    );
    mkdir(root, "folder");
    assert!(matches!(
        ws.stamp(&rel("folder")),
        Err(FsError::InvalidOperation { .. })
    ));
}

#[test]
fn refusals() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let file = TextFile::new("x");
    // Not UTF-8 (Shift_JIS and UTF-16): reading is refused, so saving can
    // not destroy the text.
    write_bytes(root, "sjis.txt", b"\x82\xa0\x82\xa2");
    write_bytes(root, "utf16.txt", b"\xFF\xFEa\x00");
    for name in ["sjis.txt", "utf16.txt"] {
        let err = ws.read_text(&rel(name));
        assert!(
            matches!(err, Err(FsError::InvalidOperation { .. })),
            "{err:?}"
        );
    }
    assert!(matches!(
        ws.read_text(&rel("missing.md")),
        Err(FsError::NotFound(_))
    ));
    mkdir(root, "dir");
    assert!(matches!(
        ws.read_text(&rel("dir")),
        Err(FsError::InvalidOperation { .. })
    ));
    assert!(matches!(
        ws.read_text(&RelPath::root()),
        Err(FsError::InvalidOperation { .. })
    ));
    // `.git` is off limits.
    mkdir(root, ".git");
    let err = ws.write_text(&rel(".git/config"), &file, None);
    assert!(
        matches!(err, Err(FsError::InvalidOperation { .. })),
        "{err:?}"
    );
    assert!(!exists(root, ".git/config"));
    // Escapes are refused before anything is touched.
    assert!(matches!(
        RelPath::new("../outside.md"),
        Err(FsError::OutsideRoot(_))
    ));
    assert_eq!(listing(root, ""), [".git", "dir", "sjis.txt", "utf16.txt"]);
}

#[test]
fn links_are_refused_and_outside_folders_unreachable() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("victim.md"), "keep me").unwrap();
    let file = TextFile::new("overwritten");
    if try_dir_link(outside.path(), &abs(root, "linked")) {
        for path in ["linked/victim.md", "linked/new.md"] {
            let err = ws.write_text(&rel(path), &file, None);
            assert!(
                matches!(err, Err(FsError::OutsideRoot(_))),
                "{path}: {err:?}"
            );
            assert!(matches!(
                ws.read_text(&rel(path)),
                Err(FsError::OutsideRoot(_))
            ));
        }
        assert_eq!(
            fs::read_to_string(outside.path().join("victim.md")).unwrap(),
            "keep me"
        );
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    } else {
        eprintln!("skipped: no directory links on this system");
    }
    write_bytes(root, "real.md", b"real");
    if try_file_link(&abs(root, "real.md"), &abs(root, "alias.md")) {
        let err = ws.write_text(&rel("alias.md"), &file, None);
        assert!(
            matches!(err, Err(FsError::InvalidOperation { .. })),
            "{err:?}"
        );
        assert!(matches!(
            ws.read_text(&rel("alias.md")),
            Err(FsError::InvalidOperation { .. })
        ));
        assert_eq!(bytes(root, "real.md"), b"real");
    } else {
        eprintln!("skipped: no file symlinks on this system");
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn saving_keeps_the_name_as_stored() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write_bytes(root, "Note.md", b"a");
    let file = ws.read_text(&rel("note.md")).unwrap();
    ws.write_text(
        &rel("NOTE.md"),
        &TextFile {
            text: "b".into(),
            ..file.clone()
        },
        Some(&file.stamp),
    )
    .unwrap();
    assert_eq!(listing(root, ""), ["Note.md"]);
    assert_eq!(bytes(root, "Note.md"), b"b");
}

#[cfg(unix)]
#[test]
fn saving_keeps_unix_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, ws) = workspace();
    let root = dir.path();
    write_bytes(root, "script.md", b"a");
    fs::set_permissions(abs(root, "script.md"), fs::Permissions::from_mode(0o600)).unwrap();
    let file = ws.read_text(&rel("script.md")).unwrap();
    ws.write_text(&rel("script.md"), &file, Some(&file.stamp))
        .unwrap();
    let mode = fs::metadata(abs(root, "script.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// A read-only target can not be replaced: the save fails, the file and
/// the folder stay as they were.
#[test]
fn failed_saves_leave_no_temporary_file() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write_bytes(root, "ro.md", b"locked");
    let path = abs(root, "ro.md");
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms.clone()).unwrap();
    let result = ws.write_text(&rel("ro.md"), &TextFile::new("new"), None);
    // On Unix a read-only file can still be replaced (the folder is
    // writable); on Windows the replace is refused.
    if cfg!(windows) {
        assert!(result.is_err(), "{result:?}");
        assert_eq!(bytes(root, "ro.md"), b"locked");
    }
    assert_eq!(listing(root, ""), ["ro.md"]);
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&path, perms).unwrap();
}
