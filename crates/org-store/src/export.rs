//! The one door export output is written through. It never replaces a file the user did not confirm,
//! never writes an Org file or the source, and creates no folder. The bytes go through `atomic.rs`.
use crate::{atomic, hash, load, verify, Disk, Expect, OnDisk};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replace {
    Never,
    /// The user confirmed replacing the file that looked like this.
    IfUnchanged(Disk),
}

pub struct ExportWrite<'a> {
    pub path: &'a Path,
    pub bytes: &'a [u8],
    /// The Org file being exported; never written.
    pub source: &'a Path,
    pub replace: Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportWriteError {
    OrgTarget,
    SameAsSource,
    /// Not a regular file, or a dangling symlink.
    NotAFile,
    SpecialName,
    NoFolder,
    Protected(String),
    /// The target exists (found before writing, or by the no-replace rename); ask the user.
    Exists(Disk),
    /// `IfUnchanged`, but the file's hash differs now.
    Changed,
    Io(String),
}

fn io_err(e: io::Error) -> ExportWriteError {
    ExportWriteError::Io(e.to_string())
}

fn file_name(path: &Path) -> Result<String, ExportWriteError> {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or(ExportWriteError::NotAFile)
}

/// Windows drops trailing dots and spaces, so `notes.org.` is `notes.org`.
fn trimmed(name: &str) -> &str {
    name.trim_end_matches(['.', ' '])
}

/// Names the index or Emacs treats specially, and `:` (an NTFS alternate stream).
fn check_special(name: &str) -> Result<(), ExportWriteError> {
    let n = trimmed(name);
    let special = n.starts_with(".#")
        || (n.starts_with('#') && n.ends_with('#'))
        || n.ends_with('~')
        || n.ends_with(".emacsnext-tmp")
        || n.contains(':');
    if special { Err(ExportWriteError::SpecialName) } else { Ok(()) }
}

fn check_not_org(name: &str) -> Result<(), ExportWriteError> {
    let n = trimmed(name).to_ascii_lowercase();
    if n.ends_with(".org") || n.ends_with(".org_archive") { Err(ExportWriteError::OrgTarget) } else { Ok(()) }
}

fn check_guard(path: &Path) -> Result<(), ExportWriteError> {
    if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
        org_index::protect::check_not_protected(path, &[]).map_err(ExportWriteError::Protected)?;
    }
    Ok(())
}

/// Is the existing `target` (canonical) the `source` file? A source that cannot be read is no file.
#[cfg(unix)]
fn is_source(target: &Path, source: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let t = std::fs::metadata(target)?;
    Ok(std::fs::metadata(source).is_ok_and(|s| (s.dev(), s.ino()) == (t.dev(), t.ino())))
}

#[cfg(not(unix))]
fn is_source(target: &Path, source: &Path) -> io::Result<bool> {
    Ok(std::fs::canonicalize(source).is_ok_and(|s| s == target))
}

/// The refusals, without writing; `Ok(Some(disk))` = the target exists (raise the replace bar with it).
pub fn check_export_target(path: &Path, source: &Path) -> Result<Option<Disk>, ExportWriteError> {
    let name = file_name(path)?;
    check_special(&name)?;
    check_not_org(&name)?;
    check_guard(path)?;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(ExportWriteError::NoFolder);
    }
    let exists = match std::fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(io_err(e)),
    };
    // The file type is decided before any read: opening a FIFO would block.
    if exists && !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(ExportWriteError::NotAFile);
    }
    let canon: PathBuf = if exists {
        std::fs::canonicalize(path).map_err(|_| ExportWriteError::NotAFile)?
    } else {
        std::fs::canonicalize(parent).map_err(io_err)?.join(&name)
    };
    check_not_org(&file_name(&canon)?)?;
    check_guard(&canon)?;
    if !exists {
        return Ok(None);
    }
    if is_source(&canon, source).map_err(io_err)? {
        return Err(ExportWriteError::SameAsSource);
    }
    Ok(Some(load(path).map_err(io_err)?.disk))
}

/// `check_export_target`, then the write: `Never` publishes a new file only; `IfUnchanged` replaces
/// only while the hash still matches, compared in the same synchronous call as the write.
pub fn write_export(req: &ExportWrite) -> Result<Disk, ExportWriteError> {
    let existing = check_export_target(req.path, req.source)?;
    match &req.replace {
        Replace::Never => {
            if let Some(disk) = existing {
                return Err(ExportWriteError::Exists(disk));
            }
            if let Err(e) = atomic::write_new(req.path, req.bytes) {
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err(io_err(e));
                }
                // A file appeared since the check: judge it afresh.
                return Err(match check_export_target(req.path, req.source)? {
                    Some(disk) => ExportWriteError::Exists(disk),
                    None => io_err(e),
                });
            }
        }
        Replace::IfUnchanged(disk) => {
            match verify(req.path, &Expect::File(disk.clone())).map_err(io_err)? {
                OnDisk::Same => atomic::write_atomic(req.path, req.bytes).map_err(io_err)?,
                _ => return Err(ExportWriteError::Changed),
            }
        }
    }
    // The bytes are on disk; a failing stat only loses the mtime.
    let mtime = std::fs::metadata(req.path).and_then(|m| m.modified()).ok();
    Ok(Disk { len: req.bytes.len() as u64, mtime, hash: hash(req.bytes) })
}
