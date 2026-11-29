//! The file tree's disk work: the app-core calls the view runs on the
//! background executor, and the bridge that carries watcher events to the
//! UI thread.
//!
//! Every function here blocks on I/O, so none may run on the UI thread.
//! No GPUI; tested against temporary folders.

use std::path::PathBuf;
use std::sync::Arc;

use app_core::{FsError, RelPath, WatchConfig, WatchEvent, Watcher, Workspace, plain_path};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};

use crate::tree_model::Listing;

/// Opens `folder` as the workspace root.
pub fn open(folder: &str) -> Result<Arc<Workspace>, FsError> {
    Workspace::open(folder).map(Arc::new)
}

/// One level of `dir`, each entry shared so rows can point at it.
pub fn list(workspace: &Workspace, dir: &RelPath) -> Result<Listing, FsError> {
    Ok(workspace.list_dir(dir)?.into_iter().map(Arc::new).collect())
}

/// Watches the whole root. Batches come out of the receiver on whichever
/// thread polls it (the UI thread, through an async task). Dropping the
/// watcher stops it.
pub fn watch(workspace: &Workspace) -> Result<(Watcher, UnboundedReceiver<WatchEvent>), FsError> {
    let (sender, receiver) = unbounded();
    let watcher = workspace.watch_with(WatchConfig::default(), move |event| {
        // The tree may have closed, and its receiver with it.
        let _ = sender.unbounded_send(event);
    })?;
    Ok((watcher, receiver))
}

/// A change or lookup the tree asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOp {
    NewFile {
        parent: RelPath,
        name: String,
    },
    NewFolder {
        parent: RelPath,
        name: String,
    },
    Rename {
        path: RelPath,
        name: String,
    },
    Duplicate {
        path: RelPath,
    },
    /// To the system's trash. There is no permanent delete.
    Trash {
        path: RelPath,
    },
    /// Where the entry is on disk, for Reveal in File Explorer.
    Locate {
        path: RelPath,
    },
}

/// What a `FileOp` did; paths are where things are now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpDone {
    Created(RelPath),
    Renamed { from: RelPath, to: RelPath },
    Duplicated(RelPath),
    Trashed(RelPath),
    Located(PathBuf),
}

pub fn run(workspace: &Workspace, op: FileOp) -> Result<OpDone, FsError> {
    match op {
        FileOp::NewFile { parent, name } => {
            workspace.create_file(&parent, &name).map(OpDone::Created)
        }
        FileOp::NewFolder { parent, name } => {
            workspace.create_dir(&parent, &name).map(OpDone::Created)
        }
        FileOp::Rename { path, name } => {
            let to = workspace.rename(&path, &name)?;
            Ok(OpDone::Renamed { from: path, to })
        }
        FileOp::Duplicate { path } => workspace.duplicate(&path).map(OpDone::Duplicated),
        FileOp::Trash { path } => {
            let sent = workspace.trash([&path])?;
            Ok(OpDone::Trashed(sent.into_iter().next().unwrap_or(path)))
        }
        FileOp::Locate { path } => {
            // The entry itself, not where a link points: its folder (checked
            // by `resolve`) plus its listed name. Only shown, never written.
            let Some(name) = path.name() else {
                return Ok(OpDone::Located(plain_path(workspace.root())));
            };
            let folder = workspace.resolve(path.parent().unwrap_or_default())?;
            Ok(OpDone::Located(plain_path(&folder.join(name))))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use app_core::EntryKind;
    use futures::channel::mpsc::TryRecvError;
    use tempfile::TempDir;

    use super::*;
    use crate::tree_model::{Listed, RowKind, TreeModel};

    fn path(text: &str) -> RelPath {
        RelPath::new(text).unwrap()
    }

    /// A small workspace: folders, files, a `.gitignore` and a dotfile.
    fn fixture() -> TempDir {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for dir in ["notes/drafts", "build", "assets"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "notes/idea.md",
            "notes/drafts/hook.md",
            "build/out.bin",
            "assets/logo.png",
            "readme.md",
            "debug.log",
            ".env.example",
        ] {
            fs::write(root.join(file), b"x").unwrap();
        }
        fs::write(root.join(".gitignore"), "build/\n*.log\n").unwrap();
        temp
    }

    fn open_fixture(temp: &TempDir) -> Arc<Workspace> {
        open(temp.path().to_str().unwrap()).unwrap()
    }

    fn names(listing: &Listing) -> Vec<&str> {
        listing.iter().map(|entry| entry.name.as_str()).collect()
    }

    #[test]
    fn opening_a_missing_folder_or_a_file_fails_without_panicking() {
        let temp = fixture();
        let missing = temp.path().join("nope");
        assert!(matches!(
            open(missing.to_str().unwrap()),
            Err(FsError::NotFound(_))
        ));
        let file = temp.path().join("readme.md");
        assert!(matches!(
            open(file.to_str().unwrap()),
            Err(FsError::NotADirectory(_))
        ));
    }

    #[test]
    fn a_listing_is_one_level_folders_first_with_flags() {
        let temp = fixture();
        let workspace = open_fixture(&temp);
        let root = list(&workspace, &RelPath::root()).unwrap();
        assert_eq!(
            names(&root),
            [
                "assets",
                "build",
                "notes",
                ".env.example",
                ".gitignore",
                "debug.log",
                "readme.md"
            ]
        );
        let by_name = |name: &str| root.iter().find(|entry| entry.name == name).unwrap();
        assert!(by_name("build").is_ignored);
        assert!(by_name("debug.log").is_ignored);
        assert!(by_name(".env.example").is_hidden);
        assert!(!by_name("notes").is_ignored && !by_name("notes").is_hidden);
        assert_eq!(by_name("notes").kind, EntryKind::Dir);
        // Paths are relative and `/`-separated.
        let notes = list(&workspace, &path("notes")).unwrap();
        assert_eq!(names(&notes), ["drafts", "idea.md"]);
        assert_eq!(notes[0].path, path("notes/drafts"));
        assert!(matches!(
            list(&workspace, &path("readme.md")),
            Err(FsError::NotADirectory(_))
        ));
    }

    /// Lists what the model asks for until it asks for nothing, the way the
    /// view does, but on this thread.
    fn settle(model: &mut TreeModel, workspace: &Workspace) -> Vec<RelPath> {
        let mut listed = Vec::new();
        loop {
            let missing = model.rebuild();
            if missing.is_empty() {
                return listed;
            }
            for dir in missing {
                let ticket = model.begin_listing(&dir);
                let result = list(workspace, &dir);
                assert!(matches!(
                    model.finish_listing(&dir, ticket, result),
                    Listed::Applied
                ));
                listed.push(dir);
            }
        }
    }

    #[test]
    fn the_model_lists_lazily_only_what_is_expanded() {
        let temp = fixture();
        let workspace = open_fixture(&temp);
        let mut model = TreeModel::new();
        assert_eq!(settle(&mut model, &workspace), [RelPath::root()]);
        assert_eq!(model.rows().len(), 7);
        assert!(!model.is_loaded(&path("notes")));

        model.click(&path("notes"));
        assert_eq!(settle(&mut model, &workspace), [path("notes")]);
        model.click(&path("notes/drafts"));
        assert_eq!(settle(&mut model, &workspace), [path("notes/drafts")]);
        let shown: Vec<(usize, &str)> = model
            .rows()
            .iter()
            .filter_map(|row| match &row.kind {
                RowKind::Entry { entry, .. } => Some((row.depth, entry.name.as_str())),
                RowKind::NewEntry { .. } => None,
            })
            .take(6)
            .collect();
        assert_eq!(
            shown,
            [
                (0, "assets"),
                (0, "build"),
                (0, "notes"),
                (1, "drafts"),
                (2, "hook.md"),
                (1, "idea.md")
            ]
        );
        // Untouched folders were never listed.
        assert!(!model.is_loaded(&path("assets")) && !model.is_loaded(&path("build")));
    }

    #[test]
    fn file_ops_create_rename_and_duplicate_without_overwriting() {
        let temp = fixture();
        let workspace = open_fixture(&temp);
        let created = run(
            &workspace,
            FileOp::NewFile {
                parent: path("notes"),
                name: "brief.md".into(),
            },
        )
        .unwrap();
        assert_eq!(created, OpDone::Created(path("notes/brief.md")));
        assert!(temp.path().join("notes/brief.md").is_file());
        let folder = run(
            &workspace,
            FileOp::NewFolder {
                parent: RelPath::root(),
                name: "clips".into(),
            },
        )
        .unwrap();
        assert_eq!(folder, OpDone::Created(path("clips")));
        assert!(temp.path().join("clips").is_dir());

        let renamed = run(
            &workspace,
            FileOp::Rename {
                path: path("notes/brief.md"),
                name: "plan.md".into(),
            },
        )
        .unwrap();
        assert_eq!(
            renamed,
            OpDone::Renamed {
                from: path("notes/brief.md"),
                to: path("notes/plan.md")
            }
        );
        let copy = run(
            &workspace,
            FileOp::Duplicate {
                path: path("notes/plan.md"),
            },
        )
        .unwrap();
        assert_eq!(copy, OpDone::Duplicated(path("notes/plan copy.md")));

        // Existing names and bad names are refused, nothing is replaced.
        let taken = run(
            &workspace,
            FileOp::Rename {
                path: path("notes/plan.md"),
                name: "idea.md".into(),
            },
        );
        assert!(matches!(taken, Err(FsError::AlreadyExists(_))));
        let bad = run(
            &workspace,
            FileOp::NewFile {
                parent: RelPath::root(),
                name: "CON".into(),
            },
        );
        assert!(matches!(bad, Err(FsError::InvalidName { .. })));
        assert_eq!(
            fs::read_to_string(temp.path().join("notes/idea.md")).unwrap(),
            "x"
        );
    }

    #[test]
    fn trash_refuses_the_root_and_missing_paths_before_touching_the_bin() {
        let temp = fixture();
        let workspace = open_fixture(&temp);
        let root = run(
            &workspace,
            FileOp::Trash {
                path: RelPath::root(),
            },
        );
        assert!(matches!(root, Err(FsError::InvalidOperation { .. })));
        let missing = run(
            &workspace,
            FileOp::Trash {
                path: path("nope.md"),
            },
        );
        assert!(matches!(missing, Err(FsError::NotFound(_))));
        assert!(temp.path().join("readme.md").exists());
    }

    #[test]
    fn locate_gives_a_plain_absolute_path_inside_the_root() {
        let temp = fixture();
        let workspace = open_fixture(&temp);
        let OpDone::Located(found) = run(
            &workspace,
            FileOp::Locate {
                path: path("notes/idea.md"),
            },
        )
        .unwrap() else {
            panic!("not located");
        };
        assert!(found.is_absolute());
        assert!(!found.to_string_lossy().starts_with(r"\\?\"));
        assert!(found.ends_with(Path::new("notes").join("idea.md")));
        assert!(found.is_file());
        let OpDone::Located(root) = run(
            &workspace,
            FileOp::Locate {
                path: RelPath::root(),
            },
        )
        .unwrap() else {
            panic!("not located");
        };
        assert!(root.is_dir());
    }

    #[test]
    fn the_watch_bridge_delivers_changes_off_the_watcher_thread() {
        let temp = fixture();
        let workspace = open_fixture(&temp);
        let (watcher, mut events) = watch(&workspace).unwrap();
        fs::write(temp.path().join("notes/new.md"), b"x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            match events.try_recv() {
                Ok(event) => {
                    seen.push(event);
                    break;
                }
                Err(TryRecvError::Closed) => break,
                Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        let reload = crate::tree_model::merge_events(seen);
        let crate::tree_model::Reload::Dirs { dirs, .. } = reload else {
            panic!("expected a change batch, got {reload:?}");
        };
        assert!(dirs.contains(&path("notes")), "{dirs:?}");
        // Stopping closes the channel.
        drop(watcher);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut closed = false;
        while Instant::now() < deadline {
            match events.try_recv() {
                Err(TryRecvError::Closed) => {
                    closed = true;
                    break;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        assert!(closed);
    }
}
