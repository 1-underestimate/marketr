//! Typed errors for every workspace operation.

use std::{fmt, io};

/// Why a file or folder name was rejected by [`crate::validate_name`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameError {
    /// The name is empty.
    Empty,
    /// The name is `.` or `..`.
    DotName,
    /// The name contains `/` or `\`.
    Separator,
    /// The name contains a character Windows does not allow (`< > : " | ? *`).
    ReservedChar(char),
    /// The name contains a control character (U+0000 to U+001F).
    ControlChar,
    /// The name is a reserved Windows device name such as `CON`, `NUL` or `COM1`.
    ReservedDeviceName,
    /// The name ends with a dot or a space (Windows strips them silently).
    TrailingDotOrSpace,
    /// The name is longer than the file system allows (255 UTF-16 units on
    /// Windows, 255 bytes elsewhere).
    TooLong,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NameError::Empty => f.write_str("the name is empty"),
            NameError::DotName => f.write_str("`.` and `..` are not allowed"),
            NameError::Separator => f.write_str("the name contains a path separator"),
            NameError::ReservedChar(c) => write!(f, "the character {c:?} is not allowed"),
            NameError::ControlChar => f.write_str("the name contains a control character"),
            NameError::ReservedDeviceName => f.write_str("the name is reserved by Windows"),
            NameError::TrailingDotOrSpace => f.write_str("the name ends with a dot or a space"),
            NameError::TooLong => f.write_str("the name is too long"),
        }
    }
}

/// Error returned by [`crate::Workspace`] operations.
///
/// Paths inside errors are workspace-relative with forward slashes; the root
/// is `.`. Only [`crate::Workspace::open`] names the path it was given. The
/// `Io` sources carry no absolute paths either: OS errors, or fixed texts
/// with a meaningful [`io::ErrorKind`] (for example `ResourceBusy` when the
/// recycle bin can not take a file that is in use).
#[derive(Debug, thiserror::Error)]
pub enum FsError {
    /// The entry (or a parent folder) does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// The target already exists; nothing was overwritten.
    #[error("already exists: {0}")]
    AlreadyExists(String),
    /// The path is absolute, contains `..`, or resolves (through a symlink)
    /// to a location outside the workspace root.
    #[error("outside the workspace root: {0}")]
    OutsideRoot(String),
    /// The name is not a valid portable file name.
    #[error("invalid name {name:?}: {reason}")]
    InvalidName { name: String, reason: NameError },
    /// A folder was expected but the path is a file.
    #[error("not a directory: {0}")]
    NotADirectory(String),
    /// The operation is not allowed on this path (the root itself, `.git`,
    /// moving a folder into itself, ...).
    #[error("{reason}: {path}")]
    InvalidOperation { path: String, reason: &'static str },
    /// The file changed on disk (or was deleted, or replaced by a folder)
    /// since it was read; nothing was written. See
    /// [`crate::Workspace::write_text`].
    #[error("changed on disk since it was read: {0}")]
    Conflict(String),
    /// Any other I/O failure.
    #[error("I/O error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

impl FsError {
    /// Maps an OS error to the matching typed variant.
    pub(crate) fn from_io(path: impl Into<String>, err: io::Error) -> Self {
        let path = path.into();
        match err.kind() {
            io::ErrorKind::NotFound => FsError::NotFound(path),
            io::ErrorKind::AlreadyExists => FsError::AlreadyExists(path),
            io::ErrorKind::NotADirectory => FsError::NotADirectory(path),
            _ => FsError::Io { path, source: err },
        }
    }

    pub(crate) fn invalid(path: impl Into<String>, reason: &'static str) -> Self {
        FsError::InvalidOperation {
            path: path.into(),
            reason,
        }
    }
}

/// Result alias used across the crate.
pub type Result<T, E = FsError> = std::result::Result<T, E>;
