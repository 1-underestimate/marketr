use super::*;

fn strings(tags: &[&str]) -> Vec<String> {
    tags.iter().map(|t| t.to_string()).collect()
}

/// A clip note with `tags_lines` (each with its line break) after `title`.
fn note(tags_lines: &str) -> String {
    format!(
        "---\ntype: clip\nurl: \"https://example.com/a\"\ntitle: \"A page\"\n{tags_lines}clipped: 2026-12-04T10:00:00+09:00\nmood: \"calm\" # kept\n---\n\n# A page\n\n> chosen\n\n[A page](https://example.com/a)\n"
    )
}

/// What changes between two texts: the lines of `after` not in `before`
/// and the other way round, in order.
fn changed(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let b: Vec<&str> = before.split_inclusive('\n').collect();
    let a: Vec<&str> = after.split_inclusive('\n').collect();
    let gone = b.iter().filter(|l| !a.contains(l)).map(|l| l.to_string()).collect();
    let new = a.iter().filter(|l| !b.contains(l)).map(|l| l.to_string()).collect();
    (gone, new)
}

#[test]
fn every_form_obsidian_reads_is_read() {
    let cases: [(&str, &[&str]); 10] = [
        ("", &[]),
        ("tags: [idea, competitor]\n", &["idea", "competitor"]),
        ("tags: []\n", &[]),
        ("tags: [\"idea\", 'competitor']\n", &["idea", "competitor"]),
        ("tags:\n  - idea\n  - competitor\n", &["idea", "competitor"]),
        ("tags:\n- idea\n- \"competitor\"\n", &["idea", "competitor"]),
        ("tags: idea\n", &["idea"]),
        ("tags: idea, competitor\n", &["idea", "competitor"]),
        ("tags:\n", &[]),
        ("tags: [日本語, a/b, x-1, idea, idea]\n", &["日本語", "a/b", "x-1", "idea"]),
    ];
    for (lines, tags) in cases {
        assert_eq!(read_tags(&note(lines)), Ok(strings(tags)), "{lines:?}");
    }
    // A comment after the value is not part of it.
    assert_eq!(read_tags(&note("tags: [idea] # mine\n")), Ok(strings(&["idea"])));
}

#[test]
fn labels_are_written_in_the_form_the_note_had_and_nothing_else_changes() {
    let cases: [(&str, &[&str], &str); 8] = [
        // No key: a list on one line at the end of the frontmatter.
        ("", &["idea", "competitor"], "tags: [idea, competitor]\n"),
        ("tags: [idea]\n", &["idea", "competitor"], "tags: [idea, competitor]\n"),
        ("tags:\n  - idea\n", &["idea", "competitor"], "tags:\n  - idea\n  - competitor\n"),
        ("tags:\n- idea\n", &["idea", "x"], "tags:\n- idea\n- x\n"),
        ("tags: idea\n", &["competitor"], "tags: competitor\n"),
        ("tags: idea\n", &["idea", "competitor"], "tags: idea, competitor\n"),
        ("tags:\n  - idea\n", &[], "tags: []\n"),
        ("tags:\n", &["idea"], "tags:\n  - idea\n"),
    ];
    for (lines, tags, written) in cases {
        let before = note(lines);
        let after = set_tags(&before, &strings(tags)).unwrap();
        assert_eq!(read_tags(&after), Ok(strings(tags)), "{lines:?}");
        if lines.is_empty() {
            // Added as the last line of the frontmatter.
            assert_eq!(after, before.replace("mood: \"calm\" # kept\n", &format!("mood: \"calm\" # kept\n{written}")));
        } else {
            assert_eq!(after, before.replace(lines, written), "{lines:?}");
        }
        let (gone, new) = changed(&before, &after);
        assert!(gone.iter().chain(&new).all(|line| line.starts_with("tags") || line.starts_with(' ') || line.starts_with('-')), "{gone:?} {new:?}");
    }
    // No change: the same text.
    let same = note("tags: [idea]\n");
    assert_eq!(set_tags(&same, &strings(&["idea"])).unwrap(), same);
    assert_eq!(set_tags(&note(""), &[]).unwrap(), note(""));
}

#[test]
fn line_breaks_and_a_bom_are_kept() {
    let crlf = format!("\u{feff}{}", note("tags: [idea]\n").replace('\n', "\r\n"));
    let after = set_tags(&crlf, &strings(&["idea", "b"])).unwrap();
    assert_eq!(after, crlf.replace("tags: [idea]\r\n", "tags: [idea, b]\r\n"));
    let block = note("tags:\n    - idea\n").replace('\n', "\r\n");
    let after = set_tags(&block, &strings(&["b"])).unwrap();
    assert_eq!(after, block.replace("tags:\r\n    - idea\r\n", "tags:\r\n    - b\r\n"));
    let absent = note("").replace('\n', "\r\n");
    let after = set_tags(&absent, &strings(&["b"])).unwrap();
    assert!(after.contains("# kept\r\ntags: [b]\r\n---\r\n"), "{after:?}");
}

#[test]
fn a_frontmatter_that_cannot_be_read_is_never_written() {
    let unreadable = [
        "---\ntype: clip\ntags: [idea]\n".to_owned(),
        "no frontmatter at all\n".to_owned(),
        note("tags: [idea]\ntags: [other]\n"),
        note("tags: [idea\n"),
        note("tags: [a, [b]]\n"),
        note("tags: {a: b}\n"),
        note("tags: &anchor [a]\n"),
        note("tags: |\n  a\n"),
        note("tags: [two words]\n"),
        note("tags: \"open\n"),
        note("tags:\n  - a\n    - b\n"),
        note("tags: #a #b\n"),
        // ` #` starts a comment, also inside a list.
        note("tags: [idea, #ad]\n"),
        note("tags: [2024]\n"),
    ];
    for text in &unreadable {
        assert!(read_tags(text).is_err(), "{text:?}");
        assert!(set_tags(text, &strings(&["x"])).is_err(), "{text:?}");
    }
    // A label that is not one is not written.
    assert!(set_tags(&note(""), &strings(&["two words"])).is_err());
}

#[test]
fn a_typed_label_is_made_one_or_refused() {
    assert_eq!(clean_label("  #Idea "), Ok("Idea".to_owned()));
    assert_eq!(clean_label("big idea"), Ok("big-idea".to_owned()));
    assert_eq!(clean_label("競合/調査"), Ok("競合/調査".to_owned()));
    for bad in ["", "  ", "#", "2024", "a,b", "a[b]", "a:b", &"x".repeat(61)] {
        assert!(clean_label(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn labels_are_set_on_disk_only_over_what_was_read() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("clips")).unwrap();
    let path = dir.path().join("clips/a.md");
    let before = note("tags:\n  - idea\n").replace('\n', "\r\n");
    std::fs::write(&path, &before).unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let rel = RelPath::new("clips/a.md").unwrap();
    let written = ws.set_clip_tags(&rel, |now| {
        let mut tags = now.to_vec();
        tags.push("competitor".into());
        tags
    });
    assert_eq!(written.unwrap(), strings(&["idea", "competitor"]));
    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(after, before.replace("  - idea\r\n", "  - idea\r\n  - competitor\r\n"));
    // A note that can not be read is left as it is.
    let bad = note("tags: {a: b}\n");
    std::fs::write(&path, &bad).unwrap();
    assert!(ws.set_clip_tags(&rel, |_| strings(&["x"])).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
}
