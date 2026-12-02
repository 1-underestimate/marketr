//! Reading and saving the board of a folder, with what the app last saw of
//! its file. Runs on the note writer's thread (`NoteWriter::with_folder`),
//! in order with the notes. No GPUI; tested against temporary folders.

use std::fs;
use std::sync::{Arc, Mutex, PoisonError};

use app_core::boards::{Board, STORYBOARD_FILE};
use app_core::{FileStamp, FsError, RelPath, Workspace};

/// What the board's file held when it was last seen. Shared between the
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

/// The folder's board; an empty one while there is no file.
pub fn load(folder: &Workspace, known: &Known) -> Result<Board, FsError> {
    match folder.read_storyboard() {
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
            known.set(stamp(folder).ok().flatten(), true);
            Err(error)
        }
    }
}

/// Writes the board; nothing while it is empty and has no file.
pub fn save(folder: &Workspace, board: &Board, known: &Known) -> Result<(), FsError> {
    let seen = known.get();
    // Without the stamp, the save looks at what is in the file first.
    let stamp = folder.save_storyboard(board, seen.stamp.as_ref().filter(|_| !seen.foreign))?;
    known.set(stamp, false);
    Ok(())
}

/// Whether the file holds something else than when it was last seen.
pub fn changed(folder: &Workspace, known: &Known) -> bool {
    let Seen { stamp: then, foreign } = known.get();
    // The cheap look first: the same length and time is the same file.
    let meta = fs::metadata(folder.root().join(STORYBOARD_FILE)).ok();
    match (&then, &meta) {
        (None, None) => return false,
        (Some(then), Some(meta))
            if meta.len() == then.size() && meta.modified().ok() == then.modified() =>
        {
            return false;
        }
        _ => {}
    }
    match (then, stamp(folder)) {
        // Touched only.
        (Some(then), Ok(Some(now))) if now.same_content(&then) => {
            known.set(Some(now), foreign);
            false
        }
        (None, Ok(None)) => false,
        (_, Ok(_)) => true,
        // It cannot be looked at now; the next look may.
        (_, Err(_)) => false,
    }
}

fn stamp(folder: &Workspace) -> Result<Option<FileStamp>, FsError> {
    folder.stamp(&RelPath::new(STORYBOARD_FILE)?)
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;
    use app_core::boards::{Color, Pos, Shape, Text};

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
        assert!(load(&folder, &known).unwrap().is_empty());
        assert!(!changed(&folder, &known));
        // Nothing to save, nothing on disk.
        save(&folder, &Board::default(), &known).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

        let mine = board("mine");
        save(&folder, &mine, &known).unwrap();
        assert!(!changed(&folder, &known));
        assert_eq!(load(&folder, &known).unwrap(), mine);

        let file = dir.path().join(STORYBOARD_FILE);
        // Rewritten with the same bytes, later: not a change.
        thread::sleep(Duration::from_millis(30));
        fs::write(&file, mine.to_json()).unwrap();
        assert!(!changed(&folder, &known));
        fs::write(&file, board("theirs").to_json()).unwrap();
        assert!(changed(&folder, &known));
        assert_eq!(load(&folder, &known).unwrap(), board("theirs"));
        assert!(!changed(&folder, &known));
        fs::remove_file(&file).unwrap();
        assert!(changed(&folder, &known));
        assert!(load(&folder, &known).unwrap().is_empty());
        assert!(!changed(&folder, &known));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_and_noticed_when_it_is_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Workspace::open(dir.path()).unwrap();
        fs::create_dir(dir.path().join("boards")).unwrap();
        let file = dir.path().join(STORYBOARD_FILE);
        fs::write(&file, "not a board").unwrap();
        let known = Known::default();
        assert!(load(&folder, &known).is_err());
        assert!(!changed(&folder, &known));
        // Nor is it written over, whoever asks.
        assert!(save(&folder, &board("mine"), &known).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "not a board");
        fs::write(&file, board("repaired").to_json()).unwrap();
        assert!(changed(&folder, &known));
        assert_eq!(load(&folder, &known).unwrap(), board("repaired"));
    }
}
