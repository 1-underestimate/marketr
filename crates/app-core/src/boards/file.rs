//! A board as JSON, and the board file in the workspace.
//!
//! Reading keeps what it does not understand: an item of an unknown type or
//! a malformed one stays in its place as the very text it was, and fields
//! this version does not know are written back with the rest.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use serde_json::value::RawValue;

use super::shapes::{clean_path, fits};
use super::{
    BOARDS_DIR, Board, Card, Color, DEFAULT_BOARD, Extra, Figure, Item, Line, MAX_COORD, MAX_EXTENT,
    MAX_ID, MIN_EXTENT, Picture, Pos, Shape, Slot, Stroke, Text,
};
use crate::error::{FsError, Result};
use crate::name::{natural_cmp, validate_name};
use crate::path::RelPath;
use crate::text_file::{FileStamp, TextFile};
use crate::workspace::{EntryKind, Workspace};

/// The shape of the file this version writes.
pub const BOARD_VERSION: u32 = 1;

/// Why a file is not opened as a board.
const NOT_JSON: &str = "the file is not valid JSON";
const NOT_A_BOARD: &str = "the file is not a board (it has no list of items)";
const NEWER: &str = "the board is from a newer version of the app";

/// The fields of a JSON object, each as the text it was.
type Fields = BTreeMap<String, Box<RawValue>>;

impl Board {
    /// Reads a board file. `Err` (a reason) when the text is not JSON or is
    /// not an object with a list of `items`; such a file must not be
    /// written over. A `version` above [`BOARD_VERSION`] (or one that is
    /// not a number) opens read-only.
    pub fn from_json(text: &str) -> Result<Board, &'static str> {
        // Valid JSON of another shape is told from text that is not JSON.
        let mut fields: Fields = match serde_json::from_str(text) {
            Ok(fields) => fields,
            Err(_) if serde_json::from_str::<Box<RawValue>>(text).is_ok() => {
                return Err(NOT_A_BOARD);
            }
            Err(_) => return Err(NOT_JSON),
        };
        let items: Vec<Box<RawValue>> = fields
            .remove("items")
            .and_then(|items| serde_json::from_str(items.get()).ok())
            .ok_or(NOT_A_BOARD)?;
        let read_only = match fields.remove("version") {
            None => false,
            Some(version) => !serde_json::from_str::<f64>(version.get())
                .is_ok_and(|version| version <= f64::from(BOARD_VERSION)),
        };
        let saved_next = take_id(&mut fields, "next_id");

        let read: Vec<Result<Draft, Box<RawValue>>> = items.into_iter().map(read_item).collect();
        // The ids of kept items cannot change, so they are claimed first.
        let mut taken: HashSet<u64> = read
            .iter()
            .filter_map(|item| item.as_ref().err())
            .filter_map(|raw| id_of(raw.get()))
            .collect();
        // Fresh ones come after every id in the file.
        let largest = read
            .iter()
            .filter_map(|item| item.as_ref().ok()?.id)
            .chain(taken.iter().copied())
            .max()
            .unwrap_or(0);
        let mut board = Board {
            slots: Vec::with_capacity(read.len()),
            next_id: saved_next.unwrap_or(1).max(largest.saturating_add(1)),
            extra: extra(fields),
            read_only,
        };
        // Each id goes to the first item that has it.
        let claimed: Vec<Option<u64>> = read
            .iter()
            .map(|item| item.as_ref().ok()?.id.filter(|id| taken.insert(*id)))
            .collect();
        for (item, id) in read.into_iter().zip(claimed) {
            let slot = match item {
                Err(raw) => Slot::Kept(raw.get().into()),
                Ok(draft) => {
                    let id = id.unwrap_or_else(|| board.fresh_id(&mut taken));
                    Slot::Item(Arc::new(Item {
                        id,
                        shape: draft.shape,
                        extra: draft.extra,
                    }))
                }
            };
            board.slots.push(slot);
        }
        Ok(board)
    }

    /// The board file: one line per item, numbers with at most one decimal,
    /// a line break at the end. The same board is always the same text.
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\n  \"version\": {BOARD_VERSION},\n");
        // The next id follows from the items, unless the item with the
        // largest one was deleted: only then it has to be kept.
        let largest = self.claimed_ids().max().unwrap_or(0);
        if self.next_id > largest.saturating_add(1) && !self.extra.contains_key("next_id") {
            out.push_str(&format!("  \"next_id\": {},\n", self.next_id));
        }
        out.push_str("  \"items\": [");
        for (n, slot) in self.slots.iter().enumerate() {
            out.push_str(if n == 0 { "\n    " } else { ",\n    " });
            match slot {
                Slot::Kept(raw) => out.push_str(raw),
                Slot::Item(item) => write_item(item, &mut out),
            }
        }
        out.push_str(if self.slots.is_empty() { "]" } else { "\n  ]" });
        for (key, value) in &self.extra {
            out.push_str(&format!(",\n  {}: {value}", quoted(key)));
        }
        out.push_str("\n}\n");
        out
    }
}

/// An item as read, before its id is settled.
struct Draft {
    id: Option<u64>,
    shape: Shape,
    extra: Extra,
}

/// Reads one item; what is not one this version understands comes back as
/// it was.
fn read_item(raw: Box<RawValue>) -> Result<Draft, Box<RawValue>> {
    understood(&raw).ok_or(raw)
}

fn understood(raw: &RawValue) -> Option<Draft> {
    let mut fields: Fields = serde_json::from_str(raw.get()).ok()?;
    let id = match fields.contains_key("id") {
        true => Some(take_id(&mut fields, "id")?),
        false => None,
    };
    let kind: String = take(&mut fields, "type")?;
    let fields = &mut fields;
    let color = |fields: &mut Fields| Color::parse(&take::<String>(fields, "color")?);
    let shape = match kind.as_str() {
        "stroke" => {
            let color = color(fields)?;
            let points: Vec<[f64; 2]> = take(fields, "points")?;
            let points = points.into_iter().map(pos).collect::<Option<Vec<Pos>>>()?;
            Shape::Stroke(Stroke::new(points, color, extent(take(fields, "width")?)?)?)
        }
        "text" => Shape::Text(Text {
            color: color(fields)?,
            size: extent(take(fields, "size")?)?,
            at: pos(take(fields, "at")?)?,
            text: take(fields, "text")?,
        }),
        "rect" | "ellipse" => {
            let color = color(fields)?;
            let width = extent(take(fields, "width")?)?;
            let (at, size) = placed(fields)?;
            let fill = match fields.contains_key("fill") {
                true => take(fields, "fill")?,
                false => false,
            };
            let figure = Figure {
                at,
                size,
                color,
                width,
                fill,
            };
            if kind == "rect" { Shape::Rect(figure) } else { Shape::Ellipse(figure) }
        }
        "line" | "arrow" => {
            let line = Line {
                color: color(fields)?,
                width: extent(take(fields, "width")?)?,
                from: pos(take(fields, "from")?)?,
                to: pos(take(fields, "to")?)?,
            };
            if kind == "line" { Shape::Line(line) } else { Shape::Arrow(line) }
        }
        "image" => {
            let path = clean_path(&take::<String>(fields, "path")?)?;
            let (at, size) = placed(fields)?;
            // An image without room would never show.
            if !(size.0 > 0. && size.1 > 0.) {
                return None;
            }
            Shape::Image(Picture { path, at, size })
        }
        "card" => Shape::Card(Card {
            path: clean_path(&take::<String>(fields, "path")?)?,
            at: pos(take(fields, "at")?)?,
        }),
        _ => return None,
    };
    Some(Draft {
        id,
        shape,
        extra: extra(std::mem::take(fields)),
    })
}

/// Reads `at` and `size`: a box on the board.
fn placed(fields: &mut Fields) -> Option<(Pos, (f32, f32))> {
    let at = pos(take(fields, "at")?)?;
    let [width, height]: [f64; 2] = take(fields, "size")?;
    let size = (round(width as f32), round(height as f32));
    fits(at, size).then_some((at, size))
}

/// Removes a field and reads it; `None` when it is missing or is not a `T`.
fn take<T: serde::de::DeserializeOwned>(fields: &mut Fields, key: &str) -> Option<T> {
    serde_json::from_str(fields.remove(key)?.get()).ok()
}

/// Removes an id field. One that cannot be an id stays where it is.
fn take_id(fields: &mut Fields, key: &str) -> Option<u64> {
    let id = serde_json::from_str(fields.get(key)?.get()).ok()?;
    if !(1..=MAX_ID).contains(&id) {
        return None;
    }
    fields.remove(key);
    Some(id)
}

/// The id an item that is kept as text has, if it has one.
pub(super) fn id_of(raw: &str) -> Option<u64> {
    take_id(&mut serde_json::from_str(raw).ok()?, "id")
}

fn extra(fields: Fields) -> Extra {
    fields
        .into_iter()
        .map(|(key, value)| (key, value.get().into()))
        .collect()
}

fn pos([x, y]: [f64; 2]) -> Option<Pos> {
    let limit = f64::from(MAX_COORD);
    (x.abs() <= limit && y.abs() <= limit).then(|| Pos::new(round(x as f32), round(y as f32)))
}

/// A width or a size, in the range this version draws.
fn extent(value: f64) -> Option<f32> {
    let value = value as f32;
    (MIN_EXTENT..=MAX_EXTENT)
        .contains(&value)
        .then(|| round(value))
}

/// To one decimal, as the file keeps it; never `-0`.
pub(super) fn round(value: f32) -> f32 {
    // Through the text, so a number in memory is the one the file holds.
    number(value).parse().unwrap_or(0.)
}

/// A number with at most one decimal.
fn number(value: f32) -> String {
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    if text == "-0" { "0" } else { text }.to_owned()
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn write_item(item: &Item, out: &mut String) {
    let point = |p: &Pos| format!("[{}, {}]", number(p.x), number(p.y));
    out.push_str(&format!("{{\"id\": {}", item.id));
    match &item.shape {
        Shape::Stroke(stroke) => {
            let points: Vec<String> = stroke.points().iter().map(point).collect();
            out.push_str(&format!(
                ", \"type\": \"stroke\", \"color\": {}, \"width\": {}, \"points\": [{}]",
                quoted(&stroke.color().name()),
                number(stroke.width()),
                points.join(", ")
            ));
        }
        Shape::Text(text) => out.push_str(&format!(
            ", \"type\": \"text\", \"color\": {}, \"size\": {}, \"at\": {}, \"text\": {}",
            quoted(&text.color.name()),
            number(text.size),
            point(&text.at),
            quoted(&text.text)
        )),
        Shape::Rect(figure) | Shape::Ellipse(figure) => {
            let kind = if matches!(item.shape, Shape::Rect(_)) { "rect" } else { "ellipse" };
            out.push_str(&format!(
                ", \"type\": \"{kind}\", \"color\": {}, \"width\": {}, \"at\": {}, \"size\": {}",
                quoted(&figure.color.name()),
                number(figure.width),
                point(&figure.at),
                point(&Pos::new(figure.size.0, figure.size.1))
            ));
            // Only said when it is so.
            if figure.fill {
                out.push_str(", \"fill\": true");
            }
        }
        Shape::Line(line) | Shape::Arrow(line) => {
            let kind = if matches!(item.shape, Shape::Line(_)) { "line" } else { "arrow" };
            out.push_str(&format!(
                ", \"type\": \"{kind}\", \"color\": {}, \"width\": {}, \"from\": {}, \"to\": {}",
                quoted(&line.color.name()),
                number(line.width),
                point(&line.from),
                point(&line.to)
            ));
        }
        Shape::Image(picture) => out.push_str(&format!(
            ", \"type\": \"image\", \"path\": {}, \"at\": {}, \"size\": {}",
            quoted(&picture.path),
            point(&picture.at),
            point(&Pos::new(picture.size.0, picture.size.1))
        )),
        Shape::Card(card) => out.push_str(&format!(
            ", \"type\": \"card\", \"path\": {}, \"at\": {}",
            quoted(&card.path),
            point(&card.at)
        )),
    }
    for (key, value) in &item.extra {
        out.push_str(&format!(", {}: {value}", quoted(key)));
    }
    out.push('}');
}

impl Workspace {
    /// Reads the board in [`STORYBOARD_FILE`] (see [`Workspace::read_board`]).
    pub fn read_storyboard(&self) -> Result<Option<(Board, FileStamp)>> {
        self.read_board(DEFAULT_BOARD)
    }

    /// Saves `board` in [`STORYBOARD_FILE`] (see [`Workspace::save_board`]).
    pub fn save_storyboard(
        &self,
        board: &Board,
        known: Option<&FileStamp>,
    ) -> Result<Option<FileStamp>> {
        self.save_board(DEFAULT_BOARD, board, known)
    }

    /// Reads the board called `name` ([`board_file`]), with the stamp of
    /// its file. `None` when there is no file yet; an error when it is not
    /// a board, or the name cannot be a file's.
    pub fn read_board(&self, name: &str) -> Result<Option<(Board, FileStamp)>> {
        let path = board_file(name)?;
        let file = match self.read_text(&path) {
            Ok(file) => file,
            Err(FsError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        match Board::from_json(&file.text) {
            Ok(board) => Ok(Some((board, file.stamp))),
            Err(reason) => Err(FsError::invalid(path.label(), reason)),
        }
    }

    /// Saves `board` as the board called `name` and returns the new stamp.
    /// The folder and the file appear with the first item: an empty board
    /// without a file writes nothing (`None`).
    ///
    /// `known` is the stamp the board was read or last saved with. A file
    /// that changed since is written over (the board on screen wins), but
    /// never one that this version could not have opened for writing: a
    /// file from a newer version, or one that is not a board.
    pub fn save_board(
        &self,
        name: &str,
        board: &Board,
        known: Option<&FileStamp>,
    ) -> Result<Option<FileStamp>> {
        let path = board_file(name)?;
        if board.is_read_only() {
            return Err(FsError::invalid(path.label(), NEWER));
        }
        let now = self.stamp(&path)?;
        match &now {
            None if board.is_blank() => return Ok(None),
            None => self.create_dir_all(&RelPath::new(BOARDS_DIR)?)?,
            Some(now) if known.is_some_and(|known| known.same_content(now)) => {}
            Some(_) => {
                if let Some((theirs, _)) = self.read_board(name)?
                    && theirs.is_read_only()
                {
                    return Err(FsError::invalid(path.label(), NEWER));
                }
            }
        }
        // With the stamp just seen: a change in between is not written over.
        self.write_text(&path, &TextFile::new(board.to_json()), now.as_ref())
            .map(Some)
    }

    /// The folder's boards: every `boards/*.json` file, by name, in the
    /// natural order of names. None while there is no such folder.
    pub fn board_names(&self) -> Result<Vec<String>> {
        let entries = match self.list_dir(BOARDS_DIR) {
            Ok(entries) => entries,
            Err(FsError::NotFound(_)) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut names: Vec<String> = entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::File)
            .filter_map(|entry| entry.name.strip_suffix(BOARD_EXTENSION))
            .filter(|name| board_file(name).is_ok())
            .map(str::to_owned)
            .collect();
        names.sort_by(|a, b| natural_cmp(a, b));
        Ok(names)
    }

    /// Renames the board `from` to `to`: its file and the text beside it,
    /// those of them that exist. Nothing is written over: when either new
    /// file exists already, nothing is renamed.
    pub fn rename_board(&self, from: &str, to: &str) -> Result<()> {
        let pairs = [
            (board_file(from)?, board_file(to)?),
            (board_text_file(from)?, board_text_file(to)?),
        ];
        // Only the case of a letter changes: the same file on most disks.
        let same = from.to_lowercase() == to.to_lowercase();
        let mut moving = Vec::new();
        for (old, new) in pairs {
            if self.stamp(&old)?.is_none() {
                continue;
            }
            if !same && self.stamp(&new)?.is_some() {
                return Err(FsError::AlreadyExists(new.label()));
            }
            moving.push((old, new));
        }
        for (old, new) in moving {
            let name = new.name().unwrap_or_default().to_owned();
            self.rename(old.as_str(), &name)?;
        }
        Ok(())
    }
}

/// What a board's file is called after its name.
const BOARD_EXTENSION: &str = ".json";

/// The file of the board called `name`: `boards/<name>.json`. An error
/// when the name cannot be one of a file in that folder.
pub fn board_file(name: &str) -> Result<RelPath> {
    in_boards(name, BOARD_EXTENSION)
}

/// The text beside the board called `name`: `boards/<name>.md`.
pub fn board_text_file(name: &str) -> Result<RelPath> {
    in_boards(name, ".md")
}

fn in_boards(name: &str, extension: &str) -> Result<RelPath> {
    let file = format!("{name}{extension}");
    if let Err(reason) = validate_name(name).and_then(|()| validate_name(&file)) {
        return Err(FsError::InvalidName { name: file, reason });
    }
    RelPath::new(BOARDS_DIR)?.join(&file)
}
