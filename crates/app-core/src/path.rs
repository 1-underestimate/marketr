//! Workspace-relative paths.

use std::borrow::Borrow;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::error::{FsError, NameError, Result};

/// A normalized path relative to the workspace root.
///
/// Components are joined with `/`; the root is the empty string. A `RelPath`
/// never contains `..`, `.`, empty components, or a drive/root prefix, so it
/// can not escape the root lexically. (Symlinks are checked separately when
/// the path is resolved on disk.)
#[derive(Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelPath(String);

/// Compares names the way the file system usually does (ASCII
/// case-insensitive on Windows and macOS).
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// True for the `.git` folder name (case-insensitive where the file system is).
pub(crate) fn is_git_name(name: &str) -> bool {
    same_name(name, ".git")
}

fn is_separator(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

impl RelPath {
    /// The workspace root.
    pub fn root() -> Self {
        RelPath(String::new())
    }

    /// Parses and normalizes a relative path.
    ///
    /// Accepts `/` (and `\` on Windows) as separators, drops empty and `.`
    /// components. `""` and `"."` mean the root. Rejects absolute paths,
    /// drive prefixes and `..` with [`FsError::OutsideRoot`].
    pub fn new(path: &str) -> Result<Self> {
        if path.contains('\0') {
            return Err(FsError::InvalidName {
                name: path.to_owned(),
                reason: NameError::ControlChar,
            });
        }
        if path.starts_with(is_separator) {
            return Err(FsError::OutsideRoot(path.to_owned()));
        }
        let mut out = String::with_capacity(path.len());
        for comp in path.split(is_separator) {
            match comp {
                "" | "." => continue,
                ".." => return Err(FsError::OutsideRoot(path.to_owned())),
                // A colon is a drive prefix or an alternate data stream on Windows.
                _ if cfg!(windows) && comp.contains(':') => {
                    return Err(FsError::OutsideRoot(path.to_owned()));
                }
                _ => {}
            }
            if !out.is_empty() {
                out.push('/');
            }
            out.push_str(comp);
        }
        Ok(RelPath(out))
    }

    /// Wraps an already-normalized string (internal use).
    pub(crate) fn from_normalized(s: String) -> Self {
        RelPath(s)
    }

    /// The path as a `/`-separated string; empty for the root.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// True for the workspace root.
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// The last component, or `None` for the root.
    pub fn name(&self) -> Option<&str> {
        if self.is_root() {
            None
        } else {
            self.0.rsplit('/').next()
        }
    }

    /// The parent folder, or `None` for the root.
    pub fn parent(&self) -> Option<RelPath> {
        if self.is_root() {
            return None;
        }
        Some(match self.0.rfind('/') {
            Some(i) => RelPath(self.0[..i].to_owned()),
            None => RelPath::root(),
        })
    }

    /// Joins a relative path (parsed with the same rules as [`RelPath::new`]).
    pub fn join(&self, rel: &str) -> Result<RelPath> {
        let rel = RelPath::new(rel)?;
        Ok(self.join_rel(&rel))
    }

    /// Iterates over the components; empty for the root.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|c| !c.is_empty())
    }

    /// Number of components (0 for the root).
    pub fn depth(&self) -> usize {
        self.components().count()
    }

    /// Component-wise prefix test (`a/b` is under `a`, `a/bc` is not under `a/b`).
    pub fn starts_with(&self, base: &RelPath) -> bool {
        if base.is_root() {
            return true;
        }
        match self.0.strip_prefix(base.as_str()) {
            Some(rest) => rest.is_empty() || rest.starts_with('/'),
            None => false,
        }
    }

    /// Displayable form: `.` for the root.
    pub(crate) fn label(&self) -> String {
        if self.is_root() {
            ".".to_owned()
        } else {
            self.0.clone()
        }
    }

    /// Appends one already-validated name.
    pub(crate) fn child(&self, name: &str) -> RelPath {
        if self.is_root() {
            RelPath(name.to_owned())
        } else {
            let mut s = String::with_capacity(self.0.len() + 1 + name.len());
            s.push_str(&self.0);
            s.push('/');
            s.push_str(name);
            RelPath(s)
        }
    }

    pub(crate) fn join_rel(&self, rel: &RelPath) -> RelPath {
        if rel.is_root() {
            self.clone()
        } else {
            self.child(rel.as_str())
        }
    }

    /// True if any component is `.git`.
    pub(crate) fn touches_git(&self) -> bool {
        self.components().any(is_git_name)
    }

    /// Lexical absolute path under `root`, one component at a time (keeps
    /// Windows verbatim roots valid).
    pub(crate) fn to_abs(&self, root: &Path) -> PathBuf {
        let mut abs = root.to_path_buf();
        for comp in self.components() {
            abs.push(comp);
        }
        abs
    }
}

impl fmt::Display for RelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for RelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RelPath({:?})", self.0)
    }
}

impl AsRef<str> for RelPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for RelPath {
    fn borrow(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> String {
        RelPath::new(s).unwrap().as_str().to_owned()
    }

    #[test]
    fn normalizes() {
        assert_eq!(ok(""), "");
        assert_eq!(ok("."), "");
        assert_eq!(ok("a/b"), "a/b");
        assert_eq!(ok("a//b/"), "a/b");
        assert_eq!(ok("./a/./b"), "a/b");
        #[cfg(windows)]
        assert_eq!(ok("a\\b"), "a/b");
    }

    #[test]
    fn rejects_escapes() {
        for bad in ["..", "a/../b", "../x", "/etc/passwd", "a/.."] {
            assert!(
                matches!(RelPath::new(bad), Err(FsError::OutsideRoot(_))),
                "{bad}"
            );
        }
        #[cfg(windows)]
        for bad in [
            "C:\\Windows",
            "C:/Windows",
            "C:x",
            "\\\\server\\share",
            "\\\\?\\C:\\x",
            "\\x",
            "file.txt:stream",
            "a\\..\\..\\x",
        ] {
            assert!(
                matches!(RelPath::new(bad), Err(FsError::OutsideRoot(_))),
                "{bad}"
            );
        }
        assert!(matches!(
            RelPath::new("a\0b"),
            Err(FsError::InvalidName { .. })
        ));
    }

    #[test]
    fn parts() {
        let p = RelPath::new("a/b/c.md").unwrap();
        assert_eq!(p.name(), Some("c.md"));
        assert_eq!(p.parent().unwrap().as_str(), "a/b");
        assert_eq!(p.depth(), 3);
        assert_eq!(RelPath::new("a").unwrap().parent(), Some(RelPath::root()));
        assert_eq!(RelPath::root().parent(), None);
        assert_eq!(RelPath::root().name(), None);
        assert!(p.starts_with(&RelPath::new("a/b").unwrap()));
        assert!(p.starts_with(&RelPath::root()));
        assert!(!p.starts_with(&RelPath::new("a/bc").unwrap()));
        assert!(
            !RelPath::new("a/bc")
                .unwrap()
                .starts_with(&RelPath::new("a/b").unwrap())
        );
        assert_eq!(RelPath::root().join("x/y").unwrap().as_str(), "x/y");
        assert!(RelPath::root().join("../x").is_err());
        assert!(RelPath::new("x/.git/HEAD").unwrap().touches_git());
        assert!(!RelPath::new("x/.github").unwrap().touches_git());
    }
}
