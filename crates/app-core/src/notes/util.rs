//! Small helpers shared by the parser, the index and search.

use std::cmp::Ordering;
use std::ops::Range;

use crate::name::natural_cmp;
use crate::path::RelPath;

/// Lowercase, character by character (so offsets can be mapped back; see
/// [`fold_with_map`]). Used for every case-insensitive comparison.
pub(crate) fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.extend(c.to_lowercase());
    }
    out
}

/// One character folded to one character (the first of its lowercase
/// form), for matching that keeps a 1:1 character mapping.
pub(crate) fn fold_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// [`fold`] of `s`, plus, for every byte of the result, the byte offset of
/// the character of `s` it came from.
pub(crate) fn fold_with_map(s: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(s.len());
    let mut map = Vec::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        for l in c.to_lowercase() {
            let before = out.len();
            out.push(l);
            map.resize(map.len() + (out.len() - before), i);
        }
    }
    (out, map)
}

/// End of the character that starts at byte `i` of `s`.
pub(crate) fn char_end(s: &str, i: usize) -> usize {
    i + s[i..].chars().next().map_or(0, char::len_utf8)
}

/// True for a Markdown note file name (`.md` or `.markdown`, any case).
pub(crate) fn is_note_name(name: &str) -> bool {
    strip_note_ext(name).len() != name.len()
}

/// `s` without a trailing `.md` or `.markdown` (any case).
pub(crate) fn strip_note_ext(s: &str) -> &str {
    for ext in [".md", ".markdown"] {
        if s.len() > ext.len()
            && s.is_char_boundary(s.len() - ext.len())
            && s[s.len() - ext.len()..].eq_ignore_ascii_case(ext)
        {
            return &s[..s.len() - ext.len()];
        }
    }
    s
}

/// The last `/`-separated component.
pub(crate) fn last_component(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// The folder part of a `/`-separated path (`""` at the root).
pub(crate) fn parent_str(s: &str) -> &str {
    s.rfind('/').map_or("", |i| &s[..i])
}

/// True if `path` is `want` or ends with `/want`.
pub(crate) fn path_ends_with(path: &str, want: &str) -> bool {
    path == want
        || (path.len() > want.len()
            && path.ends_with(want)
            && path.as_bytes()[path.len() - want.len() - 1] == b'/')
}

/// Characters a tag is made of: letters (any script), digits, `_`, `-`, `/`.
pub(crate) fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// A tag (without `#`) that Obsidian would accept: tag characters only, and
/// at least one that is not a digit (`#2024` is not a tag).
pub(crate) fn is_valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.chars().all(is_tag_char) && tag.chars().any(|c| !c.is_numeric())
}

/// Natural order of workspace paths, one component at a time (`a/x`
/// before `a b/y`, `n2` before `n10`), ties broken by the exact string so
/// the order is total.
pub(crate) fn path_cmp(a: &RelPath, b: &RelPath) -> Ordering {
    let mut ca = a.components();
    let mut cb = b.components();
    loop {
        match (ca.next(), cb.next()) {
            (Some(x), Some(y)) => match natural_cmp(x, y) {
                Ordering::Equal => {}
                other => return other,
            },
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return a.as_str().cmp(b.as_str()),
        }
    }
}

/// A [`RelPath`] ordered by [`path_cmp`], as a map key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PathKey(pub(crate) RelPath);

impl Ord for PathKey {
    fn cmp(&self, other: &Self) -> Ordering {
        path_cmp(&self.0, &other.0)
    }
}

impl PartialOrd for PathKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Offset of the `\n` that ends the line starting at `from` (or the end).
pub(crate) fn line_end(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |p| from + p)
}

/// `line` without a trailing `\r`.
pub(crate) fn trim_cr(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

/// The line of `text` that contains byte `offset`, without its line break.
pub(crate) fn line_around(text: &str, offset: usize) -> Range<usize> {
    let offset = offset.min(text.len());
    let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let end = line_end(text.as_bytes(), start);
    let end = if text[start..end].ends_with('\r') {
        end - 1
    } else {
        end
    };
    start..end
}

/// A part of a line cut to at most `max` characters around `focus`, with
/// `…` where something was cut.
pub(crate) struct Window {
    pub text: String,
    /// The part of the line that was kept (byte offsets into the line).
    pub kept: Range<usize>,
    /// Bytes added before the kept part (the leading `…`).
    pub shift: usize,
}

impl Window {
    /// Maps a byte range of the line into [`Window::text`], clipped to what
    /// was kept; `None` if it lies outside.
    pub fn map(&self, r: &Range<usize>) -> Option<Range<usize>> {
        let start = r.start.max(self.kept.start);
        let end = r.end.min(self.kept.end);
        (start < end)
            .then(|| start - self.kept.start + self.shift..end - self.kept.start + self.shift)
    }
}

pub(crate) const ELLIPSIS: &str = "\u{2026}";

/// Cuts `line` to at most `max` characters, keeping the character at byte
/// `focus` about a third into the window. Never splits a character.
pub(crate) fn window(line: &str, focus: usize, max: usize) -> Window {
    let total = line.chars().count();
    if total <= max {
        return Window {
            text: line.to_owned(),
            kept: 0..line.len(),
            shift: 0,
        };
    }
    let focus = focus.min(line.len());
    let focus_char = line.char_indices().take_while(|&(i, _)| i < focus).count();
    let mut start = focus_char.saturating_sub(max / 3);
    let end = (start + max).min(total);
    start = end - max;
    let byte_at = |n: usize| line.char_indices().nth(n).map_or(line.len(), |(i, _)| i);
    let (from, to) = (byte_at(start), byte_at(end));
    let mut text = String::with_capacity(to - from + 2 * ELLIPSIS.len());
    let shift = if start > 0 {
        text.push_str(ELLIPSIS);
        ELLIPSIS.len()
    } else {
        0
    };
    text.push_str(&line[from..to]);
    if end < total {
        text.push_str(ELLIPSIS);
    }
    Window {
        text,
        kept: from..to,
        shift,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_extensions() {
        assert_eq!(strip_note_ext("a.md"), "a");
        assert_eq!(strip_note_ext("a.MD"), "a");
        assert_eq!(strip_note_ext("a.markdown"), "a");
        assert_eq!(strip_note_ext("a.mdx"), "a.mdx");
        assert_eq!(strip_note_ext(".md"), ".md");
        assert_eq!(strip_note_ext("メモ.md"), "メモ");
        assert!(is_note_name("x.Md"));
        assert!(!is_note_name("x.png"));
    }

    #[test]
    fn path_suffixes() {
        assert!(path_ends_with("a/b/c", "b/c"));
        assert!(path_ends_with("c", "c"));
        assert!(!path_ends_with("a/bc", "c"));
        assert!(!path_ends_with("c", "a/c"));
    }

    #[test]
    fn tags() {
        assert!(is_valid_tag("tag"));
        assert!(is_valid_tag("日本語"));
        assert!(is_valid_tag("a/b"));
        assert!(is_valid_tag("y2024"));
        assert!(!is_valid_tag("2024"));
        assert!(!is_valid_tag("１２"));
        assert!(!is_valid_tag(""));
        assert!(!is_valid_tag("a b"));
    }

    #[test]
    fn natural_path_order() {
        let mut v: Vec<RelPath> = ["a b/y", "a/x", "n10", "n2", "A/x"]
            .iter()
            .map(|s| RelPath::new(s).unwrap())
            .collect();
        v.sort_by(path_cmp);
        let got: Vec<&str> = v.iter().map(RelPath::as_str).collect();
        assert_eq!(got, ["A/x", "a/x", "a b/y", "n2", "n10"]);
    }

    #[test]
    fn windows_cut_on_char_boundaries() {
        let line = "あ".repeat(300);
        let w = window(&line, 600, 100);
        assert_eq!(w.text.chars().count(), 102);
        assert!(w.text.starts_with(ELLIPSIS) && w.text.ends_with(ELLIPSIS));
        let mapped = w.map(&(600..603)).unwrap();
        assert_eq!(&w.text[mapped], "あ");
        let short = window("short", 2, 100);
        assert_eq!(short.text, "short");
        assert_eq!(short.map(&(1..3)), Some(1..3));
    }

    #[test]
    fn folding_maps_back() {
        let (f, map) = fold_with_map("AİB");
        assert_eq!(f, "ai\u{307}b");
        assert_eq!(map.len(), f.len());
        assert_eq!(map[f.len() - 1], 3);
        assert_eq!(char_end("AİB", 1), 3);
        assert_eq!(line_around("a\r\nbc\nd", 4), 3..5);
        assert_eq!(line_around("abc", 1), 0..3);
    }
}
