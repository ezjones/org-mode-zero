//! The one door a user file is renamed through. It never replaces a file and never crosses volumes.
//! No `std::fs::rename` (it overwrites), no copy and delete.
use crate::{emacs_lock, EmacsLock};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    Exists(PathBuf),
    OtherVolume,
    Locked(EmacsLock),
    Protected(String),
    OutsideRoot,
    NotFound,
    Io(String),
}

fn io_err(e: io::Error) -> MoveError {
    MoveError::Io(e.to_string())
}

/// EXDEV on Unix, ERROR_NOT_SAME_DEVICE on Windows.
fn is_other_volume(e: &io::Error) -> bool {
    #[cfg(unix)]
    return e.raw_os_error() == Some(18);
    #[cfg(windows)]
    return e.raw_os_error() == Some(17);
    #[cfg(not(any(unix, windows)))]
    return {
        let _ = e;
        false
    };
}

/// Moves `from` into the folder `to_dir` (inside `root`, which must exist) under its own file name and
/// returns the new path. A symlink is moved, not resolved.
pub fn move_file(from: &Path, to_dir: &Path, root: &Path) -> Result<PathBuf, MoveError> {
    let name = from.file_name().ok_or(MoveError::NotFound)?;
    if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
        for p in [from.to_path_buf(), to_dir.join(name)] {
            org_index::protect::check_not_protected(&p, &[]).map_err(MoveError::Protected)?;
        }
    }
    if let Err(e) = std::fs::symlink_metadata(from) {
        return Err(if e.kind() == io::ErrorKind::NotFound { MoveError::NotFound } else { io_err(e) });
    }
    let root = std::fs::canonicalize(root).map_err(io_err)?;
    let parent = from.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let from_c = std::fs::canonicalize(parent).map_err(io_err)?.join(name); // never `from` itself
    let to_dir_c = std::fs::canonicalize(to_dir).map_err(|_| MoveError::OutsideRoot)?;
    if !to_dir_c.is_dir() || !from_c.starts_with(&root) || !to_dir_c.starts_with(&root) {
        return Err(MoveError::OutsideRoot);
    }
    if let Some(lock) = emacs_lock(&from_c) {
        return Err(MoveError::Locked(lock));
    }
    let to = to_dir_c.join(name);
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err(MoveError::Exists(to)); // friendlier message only; the rename below is the real check
    }
    match rename_noreplace(&from_c, &to) {
        Ok(()) => Ok(to),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(MoveError::Exists(to)),
        Err(e) if is_other_volume(&e) => Err(MoveError::OtherVolume),
        Err(e) => Err(io_err(e)),
    }
}

/// Renames `from` to `to`, failing with `AlreadyExists` when `to` exists. The OS decides, atomically.
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    imp(from, to)
}

#[cfg(target_os = "linux")]
fn imp(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e));
    let (f, t) = (c(from)?, c(to)?);
    // SAFETY: both pointers are valid NUL-terminated strings that outlive the call.
    let r = unsafe { libc::renameat2(libc::AT_FDCWD, f.as_ptr(), libc::AT_FDCWD, t.as_ptr(), libc::RENAME_NOREPLACE) };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        // The filesystem or kernel lacks RENAME_NOREPLACE: link refuses an existing target too.
        Some(libc::EINVAL) | Some(libc::ENOSYS) => link_then_unlink(from, to),
        _ => Err(e),
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn imp(from: &Path, to: &Path) -> io::Result<()> {
    link_then_unlink(from, to)
}

#[cfg(unix)]
fn link_then_unlink(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::hard_link(from, to)?; // fails with AlreadyExists, EXDEV
    std::fs::remove_file(from)
}

#[cfg(windows)]
fn imp(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (f, t) = (wide(from), wide(to));
    // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call. Flags 0: no replace, no copy across volumes.
    let ok = unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), 0) };
    if ok != 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        // ERROR_FILE_EXISTS, ERROR_ALREADY_EXISTS
        Some(80) | Some(183) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        _ => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_noreplace_refuses_existing() {
        let d = tempfile::TempDir::new().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, b"A").unwrap(); // gate: allowed
        std::fs::write(&b, b"B").unwrap(); // gate: allowed
        let e = rename_noreplace(&a, &b).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&a).unwrap(), b"A");
        assert_eq!(std::fs::read(&b).unwrap(), b"B");
    }
}
