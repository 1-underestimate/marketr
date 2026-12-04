//! How a post did, as the user writes it down: a Markdown table at the end
//! of the post's file. No platform is asked and no page is read: the user
//! looks at each platform's own screen and copies a few numbers.
//!
//! ```markdown
//! ## Results
//! | date | platform | views | likes | comments | shares |
//! |---|---|---|---|---|---|
//! | 2026-12-06 | x | 1200 | 34 | 3 | 5 |
//! ```
//!
//! Read leniently ([`read`]): header names in any case and with spaces
//! around them; `date` and `platform` are required, and every other column
//! is a number column, whatever its name. A cell may be empty, `1200`,
//! `1,200`, `1 200`, `1.2k` or `3m`. A row that can not be read (a bad day,
//! a wrong number of cells, a cell that is not a number) is counted and
//! stays in the file as it is. The newest row of a platform holds its
//! numbers now ([`Results::newest`]).
//!
//! Written only a row at a time ([`PostFile::with_result`]): one line goes
//! into the table and nothing else of the file changes. A section whose
//! table can not be read is never written to: it needs fixing by hand.
//!
//! [`csv_line`] and [`Workspace::create_results_csv`] write results out for
//! a spreadsheet.

use std::fmt;
use std::fs;
use std::ops::Range;

use super::{Day, PostFile};
use crate::error::{FsError, Result};
use crate::path::RelPath;
use crate::text_file::{LineEnding, TextFile};
use crate::workspace::{MAX_COPY_ATTEMPTS, Workspace};

/// The heading of the section that holds the table.
pub const RESULTS_HEADING: &str = "Results";
/// The number columns the app knows by name, in the order it shows them.
pub const KNOWN_COLUMNS: [&str; 6] = ["views", "likes", "comments", "shares", "saves", "clicks"];
/// The number columns of a table the app starts.
pub const NEW_TABLE_COLUMNS: [&str; 4] = ["views", "likes", "comments", "shares"];
/// The column of the day a row's numbers were read.
const DATE_COLUMN: &str = "date";
/// The column of the platform a row is about.
const PLATFORM_COLUMN: &str = "platform";

/// The folder exports are written to, relative to the workspace root.
pub const EXPORTS_DIR: &str = "exports";

// --- Numbers ----------------------------------------------------------------

/// Thousandths in a unit: numbers are kept exactly to three decimals.
const MILLI: u64 = 1000;
/// Most digits before the point a number may have.
const MAX_WHOLE_DIGITS: usize = 15;
/// Most digits after the point a number may have.
const MAX_FRACTION_DIGITS: usize = 6;

/// A number of the table, not below zero. Kept in thousandths, so a count
/// is exact, `1.2k` is 1200 and a rate like `4.5` stays 4.5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Number(u64);

impl Number {
    /// The whole number `n`.
    pub fn whole(n: u64) -> Number {
        Number(n.saturating_mul(MILLI))
    }

    /// A cell's number: digits with an optional `.` and decimals; `,` or a
    /// space between groups of three digits (`1,200`, `12 345`); `k` or `m`
    /// at the end for thousands or millions (`1.2k`). Spaces around it do
    /// not matter. `None` for anything else, an empty cell too.
    pub fn parse(text: &str) -> Option<Number> {
        let text = text.trim();
        let (body, scale): (&str, u128) = match text.chars().last()? {
            'k' | 'K' => (&text[..text.len() - 1], 1_000),
            'm' | 'M' => (&text[..text.len() - 1], 1_000_000),
            _ => (text, 1),
        };
        let body = body.trim_end();
        let (whole, fraction) = match body.split_once('.') {
            Some((whole, fraction)) => (whole, fraction),
            None => (body, ""),
        };
        let whole = ungroup(whole)?;
        if whole.len() > MAX_WHOLE_DIGITS
            || fraction.len() > MAX_FRACTION_DIGITS
            || !fraction.bytes().all(|b| b.is_ascii_digit())
            || (body.contains('.') && fraction.is_empty())
        {
            return None;
        }
        let digits: u128 = format!("{whole}{fraction}").parse().ok()?;
        let divisor = 10u128.pow(u32::try_from(fraction.len()).ok()?);
        // To thousandths, half up.
        let scaled = digits.checked_mul(scale * u128::from(MILLI))?;
        let milli = (scaled + divisor / 2) / divisor;
        u64::try_from(milli).ok().map(Number)
    }

    /// The sum; the largest number there is when it would not fit.
    pub fn saturating_add(self, other: Number) -> Number {
        Number(self.0.saturating_add(other.0))
    }

    /// As a float, for drawing.
    pub fn as_f64(self) -> f64 {
        self.0 as f64 / MILLI as f64
    }

    /// For the screen: thousands separated by `,` (`1,200`, `4.5`).
    pub fn grouped(self) -> String {
        let whole = self.0 / MILLI;
        let digits = whole.to_string();
        let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 4);
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out.push_str(&self.decimals());
        out
    }

    /// `.5`, `.25`: the decimals with their point, none for a whole number.
    fn decimals(self) -> String {
        match self.0 % MILLI {
            0 => String::new(),
            part => format!(".{}", format!("{part:03}").trim_end_matches('0')),
        }
    }
}

impl fmt::Display for Number {
    /// Plain, as the file and a CSV write it: `1200`, `4.5`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.0 / MILLI, self.decimals())
    }
}

/// The digits of a whole part written with or without separators between
/// groups of three; `None` if it is not that.
fn ungroup(text: &str) -> Option<String> {
    let separator = |c: char| matches!(c, ',' | ' ' | '\u{a0}' | '\u{2009}' | '\u{202f}');
    let groups: Vec<&str> = text.split(separator).collect();
    if groups
        .iter()
        .any(|group| group.is_empty() || !group.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    if groups.len() > 1 && (groups[0].len() > 3 || groups[1..].iter().any(|group| group.len() != 3)) {
        return None;
    }
    Some(groups.concat())
}

// --- Reading ----------------------------------------------------------------

/// What the post's results section holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Table {
    /// No `## Results` section, or one without a table: no results yet.
    #[default]
    None,
    /// A table the app reads (its rows may still be unreadable one by one).
    Readable,
    /// A table whose header or the line under it can not be read: nothing
    /// of it is read, and the app adds nothing to it.
    Unreadable,
}

/// One row of the table: a platform's numbers on a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultRow {
    pub date: Day,
    /// The platform's id as the list of platforms has it; one the list
    /// does not know, as written.
    pub platform: String,
    /// One per number column ([`Results::columns`]); `None` for an empty
    /// cell.
    pub values: Vec<Option<Number>>,
}

/// How a post did, as its `## Results` table says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub table: Table,
    /// The number columns, named as the header names them, in its order.
    pub columns: Vec<String>,
    /// The rows read, in the order of the file.
    pub rows: Vec<ResultRow>,
    /// Rows of the section that could not be read. They stay in the file
    /// as they are.
    pub unreadable: usize,
}

impl Results {
    /// Whether no row was read: "no results" is a state of its own, not
    /// zeros.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The number column named `name` (case does not matter).
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.eq_ignore_ascii_case(name))
    }

    /// `row`'s number in the column `name`.
    pub fn value(&self, row: &ResultRow, name: &str) -> Option<Number> {
        row.values.get(self.column(name)?).copied().flatten()
    }

    /// Each platform's numbers now: its row with the newest day, and of two
    /// rows of the same day the later in the file. In the order the
    /// platforms first appear.
    pub fn newest(&self) -> Vec<&ResultRow> {
        let mut out: Vec<&ResultRow> = Vec::new();
        for row in &self.rows {
            match out.iter_mut().find(|kept| kept.platform.eq_ignore_ascii_case(&row.platform)) {
                Some(kept) => {
                    if row.date >= kept.date {
                        *kept = row;
                    }
                }
                None => out.push(row),
            }
        }
        out
    }

    /// [`Results::newest`] of `platform` only, or of every platform.
    pub fn newest_on(&self, platform: Option<&str>) -> Vec<&ResultRow> {
        let mut rows = self.newest();
        if let Some(platform) = platform {
            rows.retain(|row| row.platform.eq_ignore_ascii_case(platform));
        }
        rows
    }

    /// The column `name` summed over the platforms' numbers now (`platform`
    /// only, or every one). `None` when none of them has a number there.
    pub fn total(&self, name: &str, platform: Option<&str>) -> Option<Number> {
        self.newest_on(platform)
            .into_iter()
            .filter_map(|row| self.value(row, name))
            .reduce(Number::saturating_add)
    }

    /// The number columns a new row offers a field for: the known ones the
    /// table has, or a new table's. None while the table can not be read.
    pub fn fields(&self) -> Vec<String> {
        match self.table {
            Table::None => NEW_TABLE_COLUMNS.iter().map(|name| (*name).to_owned()).collect(),
            Table::Readable => self
                .columns
                .iter()
                .filter(|column| KNOWN_COLUMNS.iter().any(|known| known.eq_ignore_ascii_case(column)))
                .cloned()
                .collect(),
            Table::Unreadable => Vec::new(),
        }
    }

    /// Whether a row can be added (the table is not one to fix by hand).
    pub fn can_add(&self) -> bool {
        self.table != Table::Unreadable
    }
}

/// The header of a table the app can read.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Header {
    /// Cells in a row.
    width: usize,
    date: usize,
    platform: usize,
    /// The number columns: where, and their names as written.
    numbers: Vec<(usize, String)>,
}

impl Header {
    /// The header of a table the app starts.
    fn new_table() -> Header {
        Header {
            width: 2 + NEW_TABLE_COLUMNS.len(),
            date: 0,
            platform: 1,
            numbers: NEW_TABLE_COLUMNS
                .iter()
                .enumerate()
                .map(|(i, name)| (i + 2, (*name).to_owned()))
                .collect(),
        }
    }

    /// The header line and the line under it, as the app writes them.
    fn lines(&self) -> String {
        let mut names = vec![String::new(); self.width];
        names[self.date] = DATE_COLUMN.to_owned();
        names[self.platform] = PLATFORM_COLUMN.to_owned();
        for (at, name) in &self.numbers {
            names[*at] = name.clone();
        }
        let header: String = names.iter().map(|name| format!(" {name} |")).collect();
        format!("|{header}\n|{}\n", "---|".repeat(self.width))
    }
}

/// The results in `text`, a `## Results` section's lines after its heading.
/// Never panics.
pub(super) fn read(text: &str, platforms: &[(&str, &str)]) -> Results {
    let lines: Vec<&str> = line_ranges(text, 0..text.len())
        .into_iter()
        .map(|range| &text[range])
        .collect();
    let Some((start, end)) = table_lines(&lines) else {
        return Results::default();
    };
    // Lines after the table that look like rows: rows the table lost.
    let strays = lines[end..]
        .iter()
        .filter(|line| line.trim_start().starts_with('|'))
        .count();
    let Some(header) = read_header(lines[start], lines.get(start + 1).copied()) else {
        let delimiter = lines.get(start + 1).is_some_and(|line| is_delimiter_row(line));
        let rows = (end - start - 1).saturating_sub(usize::from(delimiter));
        return Results {
            table: Table::Unreadable,
            unreadable: rows + strays,
            ..Results::default()
        };
    };
    let mut results = Results {
        table: Table::Readable,
        columns: header.numbers.iter().map(|(_, name)| name.clone()).collect(),
        rows: Vec::new(),
        unreadable: strays,
    };
    for line in &lines[start + 2..end] {
        match read_row(line, &header, platforms) {
            Some(row) => results.rows.push(row),
            None => results.unreadable += 1,
        }
    }
    results
}

/// The byte ranges of the lines of `text[range]`, without their line
/// breaks. A line break at the end starts no line.
fn line_ranges(text: &str, range: Range<usize>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = range.start;
    while at < range.end {
        match text[at..range.end].find('\n') {
            Some(i) => {
                out.push(at..at + i);
                at += i + 1;
            }
            None => {
                out.push(at..range.end);
                at = range.end;
            }
        }
    }
    out
}

/// The table among `lines`: its first line (the first with a `|`) and the
/// line after its last (the first blank line or line without a `|` after
/// it).
fn table_lines(lines: &[&str]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|line| line.contains('|'))?;
    let mut end = start + 1;
    while end < lines.len() && !lines[end].trim().is_empty() && lines[end].contains('|') {
        end += 1;
    }
    Some((start, end))
}

/// A table line's cells, trimmed: the `|` at either end is optional, and
/// `\|` is a `|` inside a cell.
fn split_cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = match line.strip_suffix('|') {
        Some(rest) if !rest.ends_with('\\') => rest,
        _ => line,
    };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => cells.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    cells.push(cell);
    cells.into_iter().map(|cell| cell.trim().to_owned()).collect()
}

/// Whether a cell of the line under the header is one: dashes, with a
/// colon at either end for the alignment.
fn is_delimiter_cell(cell: &str) -> bool {
    let inner = cell.strip_prefix(':').unwrap_or(cell);
    let inner = inner.strip_suffix(':').unwrap_or(inner);
    !inner.is_empty() && inner.bytes().all(|b| b == b'-')
}

fn is_delimiter_row(line: &str) -> bool {
    line.contains('|') && split_cells(line).iter().all(|cell| is_delimiter_cell(cell))
}

/// The header, if the app can read it: under it a delimiter row of as many
/// cells; every name there, none twice (case aside); `date` and `platform`
/// among them.
fn read_header(line: &str, delimiter: Option<&str>) -> Option<Header> {
    let names = split_cells(line);
    let delimiter = split_cells(delimiter?);
    if delimiter.len() != names.len() || !delimiter.iter().all(|cell| is_delimiter_cell(cell)) {
        return None;
    }
    if names.iter().any(String::is_empty) {
        return None;
    }
    for (i, name) in names.iter().enumerate() {
        if names[..i].iter().any(|other| other.eq_ignore_ascii_case(name)) {
            return None;
        }
    }
    let find = |wanted: &str| names.iter().position(|name| name.eq_ignore_ascii_case(wanted));
    let (date, platform) = (find(DATE_COLUMN)?, find(PLATFORM_COLUMN)?);
    let numbers = names
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != date && *i != platform)
        .map(|(i, name)| (i, name.clone()))
        .collect();
    Some(Header {
        width: names.len(),
        date,
        platform,
        numbers,
    })
}

/// A row, if it reads: as many cells as the header, a day, a platform and
/// a number or nothing in each number cell.
fn read_row(line: &str, header: &Header, platforms: &[(&str, &str)]) -> Option<ResultRow> {
    let cells = split_cells(line);
    if cells.len() != header.width {
        return None;
    }
    let date = Day::parse(&cells[header.date])?;
    let platform = cells[header.platform].trim();
    if platform.is_empty() {
        return None;
    }
    let platform = platforms
        .iter()
        .find(|(id, name)| id.eq_ignore_ascii_case(platform) || name.eq_ignore_ascii_case(platform))
        .map_or_else(|| platform.to_owned(), |(id, _)| (*id).to_owned());
    let mut values = Vec::with_capacity(header.numbers.len());
    for (at, _) in &header.numbers {
        let cell = cells[*at].trim();
        values.push(if cell.is_empty() { None } else { Some(Number::parse(cell)?) });
    }
    Some(ResultRow { date, platform, values })
}

// --- Writing ----------------------------------------------------------------

/// A row the user adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewResult {
    pub date: Day,
    /// The platform's id.
    pub platform: String,
    /// The numbers typed, by column name (case does not matter). A number
    /// column of the table not named here gets an empty cell.
    pub values: Vec<(String, Number)>,
}

/// Why a row was not added. Nothing was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddError {
    /// The section's table can not be read: it needs fixing by hand.
    Unreadable,
    /// A number for a column the table does not have.
    NoColumn(String),
    /// No platform, or one with a line break in it.
    BadPlatform,
}

impl fmt::Display for AddError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddError::Unreadable => write!(f, "The results table of this post needs fixing by hand."),
            AddError::NoColumn(name) => write!(f, "The results table has no column {name}."),
            AddError::BadPlatform => write!(f, "A row of results needs a platform."),
        }
    }
}

impl std::error::Error for AddError {}

impl AddError {
    /// Why, as a file error says it.
    fn reason(&self) -> &'static str {
        match self {
            AddError::Unreadable => "its results table needs fixing by hand",
            AddError::NoColumn(_) => "its results table has no such column",
            AddError::BadPlatform => "a row of results needs a platform",
        }
    }
}

impl PostFile {
    /// How the post did, as its file says.
    pub fn results(&self) -> &Results {
        &self.post.results
    }

    /// The file's text with `new` added to its results, and nothing else
    /// changed, byte for byte:
    ///
    /// - the row goes in after the table's last row, with an empty cell for
    ///   each number column `new` does not name;
    /// - a file without a `## Results` section gets one at its very end:
    ///   a blank line, the heading, a new table's header and the row;
    /// - a section without a table gets the table after its last line of
    ///   text (after the heading when it has none);
    /// - a file that did not end with a line break still does not.
    ///
    /// Refused when the section's table can not be read: it needs fixing
    /// by hand.
    pub fn with_result(&self, new: &NewResult) -> std::result::Result<String, AddError> {
        let text = &self.text;
        let Some(section) = self.sections.iter().find(|section| section.results) else {
            let block = format!("## {RESULTS_HEADING}\n{}", table_block(new)?);
            return Ok(append_block(text, &block));
        };
        let lines = line_ranges(text, section.text.clone());
        let strs: Vec<&str> = lines.iter().map(|range| &text[range.clone()]).collect();
        match table_lines(&strs) {
            Some((start, end)) => {
                let header = read_header(strs[start], strs.get(start + 1).copied()).ok_or(AddError::Unreadable)?;
                let row = row_line(&header, new)?;
                Ok(insert_after_line(text, lines[end - 1].end, &format!("{row}\n"), false))
            }
            None => {
                let block = table_block(new)?;
                match lines.iter().rposition(|range| !text[range.clone()].trim().is_empty()) {
                    // A blank line between the section's text and the table.
                    Some(last) => Ok(insert_after_line(text, lines[last].end, &format!("\n{block}"), true)),
                    None => Ok(insert_after_heading(text, section.text.start, &block)),
                }
            }
        }
    }
}

/// A new table holding `new`: the header, the line under it and the row,
/// each ending with a line break.
fn table_block(new: &NewResult) -> std::result::Result<String, AddError> {
    let header = Header::new_table();
    let row = row_line(&header, new)?;
    Ok(format!("{}{row}\n", header.lines()))
}

/// `new` as a line of a table with `header`, without its line break.
fn row_line(header: &Header, new: &NewResult) -> std::result::Result<String, AddError> {
    let platform = new.platform.trim();
    if platform.is_empty() || platform.chars().any(char::is_control) {
        return Err(AddError::BadPlatform);
    }
    if let Some((name, _)) = new
        .values
        .iter()
        .find(|(name, _)| !header.numbers.iter().any(|(_, column)| column.eq_ignore_ascii_case(name)))
    {
        return Err(AddError::NoColumn(name.clone()));
    }
    let mut cells = vec![String::new(); header.width];
    cells[header.date] = new.date.to_string();
    cells[header.platform] = platform.replace('|', "\\|");
    for (at, column) in &header.numbers {
        if let Some((_, value)) = new.values.iter().find(|(name, _)| name.eq_ignore_ascii_case(column)) {
            cells[*at] = value.to_string();
        }
    }
    let mut line = String::from("|");
    for cell in cells {
        if cell.is_empty() {
            line.push_str(" |");
        } else {
            line.push(' ');
            line.push_str(&cell);
            line.push_str(" |");
        }
    }
    Ok(line)
}

/// `text` with `block` (lines, each ending with a line break) after its
/// last line, with a blank line before it.
fn append_block(text: &str, block: &str) -> String {
    let mut out = String::with_capacity(text.len() + block.len() + 2);
    out.push_str(text);
    let final_break = text.ends_with('\n');
    if !final_break {
        out.push('\n');
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(block);
    if !final_break {
        out.pop();
    }
    out
}

/// `text` with `block` (lines, each ending with a line break) after the
/// line that ends at `line_end` (its line break, or the end of the text).
/// With `spaced`, a blank line keeps it apart from what follows when that
/// is not blank. A text that did not end with a line break still does not.
fn insert_after_line(text: &str, line_end: usize, block: &str, spaced: bool) -> String {
    let mut out = String::with_capacity(text.len() + block.len() + 2);
    if line_end < text.len() {
        out.push_str(&text[..=line_end]);
        out.push_str(block);
        let rest = &text[line_end + 1..];
        if spaced && !rest.is_empty() && !rest.starts_with('\n') {
            out.push('\n');
        }
        out.push_str(rest);
    } else {
        out.push_str(text);
        out.push('\n');
        out.push_str(block);
        out.pop();
    }
    out
}

/// `text` with `block` right after a heading whose line ends just before
/// `after` (the start of the section's text).
fn insert_after_heading(text: &str, after: usize, block: &str) -> String {
    if after >= text.len() && !text.ends_with('\n') {
        // The heading is the file's last line, without a line break.
        let mut out = format!("{text}\n{block}");
        out.pop();
        return out;
    }
    let mut out = String::with_capacity(text.len() + block.len() + 1);
    out.push_str(&text[..after]);
    out.push_str(block);
    let rest = &text[after..];
    if !rest.is_empty() && !rest.starts_with('\n') {
        out.push('\n');
    }
    out.push_str(rest);
    out
}

impl Workspace {
    /// Adds `new` to the results of the post at `path` and saves it: one
    /// line of the file changes ([`PostFile::with_result`]). Returns the
    /// post's results as saved.
    ///
    /// Refused (`InvalidOperation`) when the file is not a post or its
    /// results table needs fixing by hand; a change made on disk between
    /// the read and the save is not overwritten ([`FsError::Conflict`]).
    /// The file keeps its line ends and BOM.
    pub fn add_post_result(&self, path: &RelPath, new: &NewResult, platforms: &[(&str, &str)]) -> Result<Results> {
        let file = self.read_text(path)?;
        let parsed = PostFile::parse(&file.text, platforms)
            .ok_or_else(|| FsError::invalid(path.label(), "the file is not a post"))?;
        let text = parsed
            .with_result(new)
            .map_err(|error| FsError::invalid(path.label(), error.reason()))?;
        let results = PostFile::parse(&text, platforms)
            .map(|saved| saved.post.results)
            .unwrap_or_default();
        let mut out = file.clone();
        out.text = text;
        self.write_text(path, &out, Some(&file.stamp))?;
        Ok(results)
    }

    /// Writes `csv` (lines ending with `\n`) as a new file
    /// `exports/analytics-<day>.csv` and returns its path; a taken name
    /// gets `-2`, `-3`: no file is ever overwritten. The file starts with a
    /// byte-order mark and ends its lines with CRLF, so a spreadsheet on
    /// any system reads it as UTF-8. The name is reserved by creating an
    /// empty file, which is then replaced atomically with the text.
    pub fn create_results_csv(&self, day: Day, csv: &str) -> Result<RelPath> {
        let dir = RelPath::new(EXPORTS_DIR)?;
        self.create_dir_all(&dir)?;
        let stem = format!("analytics-{day}");
        let mut reserved = None;
        for n in 1..=MAX_COPY_ATTEMPTS {
            let name = if n == 1 { format!("{stem}.csv") } else { format!("{stem}-{n}.csv") };
            match self.create_file(EXPORTS_DIR, &name) {
                Ok(rel) => {
                    reserved = Some(rel);
                    break;
                }
                Err(FsError::AlreadyExists(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        let rel = reserved.ok_or_else(|| FsError::AlreadyExists(format!("{EXPORTS_DIR}/{stem}.csv")))?;
        let mut file = TextFile::new(csv);
        file.bom = true;
        file.line_ending = LineEnding::CrLf;
        let empty = TextFile::new("").stamp;
        if let Err(e) = self.write_text(&rel, &file, Some(&empty)) {
            // Remove the placeholder, but only while it is still the empty
            // file this call made.
            if let Ok(Some(now)) = self.stamp(&rel)
                && now.same_content(&empty)
                && let Ok(abs) = self.resolve(rel.as_str())
            {
                let _ = fs::remove_file(abs);
            }
            return Err(e);
        }
        Ok(rel)
    }
}

// --- CSV --------------------------------------------------------------------

/// One line of a CSV, ending with `\n` (the file turns it into CRLF): each
/// cell quoted when it holds a comma, a quote or a line break, a quote
/// doubled inside. A cell that starts with `=`, `+`, `-`, `@`, a tab or a
/// carriage return gets a `'` before it, so a spreadsheet shows it as text
/// instead of running it as a formula.
pub fn csv_line<S: AsRef<str>>(cells: &[S]) -> String {
    let mut out = String::new();
    for (i, cell) in cells.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&csv_cell(cell.as_ref()));
    }
    out.push('\n');
    out
}

fn csv_cell(cell: &str) -> String {
    let guarded = if cell.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{cell}")
    } else {
        cell.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

#[cfg(test)]
mod tests;
