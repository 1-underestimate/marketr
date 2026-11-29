//! Platform-specific pieces: no-replace rename, entry metadata, on-disk
//! names, Win32 path forms, link copies and trash errors.

use std::ffi::OsString;
use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::workspace::EntryKind;

/// Metadata the tree needs for one entry.
#[derive(Default)]
pub(crate) struct EntryInfo {
    pub hidden_attr: bool,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

pub(crate) fn info_from(meta: &Metadata, kind: EntryKind) -> EntryInfo {
    let is_file = kind == EntryKind::File;
    EntryInfo {
        hidden_attr: hidden_attr(meta),
        size: is_file.then_some(meta.len()),
        modified: if is_file { meta.modified().ok() } else { None },
    }
}

/// On Windows the metadata comes with the directory enumeration (no extra
/// system call), so it is read for every entry to get the hidden attribute.
#[cfg(windows)]
pub(crate) fn entry_info(item: &DirEntry, kind: EntryKind) -> EntryInfo {
    item.metadata()
        .map(|m| info_from(&m, kind))
        .unwrap_or_default()
}

/// Elsewhere metadata costs one `lstat`, so only files (which need size and
/// modification time) pay for it. Hidden means dotfile.
#[cfg(not(windows))]
pub(crate) fn entry_info(item: &DirEntry, kind: EntryKind) -> EntryInfo {
    if kind != EntryKind::File {
        return EntryInfo::default();
    }
    item.metadata()
        .map(|m| info_from(&m, kind))
        .unwrap_or_default()
}

#[cfg(windows)]
fn hidden_attr(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;
    meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

#[cfg(not(windows))]
fn hidden_attr(_meta: &Metadata) -> bool {
    false
}

/// The last component of the existing entry `abs` as stored on disk: the
/// real case and, on Windows, the long name for an 8.3 alias (`GIT~1` gives
/// `.git`). A link is not followed.
#[cfg(windows)]
pub(crate) fn disk_name(abs: &Path, _meta: &Metadata) -> io::Result<OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};

    let given = abs.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    // `FindFirstFileW` reads these as wildcards; no stored name contains them.
    if given
        .encode_wide()
        .any(|c| matches!(c, 0x22 | 0x2A | 0x3C | 0x3E | 0x3F))
    {
        return Ok(given.to_owned());
    }
    let wide: Vec<u16> = abs.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: `wide` is NUL-terminated and `data` is a valid out pointer.
    let handle = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE {
        // The entry exists (the caller has its metadata); keep the name.
        return Ok(given.to_owned());
    }
    // SAFETY: `handle` came from a successful `FindFirstFileW`.
    unsafe { FindClose(handle) };
    fn until_nul(units: &[u16]) -> OsString {
        let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        OsString::from_wide(&units[..len])
    }
    let long = until_nul(&data.cFileName);
    let short = until_nul(&data.cAlternateFileName);
    // The query is a pattern with DOS rules (`victim.` also matches
    // `victim`), so only trust a hit whose long or short name is the one asked for.
    let asked = given.to_string_lossy().to_lowercase();
    let is = |n: &OsString| !n.is_empty() && n.to_string_lossy().to_lowercase() == asked;
    if is(&long) || is(&short) {
        Ok(long)
    } else {
        Ok(given.to_owned())
    }
}

/// macOS file systems are usually case-insensitive; `realpath` returns the
/// stored case. Links are not resolved, so their name is kept as given.
#[cfg(target_os = "macos")]
pub(crate) fn disk_name(abs: &Path, meta: &Metadata) -> io::Result<OsString> {
    let given = abs.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    if meta.file_type().is_symlink() {
        return Ok(given.to_owned());
    }
    let canon = fs::canonicalize(abs)?;
    Ok(canon.file_name().unwrap_or(given).to_owned())
}

/// Case-sensitive file systems: the name is the identity.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn disk_name(abs: &Path, _meta: &Metadata) -> io::Result<OsString> {
    let given = abs.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    Ok(given.to_owned())
}

/// True if Win32 path parsing keeps every component of `path` as it is.
///
/// Win32 strips trailing dots and spaces from each component (`victim.`
/// becomes `victim`), and Windows 10 maps device names (`CON`, `nul.txt`)
/// to devices. A verbatim `\\?\` path with such a component names a
/// different file once the prefix is dropped. Always true elsewhere.
pub(crate) fn survives_win32_parsing(path: &Path) -> bool {
    if !cfg!(windows) {
        return true;
    }
    use std::path::Component;
    path.components().all(|c| match c {
        Component::Normal(name) => {
            let lossy = name.to_string_lossy();
            !(lossy.ends_with('.')
                || lossy.ends_with(' ')
                || crate::name::is_reserved_device_name(&lossy))
        }
        Component::CurDir | Component::ParentDir => false,
        Component::Prefix(_) | Component::RootDir => true,
    })
}

/// `path` in the ordinary form that other programs accept.
///
/// [`crate::Workspace::root`] and [`crate::Workspace::resolve`] return
/// verbatim paths on Windows (`\\?\C:\...`), which some tools reject or
/// misread (`cmd.exe` as a working folder, file URLs, older CLIs). This
/// drops the prefix (`C:\...`, `\\server\share\...`) only when the plain
/// form names the same file: shorter than 260 UTF-16 units, and no component
/// ending in a dot or space or being a device name. Otherwise, and on other
/// platforms, the path is returned unchanged.
pub fn plain_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(plain) = windows_plain(path) {
        return plain;
    }
    path.to_path_buf()
}

#[cfg(windows)]
fn windows_plain(path: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    /// `MAX_PATH`, including the terminating NUL.
    const MAX_PATH: usize = 260;

    let mut comps = path.components();
    let Some(Component::Prefix(prefix)) = comps.next() else {
        return None;
    };
    let mut plain = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => PathBuf::from(format!("{}:\\", char::from(letter))),
        Prefix::VerbatimUNC(server, share) => {
            let mut s = OsString::from(r"\\");
            s.push(server);
            s.push(r"\");
            s.push(share);
            s.push(r"\");
            PathBuf::from(s)
        }
        _ => return None,
    };
    for comp in comps {
        match comp {
            Component::RootDir => {}
            Component::Normal(name) => plain.push(name),
            _ => return None,
        }
    }
    let short_enough = plain.as_os_str().encode_wide().count() < MAX_PATH;
    (short_enough && survives_win32_parsing(&plain)).then_some(plain)
}

/// Renames `from` to `to`, failing with `AlreadyExists` instead of replacing
/// an existing `to`. Atomic on Windows (`MoveFileExW` without
/// `MOVEFILE_REPLACE_EXISTING`).
#[cfg(windows)]
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }
    let (from_w, to_w) = (wide(from), wide(to));
    // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call.
    let ok = unsafe { MoveFileExW(from_w.as_ptr(), to_w.as_ptr(), 0) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Replaces `to` with the file `from` in one step (same folder): readers
/// see the old or the new file, never a partial one.
///
/// Windows: `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` and
/// `MOVEFILE_WRITE_THROUGH` (returns once the rename is on disk). Virus
/// scanners and indexers briefly open new files without sharing access, so
/// "access denied" and sharing violations are retried for about 150ms.
#[cfg(windows)]
pub(crate) fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::time::Duration;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
    const TRANSIENT: [i32; 3] = [5, 32, 33];
    const RETRIES: u64 = 5;

    let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() };
    let (from_w, to_w) = (wide(from), wide(to));
    let mut attempt = 0;
    loop {
        // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call.
        let ok = unsafe {
            MoveFileExW(
                from_w.as_ptr(),
                to_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        let transient = err.raw_os_error().is_some_and(|c| TRANSIENT.contains(&c));
        if !transient || attempt == RETRIES {
            return Err(err);
        }
        attempt += 1;
        std::thread::sleep(Duration::from_millis(10 * attempt));
    }
}

/// `rename` replaces atomically; the folder is synced so the new name is
/// on disk too (best effort: not every file system supports it).
#[cfg(not(windows))]
pub(crate) fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)?;
    if let Some(dir) = to.parent()
        && let Ok(dir) = fs::File::open(dir)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Check-then-rename. A case-only rename of the same file is allowed (it
/// "exists" on case-insensitive file systems such as APFS).
#[cfg(not(windows))]
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    match fs::symlink_metadata(to) {
        Ok(existing) => {
            let same =
                is_case_only_change(from, to) && same_file(&fs::symlink_metadata(from)?, &existing);
            if !same {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    fs::rename(from, to)
}

#[cfg(not(windows))]
fn is_case_only_change(from: &Path, to: &Path) -> bool {
    let names = (
        from.file_name().and_then(|n| n.to_str()),
        to.file_name().and_then(|n| n.to_str()),
    );
    match names {
        (Some(a), Some(b)) => {
            from.parent() == to.parent() && a != b && a.to_lowercase() == b.to_lowercase()
        }
        _ => false,
    }
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(any(unix, windows)))]
fn same_file(_a: &Metadata, _b: &Metadata) -> bool {
    false
}

/// Recreates the symlink `src` at `dst`, pointing at the same target.
#[cfg(unix)]
pub(crate) fn copy_link(src: &Path, dst: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dst)
}

/// Recreates the link `src` at `dst`, pointing at the same target.
///
/// A junction becomes a junction again (no privilege needed); a symbolic
/// link needs Developer Mode or admin rights, and that error is returned.
#[cfg(windows)]
pub(crate) fn copy_link(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::fs::{FileTypeExt, symlink_dir, symlink_file};
    let data = reparse::read(src)?;
    if reparse::is_junction(&data) {
        fs::create_dir(dst)?;
        if let Err(e) = reparse::write(dst, &data) {
            // Only the empty folder created above is removed.
            let _ = fs::remove_dir(dst);
            return Err(e);
        }
        return Ok(());
    }
    let target = fs::read_link(src)?;
    if fs::symlink_metadata(src)?.file_type().is_symlink_dir() {
        symlink_dir(target, dst)
    } else {
        symlink_file(target, dst)
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn copy_link(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "symlinks are not supported on this platform",
    ))
}

/// Removes a link (not its target). Folder links on Windows need `remove_dir`.
pub(crate) fn remove_link(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if fs::symlink_metadata(path)?.file_type().is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    fs::remove_file(path)
}

/// Raw reparse data, for copying junctions as they are.
#[cfg(windows)]
mod reparse {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, MAXIMUM_REPARSE_DATA_BUFFER_SIZE,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    // winioctl.h and winnt.h.
    const FSCTL_GET_REPARSE_POINT: u32 = 0x0009_00A8;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    fn open(path: &Path, write: bool) -> io::Result<File> {
        let mut opts = OpenOptions::new();
        if write {
            opts.read(true).write(true);
        } else {
            opts.access_mode(0);
        }
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
    }

    /// The reparse data buffer of the link `path` (not followed).
    pub(super) fn read(path: &Path) -> io::Result<Vec<u8>> {
        let file = open(path, false)?;
        // u32 elements keep the buffer aligned for the driver.
        let mut buf = vec![0u32; MAXIMUM_REPARSE_DATA_BUFFER_SIZE as usize / 4];
        let mut len = 0u32;
        // SAFETY: valid handle; the buffer outlives the call and its byte size is passed.
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_GET_REPARSE_POINT,
                ptr::null(),
                0,
                buf.as_mut_ptr().cast(),
                MAXIMUM_REPARSE_DATA_BUFFER_SIZE,
                &mut len,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let bytes: Vec<u8> = buf.iter().flat_map(|w| w.to_le_bytes()).collect();
        Ok(bytes[..(len as usize).min(bytes.len())].to_vec())
    }

    pub(super) fn is_junction(data: &[u8]) -> bool {
        data.get(..4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
            == Some(IO_REPARSE_TAG_MOUNT_POINT)
    }

    /// Sets `data` as the reparse point of the empty folder `path`.
    pub(super) fn write(path: &Path, data: &[u8]) -> io::Result<()> {
        let file = open(path, true)?;
        let len = u32::try_from(data.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let mut returned = 0u32;
        // SAFETY: valid handle; `data` outlives the call and its size is passed.
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                data.as_ptr().cast(),
                len,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

/// A path-free I/O error for a failed trash call, keeping what kind of
/// failure it was (the trash crate's messages contain absolute paths).
pub(crate) fn trash_error(err: &trash::Error) -> io::Error {
    use io::ErrorKind::*;
    match err {
        trash::Error::Os { code, .. } => os_trash_error(*code),
        trash::Error::CouldNotAccess { .. } => {
            io::Error::new(PermissionDenied, "the item could not be accessed")
        }
        trash::Error::CanonicalizePath { .. } => {
            io::Error::new(NotFound, "the folder of the item was not found")
        }
        trash::Error::TargetedRoot => {
            io::Error::new(InvalidInput, "a root folder can not be trashed")
        }
        trash::Error::Unknown { .. } => io::Error::other("the trash operation failed"),
        _ => io::Error::other("the trash operation failed"),
    }
}

/// The text of a trash error that may name the failing item.
pub(crate) fn trash_error_text(err: &trash::Error) -> Option<String> {
    match err {
        trash::Error::Os { description, .. } | trash::Error::Unknown { description } => {
            Some(description.clone())
        }
        trash::Error::CouldNotAccess { target } => Some(target.clone()),
        trash::Error::CanonicalizePath { original } => {
            Some(original.to_string_lossy().into_owned())
        }
        _ => None,
    }
}

/// Maps an `HRESULT` from the Windows shell to an error kind and a fixed text.
#[cfg(windows)]
fn os_trash_error(code: i32) -> io::Error {
    use io::ErrorKind::*;
    let hr = code as u32;
    let win32 = (hr & 0xFFFF) as i32;
    if hr & 0xFFFF_0000 == 0x8007_0000 {
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
        if win32 == 32 || win32 == 33 {
            return io::Error::new(ResourceBusy, format!("the item is in use (0x{hr:08x})"));
        }
        return io::Error::from_raw_os_error(win32);
    }
    // COPYENGINE_E_* from sherrors.h.
    let (kind, text) = match hr {
        0x8027_0027 | 0x8027_0028 => (ResourceBusy, "the item is in use by another process"),
        0x8027_0021 | 0x8027_0022 => (PermissionDenied, "access to the item was denied"),
        0x8027_003F => (PermissionDenied, "the item is read-only"),
        0x8027_0002 => (PermissionDenied, "the operation requires elevation"),
        0x8027_0023 => (NotFound, "the item does not exist"),
        0x8027_0025 => (
            NotConnected,
            "the item is on a disconnected network location",
        ),
        0x8027_0036 | 0x8027_003A => (
            Unsupported,
            "the recycle bin is not available on this drive",
        ),
        0x8027_0037 => (Unsupported, "the item is too large for the recycle bin"),
        0x8027_0038 | 0x8027_001D => (InvalidFilename, "the path is too long for the recycle bin"),
        0x8027_0000 | 0x8027_0001 => (Interrupted, "the operation was cancelled"),
        _ => (Other, "the recycle bin operation failed"),
    };
    io::Error::new(kind, format!("{text} (0x{hr:08x})"))
}

#[cfg(not(windows))]
fn os_trash_error(code: i32) -> io::Error {
    io::Error::other(format!("the trash operation failed (code {code})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win32_parsing_check() {
        assert!(survives_win32_parsing(Path::new("a/b.md")));
        if cfg!(windows) {
            for bad in [
                "victim.",
                "dir./x.md",
                "trail ",
                "a/CON",
                "nul.txt",
                "x/com1.log",
            ] {
                assert!(!survives_win32_parsing(Path::new(bad)), "{bad}");
            }
            assert!(survives_win32_parsing(Path::new(
                r"\\?\C:\Users\x\.git\a.b"
            )));
        }
    }

    #[cfg(windows)]
    #[test]
    fn plain_path_drops_the_verbatim_prefix_only_when_safe() {
        let p = |s: &str| plain_path(Path::new(s));
        assert_eq!(p(r"\\?\C:\Users\x\a.md"), PathBuf::from(r"C:\Users\x\a.md"));
        assert_eq!(p(r"\\?\C:\"), PathBuf::from(r"C:\"));
        assert_eq!(
            p(r"\\?\UNC\srv\share\d\a.md"),
            PathBuf::from(r"\\srv\share\d\a.md")
        );
        assert_eq!(p(r"C:\plain\a.md"), PathBuf::from(r"C:\plain\a.md"));
        for keep in [
            r"\\?\C:\x\victim.",
            r"\\?\C:\x\trail \y",
            r"\\?\C:\x\CON",
            r"\\?\Volume{0b1c2d3e-0000-0000-0000-000000000000}\x",
        ] {
            assert_eq!(p(keep), PathBuf::from(keep), "{keep}");
        }
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(p(&long), PathBuf::from(&long));
    }

    #[cfg(windows)]
    #[test]
    fn trash_errors_are_typed_and_path_free() {
        let e = trash_error(&trash::Error::Os {
            code: 0x8027_0027_u32 as i32,
            description: r"windows error: C:\Users\someone\x.txt: busy".into(),
        });
        assert_eq!(e.kind(), io::ErrorKind::ResourceBusy);
        assert!(!e.to_string().contains("someone"), "{e}");
        let e = trash_error(&trash::Error::Os {
            code: 0x8007_0005_u32 as i32,
            description: String::new(),
        });
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
        let e = trash_error(&trash::Error::CouldNotAccess {
            target: r"C:\Users\someone\x".into(),
        });
        assert!(!e.to_string().contains("someone"));
    }
}
