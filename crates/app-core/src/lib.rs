//! UI-independent backend for the workspace file tree.
//!
//! - [`Workspace`] opens a folder as the root. Every path in the API is a
//!   [`RelPath`]: relative to the root, `/`-separated, never escaping it
//!   (`..`, absolute paths and symlinks pointing outside are refused).
//! - [`Workspace::list_dir`] lists one level, lazily, with ignore/hidden
//!   flags, folders first in natural order. File contents are never read.
//! - [`Workspace::watch`] reports coalesced changes as folders to re-read.
//! - File operations (`create_file`, `create_dir`, `rename`, `move_to`,
//!   `duplicate`, `trash`) never overwrite and never delete permanently
//!   (a failed folder copy only removes what it created itself).
//! - [`plain_path`] turns the verbatim Windows paths of [`Workspace::root`]
//!   and [`Workspace::resolve`] into the form other programs accept.
//!
//! No GPUI or other UI dependency: the shell calls this from a background
//! thread and renders the results.

mod error;
mod name;
mod path;
mod platform;
mod rules;
mod watch;
mod workspace;

pub use error::{FsError, NameError, Result};
pub use name::{copy_name, natural_cmp, validate_name};
pub use path::RelPath;
pub use platform::plain_path;
pub use watch::{Changes, WatchConfig, WatchEvent, Watcher};
pub use workspace::{Entry, EntryKind, Workspace};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_is_shareable_across_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Workspace>();
        fn assert_send<T: Send>() {}
        assert_send::<Watcher>();
    }
}
