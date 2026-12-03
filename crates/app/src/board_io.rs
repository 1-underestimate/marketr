//! Reading and saving the boards of a folder, with what the app last saw of
//! each file. Runs on the note writer's thread (`NoteWriter::with_folder`),
//! in order with the notes. No GPUI; tested against temporary folders.

use std::fs;
use std::sync::{Arc, Mutex, PoisonError};

use app_core::boards::{Board, DEFAULT_BOARD, board_file};
use app_core::{FileStamp, FsError, Workspace};

use crate::tree_model;

/// What a board's file held when it was last seen. Shared between the
/// reads and saves of a board.
#[derive(Clone, Debug, Default)]
pub struct Known(Arc<Mutex<Seen>>);

#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    /// `None` when there was no file.
    stamp: Option<FileStamp>,
    /// It was not a board, or one from a newer version: never to be
    /// written over.
    foreign: bool,
}

impl Known {
    fn get(&self) -> Seen {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, stamp: Option<FileStamp>, foreign: bool) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Seen { stamp, foreign };
    }
}

/// The board called `name`; an empty one while there is no file.
pub fn load(folder: &Workspace, name: &str, known: &Known) -> Result<Board, FsError> {
    match folder.read_board(name) {
        Ok(Some((board, stamp))) => {
            known.set(Some(stamp), board.is_read_only());
            Ok(board)
        }
        Ok(None) => {
            known.set(None, false);
            Ok(Board::default())
        }
        Err(error) => {
            // Remembered too, so a file that is repaired is noticed.
            known.set(stamp(folder, name).ok().flatten(), true);
            Err(error)
        }
    }
}

/// Writes the board; nothing while it is empty and has no file.
pub fn save(folder: &Workspace, name: &str, board: &Board, known: &Known) -> Result<(), FsError> {
    let seen = known.get();
    // Without the stamp, the save looks at what is in the file first.
    let stamp = folder.save_board(name, board, seen.stamp.as_ref().filter(|_| !seen.foreign))?;
    known.set(stamp, false);
    Ok(())
}

/// What became of a board's file since it was last seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disk {
    Same,
    /// It holds something else, or appeared, or cannot be read any more.
    Changed,
    /// It is gone, and the folder has a board with the very same bytes
    /// under this other name: it was renamed.
    Moved(String),
    /// It is gone.
    Gone,
}

/// Looks at the file of the board `name`.
pub fn look(folder: &Workspace, name: &str, known: &Known) -> Disk {
    let Seen { stamp: then, foreign } = known.get();
    // The cheap look first: the same length and time is the same file.
    let meta = board_file(name)
        .ok()
        .and_then(|path| fs::metadata(folder.root().join(path.as_str())).ok());
    match (&then, &meta) {
        (None, None) => return Disk::Same,
        (Some(then), Some(meta))
            if meta.len() == then.size() && meta.modified().ok() == then.modified() =>
        {
            return Disk::Same;
        }
        _ => {}
    }
    match (then, stamp(folder, name)) {
        // Touched only.
        (Some(then), Ok(Some(now))) if now.same_content(&then) => {
            known.set(Some(now), foreign);
            Disk::Same
        }
        (None, Ok(None)) => Disk::Same,
        (Some(then), Ok(None)) => match moved_to(folder, name, &then) {
            Some(other) => Disk::Moved(other),
            None => Disk::Gone,
        },
        (_, Ok(_)) => Disk::Changed,
        // It cannot be looked at now; the next look may.
        (_, Err(_)) => Disk::Same,
    }
}

/// Another board of the folder whose file holds exactly what `stamp` says.
fn moved_to(folder: &Workspace, name: &str, stamp: &FileStamp) -> Option<String> {
    folder
        .board_names()
        .ok()?
        .into_iter()
        .filter(|other| other != name)
        .find(|other| matches!(self::stamp(folder, other), Ok(Some(now)) if now.same_content(stamp)))
}

fn stamp(folder: &Workspace, name: &str) -> Result<Option<FileStamp>, FsError> {
    folder.stamp(&board_file(name)?)
}

/// The boards of the folder, for the switcher.
pub fn names(folder: &Workspace) -> Result<Vec<String>, FsError> {
    folder.board_names()
}

/// The board a pane shows first: the storyboard when there is one, else
/// the first by name, else a storyboard that is made with its first item.
pub fn first_board(names: &[String]) -> String {
    match names.iter().any(|name| name == DEFAULT_BOARD) {
        true => DEFAULT_BOARD.to_string(),
        false => names.first().cloned().unwrap_or_else(|| DEFAULT_BOARD.to_string()),
    }
}

/// Why `name` cannot be a board's: checked as a file name is, and against
/// the boards there are (`taken`). `current` is the board being renamed,
/// which may take another case of its own name.
pub fn name_problem(name: &str, taken: &[String], current: Option<&str>) -> Option<String> {
    if let Some(problem) = tree_model::name_problem(name) {
        return Some(problem);
    }
    if let Err(error) = board_file(name) {
        return Some(tree_model::error_text(&error));
    }
    let same = |other: &str| other.to_lowercase() == name.to_lowercase();
    if current == Some(name) {
        return Some("This board already has this name.".to_string());
    }
    taken
        .iter()
        .any(|other| same(other) && current.is_none_or(|current| !same(current)))
        .then(|| "A board with this name exists.".to_string())
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;
    use app_core::boards::{Color, Pos, STORYBOARD_FILE, Shape, Text};

    fn board(text: &str) -> Board {
        let mut board = Board::default();
        board.add(Shape::Text(Text::new(Pos::new(1., 2.), text, 16., Color::Ink)));
        board
    }

    #[test]
    fn a_board_is_saved_read_back_and_watched() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Workspace::open(dir.path()).unwrap();
        let known = Known::default();
        let name = DEFAULT_BOARD;
        assert!(load(&folder, name, &known).unwrap().is_empty());
        assert_eq!(look(&folder, name, &known), Disk::Same);
        // Nothing to save, nothing on disk.
        save(&folder, name, &Board::default(), &known).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

        let mine = board("mine");
        save(&folder, name, &mine, &known).unwrap();
        assert_eq!(look(&folder, name, &known), Disk::Same);
        assert_eq!(load(&folder, name, &known).unwrap(), mine);

        let file = dir.path().join(STORYBOARD_FILE);
        // Rewritten with the same bytes, later: not a change.
        thread::sleep(Duration::from_millis(30));
        fs::write(&file, mine.to_json()).unwrap();
        assert_eq!(look(&folder, name, &known), Disk::Same);
        fs::write(&file, board("theirs").to_json()).unwrap();
        assert_eq!(look(&folder, name, &known), Disk::Changed);
        assert_eq!(load(&folder, name, &known).unwrap(), board("theirs"));
        assert_eq!(look(&folder, name, &known), Disk::Same);
        fs::remove_file(&file).unwrap();
        assert_eq!(look(&folder, name, &known), Disk::Gone);
        assert!(load(&folder, name, &known).unwrap().is_empty());
        assert_eq!(look(&folder, name, &known), Disk::Same);
    }

    #[test]
    fn a_board_renamed_outside_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Workspace::open(dir.path()).unwrap();
        let (one, two) = (Known::default(), Known::default());
        save(&folder, "one", &board("one"), &one).unwrap();
        save(&folder, "two", &board("two"), &two).unwrap();
        let boards = dir.path().join("boards");
        fs::rename(boards.join("one.json"), boards.join("first.json")).unwrap();
        assert_eq!(look(&folder, "one", &one), Disk::Moved("first".into()));
        // A board with other bytes is not taken for it.
        fs::remove_file(boards.join("first.json")).unwrap();
        assert_eq!(look(&folder, "one", &one), Disk::Gone);
        assert_eq!(look(&folder, "two", &two), Disk::Same);
        assert_eq!(names(&folder).unwrap(), ["two"]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_and_noticed_when_it_is_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Workspace::open(dir.path()).unwrap();
        fs::create_dir(dir.path().join("boards")).unwrap();
        let file = dir.path().join("boards/plan.json");
        fs::write(&file, "not a board").unwrap();
        let known = Known::default();
        assert!(load(&folder, "plan", &known).is_err());
        assert_eq!(look(&folder, "plan", &known), Disk::Same);
        // Nor is it written over, whoever asks.
        assert!(save(&folder, "plan", &board("mine"), &known).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "not a board");
        fs::write(&file, board("repaired").to_json()).unwrap();
        assert_eq!(look(&folder, "plan", &known), Disk::Changed);
        assert_eq!(load(&folder, "plan", &known).unwrap(), board("repaired"));
    }

    #[test]
    fn the_first_board_is_the_storyboard_else_the_first_by_name() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(first_board(&names(&["a", "storyboard"])), "storyboard");
        assert_eq!(first_board(&names(&["plan", "zoo"])), "plan");
        assert_eq!(first_board(&[]), "storyboard");
    }

    #[test]
    fn board_names_are_checked_like_file_names() {
        let taken = vec!["Plan".to_string(), "storyboard".to_string()];
        assert_eq!(name_problem("Ideas", &taken, None), None);
        assert_eq!(name_problem("", &taken, None).unwrap(), "Type a name.");
        assert!(name_problem("a/b", &taken, None).unwrap().contains('/'));
        assert!(name_problem("x.", &taken, None).is_some());
        assert!(name_problem("con", &taken, None).is_some());
        assert!(name_problem(&"x".repeat(252), &taken, None).is_some());
        assert_eq!(name_problem("plan", &taken, None).unwrap(), "A board with this name exists.");
        // A board takes another case of its own name, not its very name.
        assert_eq!(name_problem("plan", &taken, Some("Plan")), None);
        assert!(name_problem("Plan", &taken, Some("Plan")).is_some());
        assert!(name_problem("storyboard", &taken, Some("Plan")).is_some());
    }
}
