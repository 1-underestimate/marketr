//! Turning a note's source into what its preview shows, and a clicked link
//! back into what it asks for.
//!
//! The preview is rendered from plain Markdown, which has no wikilinks. So
//! `[[target|alias]]` becomes a Markdown link whose address starts with
//! `note:`; a click on it comes back to the app, which finds the note. The
//! frontmatter block is left out of the preview. Pure, tested without a
//! window.

use app_core::{LinkKind, ParsedNote};

/// Scheme of the links the preview makes from wikilinks.
pub const NOTE_SCHEME: &str = "note:";

/// What a clicked link in a preview asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A note or a file of the folder, as written in the link (a name or a
    /// path), with the heading or block after `#` if any.
    Note {
        target: String,
        fragment: Option<String>,
    },
    /// A web page.
    Web(String),
    /// Nothing the app opens (another scheme, or a heading of this note).
    Nothing,
}

/// The Markdown the preview renders for `source`, whose links and
/// frontmatter `parsed` describes (it must come from the same text).
pub fn preview_markdown(source: &str, parsed: &ParsedNote) -> String {
    let mut out = String::with_capacity(source.len() + 64);
    // The frontmatter is properties, not text of the note.
    let mut at = match &parsed.frontmatter {
        Some(block) if block.start == 0 && source.is_char_boundary(block.end) => {
            let rest = &source[block.end..];
            block.end + (rest.len() - rest.trim_start_matches(['\r', '\n']).len())
        }
        _ => 0,
    };
    let mut links: Vec<_> = parsed
        .links
        .iter()
        .filter(|link| matches!(link.kind, LinkKind::Wiki | LinkKind::WikiEmbed))
        .collect();
    links.sort_by_key(|link| link.range.start);
    for link in links {
        let range = &link.range;
        // Ranges that do not fit the text (a stale parse) are left alone.
        if range.start < at
            || range.end > source.len()
            || !source.is_char_boundary(range.start)
            || !source.is_char_boundary(range.end)
        {
            continue;
        }
        out.push_str(&source[at..range.start]);
        let label = match (&link.alias, link.target.is_empty(), &link.fragment) {
            (Some(alias), _, _) => alias.clone(),
            (None, true, Some(fragment)) => fragment.clone(),
            (None, false, Some(fragment)) => format!("{} > {fragment}", link.target),
            (None, _, None) => link.target.clone(),
        };
        out.push('[');
        out.push_str(&escape_label(&label));
        out.push_str("](");
        out.push_str(NOTE_SCHEME);
        out.push_str(&encode(&link.target));
        if let Some(fragment) = &link.fragment {
            out.push('#');
            out.push_str(&encode(fragment));
        }
        out.push(')');
        at = range.end;
    }
    out.push_str(&source[at..]);
    out
}

/// What the link with the address `url` asks for.
pub fn link_target(url: &str) -> LinkTarget {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return LinkTarget::Web(url.to_string());
    }
    let path = match url.strip_prefix(NOTE_SCHEME) {
        Some(path) => path,
        // Another scheme (mailto:, file:, a drive letter...) is not opened.
        None if has_scheme(url) => return LinkTarget::Nothing,
        // A relative Markdown link: `[text](folder/note.md)`.
        None => url,
    };
    let (target, fragment) = match path.split_once('#') {
        Some((target, fragment)) => (target, Some(fragment)),
        None => (path, None),
    };
    let target = decode(target);
    if target.trim().is_empty() {
        return LinkTarget::Nothing;
    }
    LinkTarget::Note {
        target,
        fragment: fragment.map(decode).filter(|fragment| !fragment.is_empty()),
    }
}

/// Where a task marker (`[ ]` or `[x]`) of the rendered text is in the
/// source. The two texts differ where wikilinks and frontmatter were
/// rewritten, but a rewrite never adds or removes a line after the
/// frontmatter and never touches a marker: so it is the same marker on the
/// same line, counted from the end. `None` when the range is not a marker
/// or the source has no such line.
pub fn source_marker(shown: &str, source: &str, marker: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
    let is_marker = |text: &str| matches!(text, "[ ]" | "[x]" | "[X]");
    if !is_marker(shown.get(marker.clone())?) {
        return None;
    }
    // Which marker of its line it is (a line can hold text like `[ ]`
    // after the real one), and which line from the end.
    let line_start = shown[..marker.start].rfind('\n').map_or(0, |at| at + 1);
    let before = &shown[line_start..marker.start];
    let nth = before.matches("[ ]").count() + before.matches("[x]").count() + before.matches("[X]").count();
    let lines_after = shown[marker.end..].matches('\n').count();

    let mut line_end = source.len();
    for _ in 0..lines_after {
        line_end = source[..line_end].rfind('\n')?;
    }
    let line_start = source[..line_end].rfind('\n').map_or(0, |at| at + 1);
    let line = &source[line_start..line_end];
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = line[at..].find('[') {
        let start = at + open;
        match line.get(start..start + 3) {
            Some(text) if is_marker(text) => {
                found.push(start);
                at = start + 3;
            }
            _ => at = start + 1,
        }
    }
    let start = line_start + *found.get(nth)?;
    Some(start..start + 3)
}

/// Whether `url` starts with a scheme (`name:`), as `mailto:x` and `C:\x` do.
fn has_scheme(url: &str) -> bool {
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Link text with what would end it early escaped.
fn escape_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for c in label.chars() {
        if matches!(c, '\\' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Percent-encodes everything but letters, digits and `-._~/`, so the
/// address has no space, bracket or `#` of its own.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Undoes percent-encoding. What is not a valid escape stays as written;
/// bytes that are not UTF-8 become replacement characters.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |index: usize| bytes.get(index).and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use app_core::parse_note;

    use super::*;

    fn preview(source: &str) -> String {
        preview_markdown(source, &parse_note(source))
    }

    fn note(target: &str, fragment: Option<&str>) -> LinkTarget {
        LinkTarget::Note {
            target: target.to_string(),
            fragment: fragment.map(str::to_string),
        }
    }

    #[test]
    fn wikilinks_become_links_the_app_routes() {
        assert_eq!(preview("See [[hooks]]."), "See [hooks](note:hooks).");
        assert_eq!(
            preview("[[Launch plan|the plan]] and [[notes/Launch plan]]"),
            "[the plan](note:Launch%20plan) and [notes/Launch plan](note:notes/Launch%20plan)"
        );
        assert_eq!(
            preview("[[plan#Next steps]] [[#Top]]"),
            "[plan > Next steps](note:plan#Next%20steps) [Top](note:#Top)"
        );
        // Japanese names survive the trip.
        let japanese = preview("[[企画メモ]]");
        assert_eq!(japanese, "[企画メモ](note:%E4%BC%81%E7%94%BB%E3%83%A1%E3%83%A2)");
        assert_eq!(link_target("note:%E4%BC%81%E7%94%BB%E3%83%A1%E3%83%A2"), note("企画メモ", None));
    }

    #[test]
    fn embeds_become_links_and_other_markdown_is_left_alone() {
        assert_eq!(preview("![[cover.png]]"), "[cover.png](note:cover.png)");
        let plain = "A [site](https://example.com), a [file](other.md) and `[[code]]`.";
        assert_eq!(preview(plain), plain);
        // What would end the link text early is escaped.
        assert_eq!(escape_label("x [y] \\ z"), "x \\[y\\] \\\\ z");
    }

    #[test]
    fn the_frontmatter_is_left_out() {
        let source = "---\ntitle: Plan\ntags: [a, b]\n---\n\n# Plan\n[[x]]\n";
        assert_eq!(preview(source), "# Plan\n[x](note:x)\n");
        // Not at the very start: it is text.
        let text = "intro\n---\ntitle: x\n---\n";
        assert_eq!(preview(text), text);
    }

    #[test]
    fn a_stale_parse_never_breaks_the_text() {
        // Links parsed from a longer text than the one given.
        let parsed = parse_note("some long text before [[link]]");
        assert_eq!(preview_markdown("short", &parsed), "short");
        let parsed = parse_note("日本語 [[x]]");
        assert_eq!(preview_markdown("日本語!", &parsed), "日本語!");
    }

    #[test]
    fn a_task_marker_of_the_preview_is_found_in_the_source() {
        let source = "---\ntitle: x\n---\n\n- [ ] ask [[Jo|someone]]\n- [x] done `[ ]`\n- [ ] 日本語 [[メモ]]\n";
        let shown = preview(source);
        assert_ne!(shown, source);
        for (nth, expected) in [(0, "- [ ] ask"), (1, "- [x] done"), (2, "- [ ] 日本語")] {
            // The marker as the preview reports it: its place in `shown`.
            let line_start: usize = shown.split_inclusive('\n').take(nth).map(str::len).sum();
            let marker = line_start + 2..line_start + 5;
            let found = source_marker(&shown, source, marker).unwrap();
            assert!(matches!(&source[found.clone()], "[ ]" | "[x]"));
            assert!(source[found.start - 2..].starts_with(expected), "{nth}");
        }
        // Not a marker, and a line the source does not have.
        assert_eq!(source_marker(&shown, source, 0..3), None);
        assert_eq!(source_marker("- [ ] a\n- [ ] b\n", "- [ ] a\n", 2..5), None);
        // The same text on both sides: the same range.
        assert_eq!(source_marker("- [ ] a\n", "- [ ] a\n", 2..5), Some(2..5));
    }

    #[test]
    fn clicked_links_say_what_they_ask_for() {
        assert_eq!(link_target("note:Launch%20plan"), note("Launch plan", None));
        assert_eq!(link_target("note:plan#Next%20steps"), note("plan", Some("Next steps")));
        assert_eq!(link_target("notes/other%20note.md"), note("notes/other note.md", None));
        assert_eq!(link_target("../up.md#part"), note("../up.md", Some("part")));
        assert_eq!(
            link_target("https://example.com/a?b#c"),
            LinkTarget::Web("https://example.com/a?b#c".to_string())
        );
        assert_eq!(link_target("HTTP://Example.com"), LinkTarget::Web("HTTP://Example.com".to_string()));
        // A heading of the same note, and schemes the app does not open.
        assert_eq!(link_target("note:#Top"), LinkTarget::Nothing);
        assert_eq!(link_target("#top"), LinkTarget::Nothing);
        assert_eq!(link_target("mailto:a@example.com"), LinkTarget::Nothing);
        assert_eq!(link_target("file:///C:/x.md"), LinkTarget::Nothing);
        assert_eq!(link_target("C:\\Users\\x.md"), LinkTarget::Nothing);
        assert_eq!(link_target(""), LinkTarget::Nothing);
        // A bad escape stays as written.
        assert_eq!(link_target("note:100%25%ZZ"), note("100%%ZZ", None));
    }
}
