//! Shared fixtures. Everything lives in per-test temp dirs.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use app_core::{Entry, Workspace};
use tempfile::TempDir;

pub fn workspace() -> (TempDir, Workspace) {
    let dir = tempfile::tempdir().expect("tempdir");
    let ws = Workspace::open(dir.path()).expect("open workspace");
    (dir, ws)
}

/// Absolute path of a `/`-separated relative path under `root`.
pub fn abs(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for c in rel.split('/').filter(|c| !c.is_empty()) {
        p.push(c);
    }
    p
}

pub fn write(root: &Path, rel: &str, content: &str) {
    let p = abs(root, rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(p, content).unwrap();
}

pub fn touch(root: &Path, rel: &str) {
    write(root, rel, "");
}

pub fn mkdir(root: &Path, rel: &str) {
    fs::create_dir_all(abs(root, rel)).unwrap();
}

pub fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(abs(root, rel)).unwrap()
}

pub fn exists(root: &Path, rel: &str) -> bool {
    fs::symlink_metadata(abs(root, rel)).is_ok()
}

pub fn names(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

pub fn find<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
    entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} not in {:?}", names(entries)))
}

/// Creates a directory link (symlink, or a junction on Windows when
/// symlinks need privileges). Returns false if the OS allows neither.
pub fn try_dir_link(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_dir(target, link).is_ok() {
            return true;
        }
        std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
            && link.exists()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        false
    }
}

/// Creates a file symlink; false if the OS refuses (Windows without
/// Developer Mode).
pub fn try_file_link(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        false
    }
}

/// Creates a Windows junction (no privilege needed); false if it fails.
#[cfg(windows)]
pub fn try_junction(target: &Path, link: &Path) -> bool {
    std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
        && fs::symlink_metadata(link).is_ok()
}

/// The 8.3 short name of an existing entry, if the volume has one for it.
#[cfg(windows)]
pub fn short_name(path: &Path) -> Option<String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    // SAFETY: NUL-terminated input; the output buffer length is passed.
    let len = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 || len as usize >= buf.len() {
        return None;
    }
    let short = PathBuf::from(std::ffi::OsString::from_wide(&buf[..len as usize]));
    let name = short.file_name()?.to_str()?.to_owned();
    let long = path.file_name()?.to_str()?;
    (!name.eq_ignore_ascii_case(long)).then_some(name)
}

/// Opens `path` with no sharing, so other opens fail until it is dropped.
#[cfg(windows)]
pub fn lock(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .expect("lock file")
}
