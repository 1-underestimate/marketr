//! Page extracts as clip notes: what the Browser's Extract button read from
//! the page the user is looking at (its article text, its links, its
//! tables, or the items of a list the user pointed at), written as Markdown.
//!
//! The page's script hands over JSON, and all of it is data: the page can
//! put anything there. [`Extract::from_result`] reads it leniently (what has
//! the wrong shape is left out) and writes it with the escaping clips use,
//! so the page's text can not start an image, raw HTML, a wikilink, a tag or
//! a table of its own; every address is cleaned with [`clean_url`]. The
//! note is a clip (`type: clip`, the clip's file name, listed by the Clips
//! view) with one more frontmatter key, `extract: text | links | table |
//! list`. Pure; [`Workspace::save_extract`] writes one.

use std::collections::HashSet;
use std::fmt;

use serde_json::{Map, Value};

use crate::clips::{
    CLIPS_DIR, Clip, QUOTE_ESCAPES, clean_text, clean_url, escape, is_web_url, markdown_link,
    one_line,
};
use crate::error::{FsError, Result};
use crate::notes::frontmatter;
use crate::path::RelPath;
use crate::workspace::Workspace;

/// Most bytes of Markdown an extract keeps. More is cut at a block (a
/// paragraph, a link, a table row, an item), and the note says so. With
/// its frontmatter the note stays under the 1 MiB the Clips view reads.
pub const MAX_EXTRACT_BYTES: usize = 1_000_000;

/// Longest script result that is read at all, in bytes. The scripts stop
/// adding at 1,500,000 UTF-16 units of JSON, which UTF-8 writes in at most
/// three bytes each; anything longer did not come from them.
pub const MAX_EXTRACT_RESULT_BYTES: usize = 4_800_000;

/// Most characters of one block's text (a paragraph, a heading, an item,
/// a piece of code): a single block always fits in [`MAX_EXTRACT_BYTES`].
const MAX_BLOCK_CHARS: usize = 100_000;
/// Most characters of one table cell, and of a link's text.
const MAX_CELL_CHARS: usize = 2_000;
/// Most columns of a table.
const MAX_COLUMNS: usize = 64;
/// Most lines of one picked item, and characters of each.
const MAX_ITEM_LINES: usize = 40;
const MAX_LINE_CHARS: usize = 2_000;
/// Longest address kept as a link; a longer one is left out.
const MAX_URL_CHARS: usize = 2048;
/// Deepest list nesting written.
const MAX_DEPTH: usize = 8;

/// The last line of an extract that was cut short. The page's own text can
/// not look like it: its `[` is always escaped.
const CUT_LINE: &str = "[The extract was cut here.]";
/// A line break inside a table cell (Markdown tables are one line a row).
const CELL_BREAK: &str = "<br>";

/// What an extract reads from the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExtractKind {
    /// The main article: headings, paragraphs, lists, quotes, code.
    Text,
    /// Every visible link, once each.
    Links,
    /// The page's tables, or the one nearest the selection.
    Table,
    /// The items of a list the user pointed at.
    List,
}

impl ExtractKind {
    pub const ALL: [ExtractKind; 4] = [
        ExtractKind::Text,
        ExtractKind::Links,
        ExtractKind::Table,
        ExtractKind::List,
    ];

    /// The `extract:` value of the note, and the kind's stable id.
    pub fn id(self) -> &'static str {
        match self {
            ExtractKind::Text => "text",
            ExtractKind::Links => "links",
            ExtractKind::Table => "table",
            ExtractKind::List => "list",
        }
    }

    pub fn from_id(id: &str) -> Option<ExtractKind> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// How a list of clips names a note of this kind.
    pub fn label(self) -> &'static str {
        match self {
            ExtractKind::Text => "Extracted text",
            ExtractKind::Links => "Extracted links",
            ExtractKind::Table => "Extracted tables",
            ExtractKind::List => "Extracted items",
        }
    }

    /// What is said when the page has nothing of this kind.
    pub fn nothing_found(self) -> &'static str {
        match self {
            ExtractKind::Text => "No article text was found on this page.",
            ExtractKind::Links => "No links were found on this page.",
            ExtractKind::Table => "No table was found on this page.",
            ExtractKind::List => "No similar items were found there.",
        }
    }

    /// The kind of the extract note `text`; `None` for any other note (a
    /// plain clip included).
    pub fn of_note(text: &str) -> Option<ExtractKind> {
        let text = if text.contains('\r') {
            std::borrow::Cow::Owned(text.replace("\r\n", "\n"))
        } else {
            std::borrow::Cow::Borrowed(text)
        };
        let text = text.as_ref();
        let start = if text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        };
        let block = frontmatter::find(text, start)?;
        let fields = frontmatter::scalar_fields(&text[block.inner.clone()]);
        let field = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.trim())
        };
        if field("type")? != "clip" {
            return None;
        }
        ExtractKind::from_id(field("extract")?)
    }
}

/// Why a script result made no note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    /// The page has nothing of this kind: nothing is saved.
    Nothing(ExtractKind),
    /// What the browser shows is its own error page: the page did not load.
    NotLoaded,
    /// The result is not what the script returns: too big, not JSON, of
    /// another kind, or the script failed on the page.
    Unreadable(&'static str),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExtractError::Nothing(kind) => f.write_str(kind.nothing_found()),
            ExtractError::NotLoaded => f.write_str("The page did not load."),
            ExtractError::Unreadable(why) => {
                write!(f, "The page's answer could not be read ({why}).")
            }
        }
    }
}

/// One page extract, ready to be written as a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extract {
    /// The page: its cleaned address, its title and when it was read. The
    /// note's frontmatter, heading and file name are the clip's.
    pub page: Clip,
    pub kind: ExtractKind,
    /// The Markdown made from the page, without the note's head.
    pub body: String,
    /// How many blocks, links, tables or items the body holds.
    pub count: usize,
    /// Part of what the page gave was left out (over the size limits): the
    /// note ends with a line that says so.
    pub cut: bool,
}

impl Extract {
    /// Reads the JSON the `kind` script returned on the page `page` (a
    /// clip without a selection) and writes its Markdown.
    pub fn from_result(
        kind: ExtractKind,
        json: &str,
        page: Clip,
    ) -> std::result::Result<Extract, ExtractError> {
        if json.len() > MAX_EXTRACT_RESULT_BYTES {
            return Err(ExtractError::Unreadable("it is too big"));
        }
        let value: Value =
            serde_json::from_str(json).map_err(|_| ExtractError::Unreadable("it is not JSON"))?;
        let object = value
            .as_object()
            .ok_or(ExtractError::Unreadable("it is not an object"))?;
        if object.get("k").and_then(Value::as_str) != Some(kind.id()) {
            return Err(ExtractError::Unreadable("it is of another kind"));
        }
        match object.get("error") {
            None => {}
            Some(Value::String(error)) if error == "not-loaded" => return Err(ExtractError::NotLoaded),
            Some(_) => return Err(ExtractError::Unreadable("the script failed on this page")),
        }
        let mut body = Body {
            cut: object.get("cut").and_then(Value::as_bool).unwrap_or(false),
            ..Body::default()
        };
        match kind {
            ExtractKind::Text => text_body(object.get("b"), &mut body),
            ExtractKind::Links => links_body(object.get("l"), &mut body),
            ExtractKind::Table => tables_body(object.get("t"), &mut body),
            ExtractKind::List => list_body(object.get("i"), &mut body),
        }
        if body.count == 0 {
            return Err(ExtractError::Nothing(kind));
        }
        let page = Clip::new(page.url, page.title, "", page.clipped, page.offset_minutes);
        Ok(Extract {
            page,
            kind,
            body: body.text,
            count: body.count,
            cut: body.cut,
        })
    }

    /// The note: the clip's frontmatter with `extract:`, the `# title`
    /// heading, a link to the page, the body, and a last line when it was
    /// cut short. `\n` line endings, one trailing newline.
    pub fn to_markdown(&self) -> String {
        let mut out = self.page.head_markdown(Some(self.kind.id()));
        out.reserve(self.body.len() + 300);
        out.push_str(&markdown_link(&self.page.title, &self.page.url));
        out.push_str("\n\n");
        out.push_str(&self.body);
        out.push('\n');
        if self.cut {
            out.push('\n');
            out.push_str(CUT_LINE);
            out.push('\n');
        }
        out
    }

    /// The note's file name: the clip's, `YYYY-MM-DD <title>.md`.
    pub fn file_name(&self) -> String {
        self.page.file_name()
    }
}

impl Workspace {
    /// Saves `extract` as a new note in [`CLIPS_DIR`], the way
    /// [`Workspace::save_clip`] saves a clip (same name, a copy suffix when
    /// it is taken, never an overwrite), and returns its path. A page that
    /// is not `http`/`https` is refused before anything is written.
    pub fn save_extract(&self, extract: &Extract) -> Result<RelPath> {
        if !is_web_url(extract.page.url.trim()) {
            return Err(FsError::invalid(
                CLIPS_DIR,
                "only http and https pages can be extracted",
            ));
        }
        self.save_in_clips(&extract.file_name(), extract.to_markdown())
    }
}

/// The body as it is written: Markdown up to [`MAX_EXTRACT_BYTES`].
#[derive(Default)]
struct Body {
    text: String,
    count: usize,
    cut: bool,
}

impl Body {
    /// Adds `chunk` after `separator` (none at the start). False, and the
    /// body is marked cut, when it does not fit: the caller stops there.
    fn push(&mut self, separator: &str, chunk: &str) -> bool {
        let separator = if self.text.is_empty() { "" } else { separator };
        if self.text.len() + separator.len() + chunk.len() > MAX_EXTRACT_BYTES {
            self.cut = true;
            return false;
        }
        self.text.push_str(separator);
        self.text.push_str(chunk);
        true
    }
}

/// A piece of a block's text: plain text, or a link's text and address.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Run {
    Text(String),
    Link(String, String),
}

/// A string field of the page's JSON, cleaned of control characters, or
/// empty.
fn text_of(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).map(clean_text).unwrap_or_default()
}

/// Whether a field the scripts write as `0`/`1` (or a boolean) is set.
fn flag(object: &Map<String, Value>, key: &str) -> bool {
    match object.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        _ => false,
    }
}

/// `s` cut to `max` characters; `cut` is set when something went.
fn cap(s: String, max: usize, cut: &mut bool) -> String {
    match s.char_indices().nth(max) {
        Some((at, _)) => {
            *cut = true;
            s[..at].to_owned()
        }
        None => s,
    }
}

/// The address of a link as the note keeps it: cleaned of sign-ins and
/// tracking, and only an `http`/`https` address of a sane length.
fn web_address(url: &str) -> Option<String> {
    let url = url.trim();
    if url.chars().count() > MAX_URL_CHARS {
        return None;
    }
    let cleaned = clean_url(url).0;
    is_web_url(&cleaned).then_some(cleaned)
}

/// `[text](address)` with the text on one line and escaped as page text
/// (`|` too, so it can sit in a table), and the characters percent-encoded
/// that could end the address early or end a table cell. The address
/// stands in for an empty text.
fn link_markdown(text: &str, url: &str) -> String {
    let text = one_line(text);
    let label = if text.is_empty() { url } else { &text };
    let dest = url
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace(' ', "%20")
        .replace('|', "%7C");
    format!("[{}]({dest})", escape(label, &QUOTE_ESCAPES))
}

/// The runs of a JSON array of `[text]` and `[text, address]`, at most
/// `budget` characters of text in all.
fn read_runs(value: Option<&Value>, budget: usize, cut: &mut bool) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut left = budget;
    for run in value.and_then(Value::as_array).into_iter().flatten() {
        let Some(parts) = run.as_array() else {
            continue;
        };
        if left == 0 {
            *cut = true;
            break;
        }
        let text = cap(text_of(parts.first()), left, cut);
        left -= text.chars().count();
        let address = parts.get(1).and_then(Value::as_str).and_then(web_address);
        runs.push(match address {
            Some(url) => Run::Link(text, url),
            None => Run::Text(text),
        });
    }
    runs
}

/// The runs as Markdown, line breaks kept. Text is escaped; a link is
/// written as a link, and a `!` right before it is escaped so the two can
/// not make an image.
fn runs_markdown(runs: &[Run]) -> String {
    let mut out = String::new();
    for run in runs {
        match run {
            Run::Text(text) => out.push_str(&escape(text, &QUOTE_ESCAPES)),
            Run::Link(text, url) => {
                if out.ends_with('!') {
                    out.pop();
                    out.push_str("\\!");
                }
                out.push_str(&link_markdown(text, url));
            }
        }
    }
    out
}

/// The lines of some Markdown text: trimmed (so none is indented code),
/// blank ones left out.
fn plain_lines(markdown: &str) -> impl Iterator<Item = &str> {
    markdown.split('\n').map(str::trim).filter(|line| !line.is_empty())
}

/// [`plain_lines`], each made safe to start a line of a block
/// ([`line_start_escaped`]).
fn lines_of(markdown: &str) -> Vec<String> {
    plain_lines(markdown).map(line_start_escaped).collect()
}

/// A line of page text, escaped where it would start something of its own
/// at the start of a line: a quote (`>`), a list item (`-`, `+`, `*` or up
/// to nine digits and `.` or `)`, then a space or the end), a rule or a
/// heading underline (a line of only `-`, `*`, `_`, `=` or `+`), a code
/// fence (three `` ` `` or `~`). Anything else is kept as it is: `3.50` or
/// `-5` start nothing.
fn line_start_escaped(line: &str) -> String {
    let bytes = line.as_bytes();
    let Some(&first) = bytes.first() else {
        return String::new();
    };
    let space_after = |at: usize| bytes.get(at).is_none_or(|b| *b == b' ' || *b == b'\t');
    let only = |mark: u8| bytes.iter().all(|b| *b == mark || *b == b' ' || *b == b'\t');
    let starts_block = match first {
        b'>' => true,
        b'-' | b'+' | b'*' => space_after(1) || only(first),
        b'=' | b'_' => only(first),
        b'`' | b'~' => bytes.iter().take_while(|b| **b == first).count() >= 3,
        _ => false,
    };
    if starts_block {
        return format!("\\{line}");
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) && matches!(bytes.get(digits), Some(b'.' | b')')) && space_after(digits + 1) {
        return format!("{}\\{}", &line[..digits], &line[digits..]);
    }
    line.to_owned()
}

/// Every line of `chunk` as part of a Markdown quote.
fn quoted(chunk: &str) -> String {
    chunk
        .split('\n')
        .map(|line| if line.is_empty() { ">".to_owned() } else { format!("> {line}") })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A fenced code block for `code`, its fence longer than any run of
/// backticks inside, so the page's text can not close it. No info string:
/// the reader never runs it.
fn code_block(code: &str) -> String {
    let code = code.trim_end_matches(['\n', ' ', '\t']);
    let code = code.trim_start_matches('\n');
    let mut longest = 0;
    let mut run = 0;
    for c in code.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{code}\n{fence}")
}

// ------------------------------------------------------------------ tables

/// A table read from the page: its caption, and its rows as cells of
/// Markdown, the first marked when it is a header row.
struct TableRows {
    caption: String,
    header: Option<Vec<String>>,
    rows: Vec<Vec<String>>,
    columns: usize,
}

/// A cell's text as one line of Markdown: its lines joined with
/// [`CELL_BREAK`]. `|` is escaped with the rest of the page's text; no
/// line of a cell starts a block, so nothing more is.
fn cell_markdown(runs: &[Run]) -> String {
    plain_lines(&runs_markdown(runs)).collect::<Vec<_>>().join(CELL_BREAK)
}

fn read_table(object: &Map<String, Value>, cut: &mut bool) -> Option<TableRows> {
    let caption = cap(one_line(&text_of(object.get("cap"))), MAX_CELL_CHARS, cut);
    let mut header = None;
    let mut rows = Vec::new();
    let mut columns = 0;
    for (index, row) in object
        .get("r")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(row) = row.as_object() else {
            continue;
        };
        let mut cells: Vec<String> = Vec::new();
        for cell in row.get("c").and_then(Value::as_array).into_iter().flatten() {
            if cells.len() == MAX_COLUMNS {
                *cut = true;
                break;
            }
            cells.push(cell_markdown(&read_runs(Some(cell), MAX_CELL_CHARS, cut)));
        }
        if cells.is_empty() {
            continue;
        }
        columns = columns.max(cells.len());
        // Only a first row can be the header a Markdown table has.
        if index == 0 && flag(row, "h") {
            header = Some(cells);
        } else {
            rows.push(cells);
        }
    }
    let has_text = header.iter().chain(&rows).flatten().any(|cell| !cell.is_empty());
    (columns > 0 && has_text).then_some(TableRows {
        caption,
        header,
        rows,
        columns,
    })
}

/// One row of a Markdown table, padded to `columns` cells.
fn table_line(cells: &[String], columns: usize) -> String {
    let mut line = String::from("|");
    for index in 0..columns {
        let cell = cells.get(index).map(String::as_str).unwrap_or("");
        line.push(' ');
        line.push_str(cell);
        line.push_str(" |");
    }
    line
}

impl TableRows {
    /// The caption (as a paragraph), the header row (empty cells when the
    /// page marked none) and the line under it.
    fn head(&self) -> String {
        let mut out = String::new();
        if !self.caption.is_empty() {
            let caption = lines_of(&escape(&self.caption, &QUOTE_ESCAPES)).join(" ");
            out.push_str(&caption);
            out.push_str("\n\n");
        }
        let empty = Vec::new();
        out.push_str(&table_line(self.header.as_ref().unwrap_or(&empty), self.columns));
        out.push('\n');
        out.push_str(&table_line(&vec!["---".to_owned(); self.columns], self.columns));
        out
    }

    fn row_lines(&self) -> impl Iterator<Item = String> + '_ {
        self.rows.iter().map(|row| table_line(row, self.columns))
    }
}

// ------------------------------------------------------------------- kinds

/// The article: `{"t":"h","l":2,"x":runs}`, `{"t":"p","x":runs}`,
/// `{"t":"li","o":0,"d":0,"x":runs}`, `{"t":"pre","s":"code"}` and
/// `{"t":"table","cap":"","r":rows}`, each with `"q":1` inside a quote.
fn text_body(blocks: Option<&Value>, body: &mut Body) {
    // The last block written: whether it was a list item, its depth, and
    // whether it was quoted.
    let mut last: Option<(bool, usize, bool)> = None;
    for block in blocks.and_then(Value::as_array).into_iter().flatten() {
        let Some(object) = block.as_object() else {
            continue;
        };
        let quote = flag(object, "q");
        let mut cut = false;
        let mut item_depth = None;
        let chunk = match object.get("t").and_then(Value::as_str) {
            Some("h") => {
                let level = object.get("l").and_then(Value::as_u64).unwrap_or(2).clamp(1, 6);
                let runs = read_runs(object.get("x"), MAX_BLOCK_CHARS, &mut cut);
                let text = one_line(&runs_markdown(&runs));
                if text.is_empty() {
                    continue;
                }
                // The note's own title is its only first-level heading.
                let level = (level as usize + 1).min(6);
                format!("{} {text}", "#".repeat(level))
            }
            Some("p") => {
                let runs = read_runs(object.get("x"), MAX_BLOCK_CHARS, &mut cut);
                lines_of(&runs_markdown(&runs)).join("\n")
            }
            Some("li") => {
                let runs = read_runs(object.get("x"), MAX_BLOCK_CHARS, &mut cut);
                let lines = lines_of(&runs_markdown(&runs));
                if lines.is_empty() {
                    continue;
                }
                // A list starts at the left: an item can be one deeper
                // than the item before it, and no more.
                let room = match last {
                    Some((true, depth, was_quoted)) if was_quoted == quote => depth + 1,
                    _ => 0,
                };
                let depth = (object.get("d").and_then(Value::as_u64).unwrap_or(0) as usize)
                    .min(room)
                    .min(MAX_DEPTH);
                item_depth = Some(depth);
                let marker = if flag(object, "o") { "1." } else { "-" };
                let indent = " ".repeat(4 * depth);
                let inner = " ".repeat(4 * depth + marker.len() + 1);
                let mut chunk = format!("{indent}{marker} {}", lines[0]);
                for line in &lines[1..] {
                    chunk.push('\n');
                    chunk.push_str(&inner);
                    chunk.push_str(line);
                }
                chunk
            }
            Some("pre") => {
                let code = cap(text_of(object.get("s")), MAX_BLOCK_CHARS, &mut cut);
                if code.trim().is_empty() {
                    continue;
                }
                code_block(&code)
            }
            Some("table") => match read_table(object, &mut cut) {
                Some(table) => {
                    let mut chunk = table.head();
                    for line in table.row_lines() {
                        chunk.push('\n');
                        chunk.push_str(&line);
                    }
                    chunk
                }
                None => continue,
            },
            _ => continue,
        };
        if chunk.is_empty() {
            continue;
        }
        let chunk = if quote { quoted(&chunk) } else { chunk };
        let separator = match last {
            Some((true, _, was_quoted)) if item_depth.is_some() && was_quoted == quote => "\n",
            Some((_, _, true)) if quote => "\n>\n",
            _ => "\n\n",
        };
        if !body.push(separator, &chunk) {
            return;
        }
        body.cut |= cut;
        body.count += 1;
        last = Some((item_depth.is_some(), item_depth.unwrap_or(0), quote));
    }
}

/// Every link: `[["text","address"], ...]`, one list item each. Links that
/// are the same once cleaned are written once.
fn links_body(links: Option<&Value>, body: &mut Body) {
    let mut seen = HashSet::new();
    for link in links.and_then(Value::as_array).into_iter().flatten() {
        let Some(parts) = link.as_array() else {
            continue;
        };
        let Some(url) = parts.get(1).and_then(Value::as_str).and_then(web_address) else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let mut cut = false;
        let text = cap(text_of(parts.first()), MAX_CELL_CHARS, &mut cut);
        let line = format!("- {}", link_markdown(&text, &url));
        if !body.push("\n", &line) {
            return;
        }
        body.cut |= cut;
        body.count += 1;
    }
}

/// The tables: `[{"cap":"","r":[{"h":1,"c":[runs, ...]}, ...]}, ...]`,
/// each a Markdown table cut row by row when the body is full.
fn tables_body(tables: Option<&Value>, body: &mut Body) {
    for table in tables.and_then(Value::as_array).into_iter().flatten() {
        let Some(object) = table.as_object() else {
            continue;
        };
        let mut cut = false;
        let Some(table) = read_table(object, &mut cut) else {
            continue;
        };
        if !body.push("\n\n", &table.head()) {
            return;
        }
        body.cut |= cut;
        body.count += 1;
        for line in table.row_lines() {
            if !body.push("\n", &line) {
                return;
            }
        }
    }
}

/// The picked items: `[{"s":["line", ...],"h":"address","t":"link text"},
/// ...]`, one list item each with its lines under each other. The link's
/// text, where a line holds it, becomes the link; else the first line is
/// (the address, when the item has no line).
fn list_body(items: Option<&Value>, body: &mut Body) {
    for item in items.and_then(Value::as_array).into_iter().flatten() {
        let Some(object) = item.as_object() else {
            continue;
        };
        let mut cut = false;
        let mut lines: Vec<String> = Vec::new();
        for line in object.get("s").and_then(Value::as_array).into_iter().flatten() {
            if lines.len() == MAX_ITEM_LINES {
                cut = true;
                break;
            }
            let line = one_line(&cap(text_of(Some(line)), MAX_LINE_CHARS, &mut cut));
            if !line.is_empty() {
                lines.push(line);
            }
        }
        let url = object.get("h").and_then(Value::as_str).and_then(web_address);
        let link_text = one_line(&cap(text_of(object.get("t")), MAX_LINE_CHARS, &mut cut));
        let mut linked = false;
        let mut rendered: Vec<String> = Vec::new();
        for line in &lines {
            let markdown = match &url {
                Some(url) if !linked && !link_text.is_empty() && line.contains(&link_text) => {
                    linked = true;
                    let at = line.find(&link_text).unwrap_or(0);
                    runs_markdown(&[
                        Run::Text(line[..at].to_owned()),
                        Run::Link(link_text.clone(), url.clone()),
                        Run::Text(line[at + link_text.len()..].to_owned()),
                    ])
                }
                _ => escape(line, &QUOTE_ESCAPES),
            };
            rendered.push(line_start_escaped(&markdown));
        }
        if let Some(url) = &url
            && !linked
        {
            let link = link_markdown(lines.first().map(String::as_str).unwrap_or(""), url);
            match rendered.first_mut() {
                Some(first) => *first = link,
                None => rendered.push(link),
            }
        }
        let Some((first, rest)) = rendered.split_first() else {
            continue;
        };
        let mut chunk = format!("- {first}");
        for line in rest {
            chunk.push_str("\n  ");
            chunk.push_str(line);
        }
        if !body.push("\n", &chunk) {
            return;
        }
        body.cut |= cut;
        body.count += 1;
    }
}

#[cfg(test)]
mod tests;
