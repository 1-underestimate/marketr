//! A board as JSON, and the board file in the workspace.
//!
//! Reading keeps what it does not understand: an item of an unknown type or
//! a malformed one stays in its place as the very text it was, and fields
//! this version does not know are written back with the rest.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use serde_json::value::RawValue;

use super::{
    BOARDS_DIR, Board, Color, Extra, Item, MAX_COORD, MAX_EXTENT, MAX_ID, MIN_EXTENT, Pos,
    STORYBOARD_FILE, Shape, Slot, Stroke, Text,
};
use crate::error::{FsError, Result};
use crate::path::RelPath;
use crate::text_file::{FileStamp, TextFile};
use crate::workspace::Workspace;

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
    let color = Color::parse(&take::<String>(&mut fields, "color")?)?;
    let shape = match kind.as_str() {
        "stroke" => {
            let points: Vec<[f64; 2]> = take(&mut fields, "points")?;
            let points = points.into_iter().map(pos).collect::<Option<Vec<Pos>>>()?;
            Shape::Stroke(Stroke::new(points, color, extent(take(&mut fields, "width")?)?)?)
        }
        "text" => Shape::Text(Text {
            size: extent(take(&mut fields, "size")?)?,
            at: pos(take(&mut fields, "at")?)?,
            text: take(&mut fields, "text")?,
            color,
        }),
        _ => return None,
    };
    Some(Draft {
        id,
        shape,
        extra: extra(fields),
    })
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
    }
    for (key, value) in &item.extra {
        out.push_str(&format!(", {}: {value}", quoted(key)));
    }
    out.push('}');
}

impl Workspace {
    /// Reads the board in [`STORYBOARD_FILE`], with the stamp of its file.
    /// `None` when there is no file yet; an error when it is not a board.
    pub fn read_storyboard(&self) -> Result<Option<(Board, FileStamp)>> {
        let path = RelPath::new(STORYBOARD_FILE)?;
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

    /// Saves `board` in [`STORYBOARD_FILE`] and returns the new stamp. The
    /// folder and the file appear with the first item: an empty board
    /// without a file writes nothing (`None`).
    ///
    /// `known` is the stamp the board was read or last saved with. A file
    /// that changed since is written over (the board on screen wins), but
    /// never one that this version could not have opened for writing: a
    /// file from a newer version, or one that is not a board.
    pub fn save_storyboard(
        &self,
        board: &Board,
        known: Option<&FileStamp>,
    ) -> Result<Option<FileStamp>> {
        let path = RelPath::new(STORYBOARD_FILE)?;
        if board.is_read_only() {
            return Err(FsError::invalid(path.label(), NEWER));
        }
        let now = self.stamp(&path)?;
        match &now {
            None if board.is_blank() => return Ok(None),
            None => self.create_dir_all(&RelPath::new(BOARDS_DIR)?)?,
            Some(now) if known.is_some_and(|known| known.same_content(now)) => {}
            Some(_) => {
                if let Some((theirs, _)) = self.read_storyboard()?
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
}
