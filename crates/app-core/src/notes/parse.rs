//! Obsidian-flavoured Markdown: links, headings, tags and frontmatter.
//!
//! One forward scan over the source. Anything that does not parse is plain
//! text, so [`parse`] never fails and never panics. Positions are byte
//! offsets into the source, always on character boundaries.

use std::collections::HashSet;
use std::ops::Range;

use super::frontmatter;
use super::util::{fold, is_tag_char, is_valid_tag, line_end, trim_cr};

/// Longest Markdown link text looked at, in bytes (CommonMark limits link
/// labels to 999 characters); keeps odd input linear.
const MAX_LABEL: usize = 1000;
/// Deepest bracket nesting inside a Markdown link text.
const MAX_LABEL_DEPTH: usize = 32;
/// Deepest parenthesis nesting inside a Markdown link destination.
const MAX_DEST_PARENS: usize = 32;

/// The syntax a [`Link`] was written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkKind {
    /// `[[target]]`, `[[target|alias]]`, `[[target#Heading]]`.
    Wiki,
    /// `![[target]]`: the target is shown in place.
    WikiEmbed,
    /// `[text](relative/path.md)`.
    Markdown,
    /// `![alt](relative/image.png)`.
    MarkdownImage,
}

impl LinkKind {
    /// True for embeds (`![[..]]`, `![..](..)`).
    pub fn is_embed(self) -> bool {
        matches!(self, LinkKind::WikiEmbed | LinkKind::MarkdownImage)
    }

    /// True for the Markdown forms, whose target is a path relative to the
    /// note's folder.
    pub fn is_markdown(self) -> bool {
        matches!(self, LinkKind::Markdown | LinkKind::MarkdownImage)
    }
}

/// One link in a note.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    pub kind: LinkKind,
    /// The note or file as written (Markdown links percent-decoded), without
    /// the fragment. Empty for a link into the same note (`[[#Heading]]`).
    pub target: String,
    /// What follows the first `#`: a heading (`Heading`, nested `A#B`) or a
    /// block reference (`^id`).
    pub fragment: Option<String>,
    /// The display text: `[[target|alias]]`, or the text of a Markdown link
    /// (`[text](..)`, the alt text of an image).
    pub alias: Option<String>,
    /// The whole link syntax, including `!` for embeds.
    pub range: Range<usize>,
    /// 0-based line of the link's start.
    pub line: usize,
}

/// An ATX heading (`#` to `######`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Heading {
    pub level: u8,
    /// The text without the `#` markers and a closing `###` sequence.
    pub text: String,
    /// The whole line, without its line break.
    pub range: Range<usize>,
    /// 0-based line number.
    pub line: usize,
}

/// What [`parse`] finds in a note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedNote {
    /// Frontmatter `title`, else the first level-1 heading.
    pub title: Option<String>,
    /// Frontmatter `aliases` / `alias`.
    pub aliases: Vec<String>,
    /// Frontmatter tags, then `#tags` in the text; without `#`, each once
    /// (case-insensitively, keeping the first spelling).
    pub tags: Vec<String>,
    /// In document order.
    pub links: Vec<Link>,
    /// In document order.
    pub headings: Vec<Heading>,
    /// The frontmatter block: from the opening `---` through the line break
    /// after the closing `---` (or `...`) line.
    pub frontmatter: Option<Range<usize>>,
}

/// Parses an Obsidian-flavoured Markdown note.
///
/// Nothing is found inside fenced code blocks, inline code, `%%comments%%`
/// or `<!-- HTML comments -->`, and `\[[` is not a link. Indented code
/// blocks are treated as text (they can not be told apart from nested list
/// items without a full Markdown parser).
pub fn parse(source: &str) -> ParsedNote {
    let start = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut out = ParsedNote::default();
    let mut fm = frontmatter::Frontmatter::default();
    let mut body = start;
    if let Some(block) = frontmatter::find(source, start) {
        fm = frontmatter::parse(&source[block.inner.clone()]);
        body = block.range.end;
        out.frontmatter = Some(block.range);
    }

    let mut scan = Scanner::new(source, body);
    scan.run();

    let mut seen = HashSet::new();
    for tag in fm.tags.into_iter().chain(scan.tags) {
        if seen.insert(fold(&tag)) {
            out.tags.push(tag);
        }
    }
    out.title = fm.title.or_else(|| {
        scan.headings
            .iter()
            .find(|h| h.level == 1)
            .map(|h| h.text.clone())
    });
    out.aliases = fm.aliases;
    out.links = scan.links;
    out.headings = scan.headings;
    out
}

/// A fenced code block's opening: the fence character and its length.
#[derive(Clone, Copy)]
struct Fence {
    ch: u8,
    len: usize,
}

struct Scanner<'a> {
    src: &'a str,
    bytes: &'a [u8],
    i: usize,
    /// Where the text after the frontmatter starts.
    body: usize,
    line_starts: Vec<usize>,
    links: Vec<Link>,
    headings: Vec<Heading>,
    tags: Vec<String>,
    /// `(n, until)`: no closing run of `n` backticks before `until` (where a
    /// search gave up). Later openers before `until` fail at once.
    no_code_close: Vec<(usize, usize)>,
    /// No bracket before this offset (the end of a line where a `]]`
    /// search failed).
    no_wiki_close: usize,
    /// No `]` at all before this offset.
    no_bracket_close: usize,
}

impl<'a> Scanner<'a> {
    fn new(src: &'a str, body: usize) -> Self {
        let bytes = src.as_bytes();
        let mut line_starts = vec![0];
        line_starts.extend(
            bytes
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b == b'\n')
                .map(|(i, _)| i + 1),
        );
        Scanner {
            src,
            bytes,
            i: body,
            body,
            line_starts,
            links: Vec::new(),
            headings: Vec::new(),
            tags: Vec::new(),
            no_code_close: Vec::new(),
            no_wiki_close: 0,
            no_bracket_close: 0,
        }
    }

    fn line_of(&self, offset: usize) -> usize {
        self.line_starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1)
    }

    fn at_line_start(&self) -> bool {
        self.i == self.body || self.bytes[self.i - 1] == b'\n'
    }

    fn run(&mut self) {
        while self.i < self.bytes.len() {
            if self.at_line_start() && self.block() {
                continue;
            }
            let b = self.bytes[self.i];
            match b {
                b'\\' => {
                    let escaped = self
                        .bytes
                        .get(self.i + 1)
                        .is_some_and(u8::is_ascii_punctuation);
                    self.i += if escaped { 2 } else { 1 };
                }
                b'`' => self.code_span(),
                b'%' if self.bytes.get(self.i + 1) == Some(&b'%') => self.skip_comment(2, "%%"),
                b'<' if self.bytes[self.i..].starts_with(b"<!--") => self.skip_comment(4, "-->"),
                b'!' if self.bytes.get(self.i + 1) == Some(&b'[') => self.bang(),
                b'[' => self.bracket(),
                b'#' => self.hash(),
                _ => self.i += utf8_len(b),
            }
        }
    }

    /// Block structure at a line start: skips a fenced code block (returns
    /// true) or records an ATX heading (returns false: its text is scanned).
    fn block(&mut self) -> bool {
        let start = self.i;
        let end = line_end(self.bytes, start);
        let line = trim_cr(&self.src[start..end]);
        if let Some(fence) = fence_open(line) {
            self.i = self.skip_fence(end, fence);
            return true;
        }
        if let Some((level, text)) = atx_heading(line) {
            self.headings.push(Heading {
                level,
                text: text.to_owned(),
                range: start..start + line.len(),
                line: self.line_of(start),
            });
        }
        false
    }

    /// The offset after the closing fence line (or the end: an unclosed
    /// fence runs to the end of the note, as in CommonMark).
    fn skip_fence(&self, open_end: usize, fence: Fence) -> usize {
        let len = self.bytes.len();
        let mut j = open_end + 1;
        while j < len {
            let e = line_end(self.bytes, j);
            if fence_close(trim_cr(&self.src[j..e]), fence) {
                return (e + 1).min(len);
            }
            j = e + 1;
        }
        len
    }

    /// `` `code` ``: skipped up to a closing run of the same length in the
    /// same paragraph; an unmatched run is literal text.
    fn code_span(&mut self) {
        let open = self.i;
        let n = run_len(self.bytes, open, b'`');
        let after = open + n;
        self.i = after;
        if self
            .no_code_close
            .iter()
            .any(|&(len, until)| len == n && after < until)
        {
            return;
        }
        let mut j = after;
        loop {
            let Some(k) = self.bytes[j..]
                .iter()
                .position(|&b| b == b'`' || b == b'\n')
                .map(|p| j + p)
            else {
                self.remember_no_code_close(n, self.bytes.len());
                return;
            };
            if self.bytes[k] == b'\n' {
                let next = k + 1;
                let ends_paragraph = next >= self.bytes.len() || {
                    let e = line_end(self.bytes, next);
                    interrupts(trim_cr(&self.src[next..e]))
                };
                if ends_paragraph {
                    self.remember_no_code_close(n, next);
                    return;
                }
                j = next;
            } else {
                let m = run_len(self.bytes, k, b'`');
                if m == n {
                    self.i = k + m;
                    return;
                }
                j = k + m;
            }
        }
    }

    fn remember_no_code_close(&mut self, n: usize, until: usize) {
        let i = self.i;
        self.no_code_close.retain(|&(len, u)| len != n && u > i);
        self.no_code_close.push((n, until));
    }

    /// `%%comment%%` or `<!-- comment -->`; unclosed, it runs to the end
    /// (as Obsidian hides the rest of the note).
    fn skip_comment(&mut self, open_len: usize, close: &str) {
        let from = self.i + open_len;
        self.i = match self.src[from..].find(close) {
            Some(p) => from + p + close.len(),
            None => self.bytes.len(),
        };
    }

    /// At `![`: an embed or an image, else a literal `!`.
    fn bang(&mut self) {
        let i = self.i;
        let end = if self.bytes.get(i + 2) == Some(&b'[') {
            self.wiki(i, i + 1, LinkKind::WikiEmbed)
        } else {
            self.markdown(i, i + 1, LinkKind::MarkdownImage)
        };
        self.i = end.unwrap_or(i + 1);
    }

    /// At `[`: a wiki link or a Markdown link, else a literal `[`.
    fn bracket(&mut self) {
        let i = self.i;
        let end = if self.bytes.get(i + 1) == Some(&b'[') {
            self.wiki(i, i, LinkKind::Wiki)
        } else {
            self.markdown(i, i, LinkKind::Markdown)
        };
        self.i = end.unwrap_or(i + 1);
    }

    /// `[[target#fragment|alias]]` with `[[` at `open`; returns the end.
    fn wiki(&mut self, start: usize, open: usize, kind: LinkKind) -> Option<usize> {
        let from = open + 2;
        if from < self.no_wiki_close {
            return None;
        }
        // The text can not contain brackets, so the search stops at the
        // first one: each byte is looked at a bounded number of times.
        let mut j = from;
        let close = loop {
            match self.bytes.get(j) {
                None | Some(b'\n') => {
                    self.no_wiki_close = j;
                    return None;
                }
                Some(b'[') => return None,
                Some(b']') if self.bytes.get(j + 1) == Some(&b']') => break j,
                Some(b']') => return None,
                _ => j += 1,
            }
        };
        let inner = &self.src[from..close];
        let (target, fragment, alias) = split_wiki(inner)?;
        self.links.push(Link {
            kind,
            target,
            fragment,
            alias,
            range: start..close + 2,
            line: self.line_of(start),
        });
        Some(close + 2)
    }

    /// `[text](destination "title")` with `[` at `open`; returns the end of
    /// the construct (also for URLs, which are skipped but not recorded).
    fn markdown(&mut self, start: usize, open: usize, kind: LinkKind) -> Option<usize> {
        let bytes = self.bytes;
        let label_from = open + 1;
        if label_from < self.no_bracket_close {
            return None;
        }
        let limit = (label_from + MAX_LABEL).min(bytes.len());
        let mut depth = 0;
        let mut saw_bracket = false;
        let mut j = label_from;
        let close = loop {
            if j >= limit {
                if j >= bytes.len() && !saw_bracket {
                    self.no_bracket_close = bytes.len();
                }
                return None;
            }
            match bytes[j] {
                b'\n' => {
                    if !saw_bracket {
                        self.no_bracket_close = j;
                    }
                    return None;
                }
                b'\\' => {
                    let escaped = bytes.get(j + 1).is_some_and(u8::is_ascii_punctuation);
                    j += if escaped { 2 } else { 1 };
                }
                b'[' => {
                    depth += 1;
                    if depth > MAX_LABEL_DEPTH {
                        return None;
                    }
                    j += 1;
                }
                b']' => {
                    saw_bracket = true;
                    if depth == 0 {
                        break j;
                    }
                    depth -= 1;
                    j += 1;
                }
                _ => j += 1,
            }
        };
        if bytes.get(close + 1) != Some(&b'(') {
            return None;
        }
        let (dest, end) = destination(bytes, close + 2)?;
        let dest = &self.src[dest];
        if is_relative(dest) {
            let (path, fragment) = match dest.find('#') {
                Some(p) => (&dest[..p], Some(&dest[p + 1..])),
                None => (dest, None),
            };
            let target = decode_dest(path).trim().to_owned();
            if !target.is_empty() {
                let label = self.src[label_from..close].trim();
                self.links.push(Link {
                    kind,
                    target,
                    fragment: fragment.map(decode_dest).filter(|f| !f.is_empty()),
                    alias: (!label.is_empty()).then(|| label.to_owned()),
                    range: start..end,
                    line: self.line_of(start),
                });
            }
        }
        Some(end)
    }

    /// `#tag` at a line start or after whitespace.
    fn hash(&mut self) {
        let i = self.i;
        let after_space = self.at_line_start()
            || self.src[..i]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        if !after_space {
            self.i += 1;
            return;
        }
        let rest = &self.src[i + 1..];
        let len: usize = rest
            .chars()
            .take_while(|&c| is_tag_char(c))
            .map(char::len_utf8)
            .sum();
        let tag = rest[..len].trim_end_matches('/');
        if is_valid_tag(tag) {
            self.tags.push(tag.to_owned());
        }
        self.i = i + 1 + len;
    }
}

fn utf8_len(lead: u8) -> usize {
    match lead {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

fn run_len(bytes: &[u8], from: usize, b: u8) -> usize {
    bytes[from..].iter().take_while(|&&c| c == b).count()
}

/// Leading whitespace and blockquote markers (`> > `), which may precede a
/// fence inside quotes, callouts and list items.
fn strip_container(line: &str) -> &str {
    let mut rest = line;
    loop {
        let t = rest.trim_start_matches([' ', '\t']);
        match t.strip_prefix('>') {
            Some(after) => rest = after,
            None => return t,
        }
    }
}

fn fence_open(line: &str) -> Option<Fence> {
    let rest = strip_container(line);
    let ch = *rest.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = run_len(rest.as_bytes(), 0, ch);
    if len < 3 || (ch == b'`' && rest[len..].contains('`')) {
        return None;
    }
    Some(Fence { ch, len })
}

fn fence_close(line: &str, fence: Fence) -> bool {
    let rest = strip_container(line);
    let len = run_len(rest.as_bytes(), 0, fence.ch);
    len >= fence.len && rest[len..].trim().is_empty()
}

/// Level and text of an ATX heading line (up to three spaces of indent,
/// `#` to `######`, then a space or the end; empty headings are skipped).
fn atx_heading(line: &str) -> Option<(u8, &str)> {
    let indent = run_len(line.as_bytes(), 0, b' ');
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let level = run_len(rest.as_bytes(), 0, b'#');
    if level == 0 || level > 6 {
        return None;
    }
    let after = &rest[level..];
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let mut text = after.trim();
    let without = text.trim_end_matches('#');
    if without.is_empty() {
        text = "";
    } else if without.ends_with([' ', '\t']) {
        text = without.trim_end();
    }
    (!text.is_empty()).then_some((level as u8, text))
}

/// A line that ends a paragraph (so an inline code span can not cross it).
fn interrupts(line: &str) -> bool {
    line.trim().is_empty() || fence_open(line).is_some() || atx_heading(line).is_some()
}

/// Target, fragment and alias of the text between `[[` and `]]`.
fn split_wiki(inner: &str) -> Option<(String, Option<String>, Option<String>)> {
    let (left, alias) = match inner.find('|') {
        Some(p) => (&inner[..p], Some(&inner[p + 1..])),
        None => (inner, None),
    };
    // In tables the pipe is written `\|`.
    let left = left.strip_suffix('\\').unwrap_or(left);
    let (target, fragment) = match left.find('#') {
        Some(p) => (&left[..p], Some(&left[p + 1..])),
        None => (left, None),
    };
    let target = target.trim();
    let fragment = fragment.map(str::trim).filter(|f| !f.is_empty());
    let alias = alias.map(str::trim).filter(|a| !a.is_empty());
    if target.is_empty() && fragment.is_none() {
        return None;
    }
    Some((
        target.to_owned(),
        fragment.map(str::to_owned),
        alias.map(str::to_owned),
    ))
}

/// The destination of an inline link starting at `from` (after `(`), and
/// the offset after the closing `)`.
fn destination(bytes: &[u8], from: usize) -> Option<(Range<usize>, usize)> {
    let skip = |mut p: usize| {
        while matches!(bytes.get(p), Some(b' ' | b'\t')) {
            p += 1;
        }
        p
    };
    let escaped = |p: usize| bytes.get(p + 1).is_some_and(u8::is_ascii_punctuation);
    let mut p = skip(from);
    let dest = if bytes.get(p) == Some(&b'<') {
        let s = p + 1;
        let mut q = s;
        loop {
            match bytes.get(q) {
                None | Some(b'\n' | b'<') => return None,
                Some(b'>') => break,
                Some(b'\\') if escaped(q) => q += 2,
                _ => q += 1,
            }
        }
        p = q + 1;
        s..q
    } else {
        let s = p;
        let mut q = s;
        let mut parens = 0;
        loop {
            match bytes.get(q) {
                None => return None,
                Some(&b) if b <= b' ' => break,
                Some(b'\\') if escaped(q) => q += 2,
                Some(b'(') => {
                    parens += 1;
                    if parens > MAX_DEST_PARENS {
                        return None;
                    }
                    q += 1;
                }
                Some(b')') if parens == 0 => break,
                Some(b')') => {
                    parens -= 1;
                    q += 1;
                }
                _ => q += 1,
            }
        }
        p = q;
        s..q
    };
    p = skip(p);
    if let Some(&quote) = bytes.get(p)
        && matches!(quote, b'"' | b'\'' | b'(')
    {
        let closer = if quote == b'(' { b')' } else { quote };
        let mut r = p + 1;
        loop {
            match bytes.get(r) {
                None | Some(b'\n') => return None,
                Some(b'\\') if escaped(r) => r += 2,
                Some(&c) if c == closer => break,
                _ => r += 1,
            }
        }
        p = skip(r + 1);
    }
    (bytes.get(p) == Some(&b')')).then_some((dest, p + 1))
}

/// A relative path: not empty, no URL scheme (`https:`, `mailto:`, `C:`),
/// not `//host`, not a same-note `#anchor`.
fn is_relative(dest: &str) -> bool {
    if dest.is_empty() || dest.starts_with('#') || dest.starts_with("//") {
        return false;
    }
    let scheme_len = dest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
        .count();
    let has_scheme = scheme_len > 0
        && dest.as_bytes()[0].is_ascii_alphabetic()
        && dest.as_bytes().get(scheme_len) == Some(&b':');
    !has_scheme
}

/// Backslash escapes and `%XX` sequences of a destination; the text is kept
/// as written if the decoded bytes are not UTF-8.
fn decode_dest(s: &str) -> String {
    let bytes = s.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                out.push(bytes[i + 1]);
                i += 2;
            }
            b'%' if i + 2 < bytes.len() => match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h << 4 | l);
                    i += 3;
                }
                _ => {
                    out.push(b'%');
                    i += 1;
                }
            },
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

#[cfg(test)]
mod tests;
