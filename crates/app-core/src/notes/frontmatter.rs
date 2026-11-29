//! The small part of YAML frontmatter the index needs, parsed by hand.
//!
//! Only top-level `title`, `aliases`/`alias` and `tags`/`tag` are read, each
//! as a scalar, an inline list `[a, b]` or a block list of `- item` lines.
//! Everything else is ignored, and malformed input gives fewer values,
//! never an error.

use std::ops::Range;

use super::util::{is_valid_tag, line_end, trim_cr};

/// Where the frontmatter block is.
pub(crate) struct Block {
    /// From the opening `---` through the line break after the closing line.
    pub range: Range<usize>,
    /// The lines between the two delimiters.
    pub inner: Range<usize>,
}

/// The values the index uses.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Frontmatter {
    pub title: Option<String>,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
}

/// A `---` line at `start` (the very start of the note, after a BOM)
/// through the next `---` or `...` line. Unclosed blocks are not
/// frontmatter.
pub(crate) fn find(src: &str, start: usize) -> Option<Block> {
    let bytes = src.as_bytes();
    let first_end = line_end(bytes, start);
    if trim_cr(&src[start..first_end]).trim_end() != "---" || first_end >= bytes.len() {
        return None;
    }
    let inner_start = first_end + 1;
    let mut j = inner_start;
    while j < bytes.len() {
        let e = line_end(bytes, j);
        let line = trim_cr(&src[j..e]).trim_end();
        if line == "---" || line == "..." {
            let end = if e < bytes.len() { e + 1 } else { e };
            return Some(Block {
                range: start..end,
                inner: inner_start..j,
            });
        }
        j = e + 1;
    }
    None
}

/// Reads the known keys from the lines between the delimiters.
pub(crate) fn parse(inner: &str) -> Frontmatter {
    let lines: Vec<&str> = inner.split('\n').map(trim_cr).collect();
    let mut out = Frontmatter::default();
    let mut idx = 0;
    while idx < lines.len() {
        let line = lines[idx];
        idx += 1;
        // Keys start in the first column; indented lines, list items and
        // comments belong to something else.
        if line.is_empty() || line.starts_with([' ', '\t', '#', '-']) {
            continue;
        }
        let Some(colon) = key_colon(line) else {
            continue;
        };
        let key = unquote_key(line[..colon].trim());
        let value = &line[colon + 1..];
        match key.to_ascii_lowercase().as_str() {
            "title" => {
                let values = read_value(value, &lines, &mut idx, true);
                if out.title.is_none() {
                    out.title = values.into_iter().find(|v| !v.is_empty());
                }
            }
            "aliases" | "alias" => {
                for alias in read_value(value, &lines, &mut idx, true) {
                    if !alias.is_empty() && !out.aliases.contains(&alias) {
                        out.aliases.push(alias);
                    }
                }
            }
            "tags" | "tag" => {
                // `#` would start a YAML comment, but people write
                // `tags: #a #b`; keep those as tags.
                for value in read_value(value, &lines, &mut idx, false) {
                    for tag in value.split(|c: char| c == ',' || c.is_whitespace()) {
                        let tag = tag.trim_start_matches('#').trim_end_matches('/');
                        if is_valid_tag(tag) {
                            out.tags.push(tag.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Every top-level `key: value` line read as one scalar, keys as written
/// (unquoted), in order. For readers of keys the index does not use (clips
/// read `type`, `url` and `clipped`), so they unquote values the same way.
pub(crate) fn scalar_fields(inner: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in inner.split('\n').map(trim_cr) {
        if line.is_empty() || line.starts_with([' ', '\t', '#', '-']) {
            continue;
        }
        let Some(colon) = key_colon(line) else {
            continue;
        };
        let key = unquote_key(line[..colon].trim());
        out.push((key.to_owned(), scalar(line[colon + 1..].trim(), true)));
    }
    out
}

/// The `:` that ends a key: followed by whitespace or the end of the line,
/// outside quotes.
fn key_colon(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') if i == 0 => quote = Some(b),
            (Some(q), _) if b == q => quote = None,
            (None, b':') if matches!(bytes.get(i + 1), None | Some(b' ' | b'\t')) => {
                return Some(i);
            }
            _ => {}
        }
    }
    None
}

fn unquote_key(key: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(inner) = key.strip_prefix(q).and_then(|k| k.strip_suffix(q)) {
            return inner;
        }
    }
    key
}

/// The values of a key whose text after the colon is `value`; continuation
/// lines are consumed from `lines` (advancing `idx`).
fn read_value(value: &str, lines: &[&str], idx: &mut usize, comments: bool) -> Vec<String> {
    let v = value.trim();
    if v.is_empty() || (comments && v.starts_with('#')) {
        // A block list: `- item` lines (indented or not) until anything else.
        let mut out = Vec::new();
        while let Some(line) = lines.get(*idx) {
            let t = line.trim_start();
            if t.is_empty() || (t.starts_with('#') && line.starts_with([' ', '\t'])) {
                *idx += 1;
                continue;
            }
            let Some(item) = t.strip_prefix('-') else {
                break;
            };
            if !item.is_empty() && !item.starts_with([' ', '\t']) {
                break;
            }
            out.push(scalar(item.trim(), comments));
            *idx += 1;
        }
        return out;
    }
    if let Some(rest) = v.strip_prefix('[') {
        // An inline list, possibly continued on the next lines.
        let mut text = rest.to_owned();
        while !closes_list(&text) {
            match lines.get(*idx) {
                Some(next) if next.starts_with([' ', '\t']) => {
                    text.push(' ');
                    text.push_str(next.trim());
                    *idx += 1;
                }
                _ => break,
            }
        }
        return split_list(&text)
            .into_iter()
            .map(|item| scalar(item.trim(), false))
            .filter(|item| !item.is_empty())
            .collect();
    }
    if let Some(style) = v.strip_prefix(['|', '>'])
        && style.trim_start_matches(['-', '+']).trim().is_empty()
    {
        // A block scalar: the indented lines that follow.
        let mut parts = Vec::new();
        while let Some(line) = lines.get(*idx) {
            if !line.is_empty() && !line.starts_with([' ', '\t']) {
                break;
            }
            parts.push(line.trim());
            *idx += 1;
        }
        while parts.last().is_some_and(|p| p.is_empty()) {
            parts.pop();
        }
        let sep = if v.starts_with('|') { "\n" } else { " " };
        return vec![parts.join(sep)];
    }
    let s = scalar(v, comments);
    if !comments || !(s == "~" || s == "null") || v.starts_with(['"', '\'']) {
        vec![s]
    } else {
        Vec::new()
    }
}

/// True once `text` (after the opening `[`) has its closing `]`.
fn closes_list(text: &str) -> bool {
    let mut quote = None;
    for c in text.chars() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, ']') => return true,
            _ => {}
        }
    }
    false
}

/// The items of an inline list (text after `[`), up to the closing `]`.
fn split_list(text: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut quote = None;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, ',') => {
                items.push(&text[start..i]);
                start = i + 1;
            }
            (None, ']') => {
                items.push(&text[start..i]);
                return items;
            }
            _ => {}
        }
    }
    items.push(&text[start..]);
    items
}

/// A scalar: quotes stripped (with their escapes), otherwise trimmed and,
/// when `comments`, cut at a ` #` comment.
fn scalar(s: &str, comments: bool) -> String {
    if let Some(rest) = s.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return out,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => break,
                },
                _ => out.push(c),
            }
        }
        return out;
    }
    if let Some(rest) = s.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    out.push('\'');
                } else {
                    return out;
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    let mut s = s;
    if comments && let Some(i) = s.find(" #").or_else(|| s.find("\t#")) {
        s = &s[..i];
    }
    s.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fm(src: &str) -> Frontmatter {
        let block = find(src, 0).expect("frontmatter");
        parse(&src[block.inner])
    }

    #[test]
    fn finds_only_a_leading_block() {
        assert!(find("---\ntitle: a\n---\nbody", 0).is_some());
        let b = find("---\r\ntitle: a\r\n...\r\nbody", 0).unwrap();
        assert_eq!(b.range, 0..20);
        assert!(find("---\ntitle: a\n", 0).is_none(), "unclosed");
        assert!(find("text\n---\na: b\n---\n", 0).is_none());
        assert!(find("----\na\n---\n", 0).is_none());
        assert!(find("---", 0).is_none());
        let empty = find("---\n---", 0).unwrap();
        assert_eq!(empty.range, 0..7);
        assert_eq!(empty.inner, 4..4);
    }

    #[test]
    fn scalars_and_lists() {
        let f = fm(
            "---\ntitle: \"Hello: \\\"world\\\"\"\naliases: [one, 'two, too', \"three\"]\ntags: a, b #c\n---\n",
        );
        assert_eq!(f.title.as_deref(), Some("Hello: \"world\""));
        assert_eq!(f.aliases, ["one", "two, too", "three"]);
        assert_eq!(f.tags, ["a", "b", "c"]);

        let f = fm(
            "---\naliases:\n  - 別名\n  - 'It''s'\n-   x\ntags:\n- one\n- \"#two\"\nother: 1\n---\n",
        );
        assert_eq!(f.aliases, ["別名", "It's", "x"]);
        assert_eq!(f.tags, ["one", "two"]);

        let f =
            fm("---\ntitle: Issue #42\nalias: single, with comma\ntag: [x/y, 2024, 'z']\n---\n");
        assert_eq!(f.title.as_deref(), Some("Issue"));
        assert_eq!(f.aliases, ["single, with comma"]);
        assert_eq!(f.tags, ["x/y", "z"]);
    }

    #[test]
    fn block_scalars_and_multiline_lists() {
        let f = fm("---\ntitle: >-\n  Folded\n  title\naliases: [a,\n  b]\n---\n");
        assert_eq!(f.title.as_deref(), Some("Folded title"));
        assert_eq!(f.aliases, ["a", "b"]);
    }

    #[test]
    fn unknown_and_nested_keys_are_ignored() {
        let f = fm("---\nmeta:\n  title: nested\n  tags: [no]\nTitle: Top\nnull_title: ~\n---\n");
        assert_eq!(f.title.as_deref(), Some("Top"));
        assert!(f.tags.is_empty());
        let f = fm("---\ntitle: ~\n---\n");
        assert_eq!(f.title, None);
    }

    #[test]
    fn malformed_input_does_not_panic() {
        for src in [
            "---\ntitle: \"unterminated\n---\n",
            "---\naliases: [a, \"b\n---\n",
            "---\n: no key\n---\n",
            "---\ntags:\n  - \n  -\n---\n",
            "---\ntitle: |\n---\n",
            "---\n\"quoted: key\": v\ntitle: 'x\n---\n",
            "---\ntags: [[[\n---\n",
            "---\naliases: ]\n---\n",
        ] {
            let _ = fm(src);
        }
        let f = fm("---\ntitle: \"unterminated\n---\n");
        assert_eq!(f.title.as_deref(), Some("unterminated"));
    }
}
