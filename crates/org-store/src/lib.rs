//! Loading user files and the doors they are written through (`save`; `export` for export output). No GPUI.
use std::path::{Path, PathBuf};

mod atomic;
mod export;
mod rename;
pub use export::{check_export_target, write_export, ExportWrite, ExportWriteError, Replace};
pub use rename::{move_file, MoveError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub len: u64,
    pub mtime: Option<std::time::SystemTime>,
    pub hash: [u8; 32],
}
/// What the buffer believes is on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    File(Disk),
    Absent,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub text: String,
    pub lossy: bool,
    pub disk: Disk,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnDisk {
    Same,
    Changed(Loaded),
    Missing,
}
/// An Emacs lock; `owner` is "user@host.pid".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmacsLock {
    pub lock_path: PathBuf,
    pub owner: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    Lossy,
    Protected(String),
    Locked(EmacsLock),
    Conflict(OnDisk),
    Io(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum External {
    Ignore,
    Reload(Loaded),
    Conflict(OnDisk),
}
pub struct SaveRequest<'a> {
    pub path: &'a Path,
    pub text: &'a str,
    pub expect: &'a Expect,
    pub lossy: bool,
    pub ignore_lock: bool,
}

pub fn hash(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

fn decode(bytes: Vec<u8>, meta: &std::fs::Metadata) -> Loaded {
    let disk = Disk { len: bytes.len() as u64, mtime: meta.modified().ok(), hash: hash(&bytes) };
    match String::from_utf8(bytes) {
        Ok(text) => Loaded { text, lossy: false, disk },
        Err(e) => Loaded { text: String::from_utf8_lossy(e.as_bytes()).into_owned(), lossy: true, disk },
    }
}

thread_local! {
    static LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread has called `load` (a test seam: the agenda must read the index only).
pub fn load_count() -> usize {
    LOADS.with(std::cell::Cell::get)
}

pub fn load(path: &Path) -> std::io::Result<Loaded> {
    LOADS.with(|c| c.set(c.get() + 1));
    let bytes = std::fs::read(path)?;
    let meta = std::fs::metadata(path)?;
    Ok(decode(bytes, &meta))
}

/// Always reads and hashes.
pub fn verify(path: &Path, known: &Expect) -> std::io::Result<OnDisk> {
    match load(path) {
        Ok(l) => Ok(match known {
            Expect::File(d) if d.hash == l.disk.hash => OnDisk::Same,
            _ => OnDisk::Changed(l),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(if matches!(known, Expect::Absent) { OnDisk::Same } else { OnDisk::Missing })
        }
        Err(e) => Err(e),
    }
}

/// Stats first; reads only when the length or mtime moved.
pub fn quick_check(path: &Path, known: &Expect) -> std::io::Result<OnDisk> {
    match (std::fs::metadata(path), known) {
        (Ok(m), Expect::File(d)) if m.len() == d.len && m.modified().ok() == d.mtime => Ok(OnDisk::Same),
        (Err(e), Expect::Absent) if e.kind() == std::io::ErrorKind::NotFound => Ok(OnDisk::Same),
        _ => verify(path, known),
    }
}

fn lock_beside(p: &Path) -> Option<EmacsLock> {
    let name = p.file_name()?.to_string_lossy().into_owned();
    let lock_path = p.with_file_name(format!(".#{name}"));
    let meta = std::fs::symlink_metadata(&lock_path).ok()?; // dangling symlinks count
    let raw = if meta.is_file() {
        use std::io::Read;
        let mut buf = Vec::new();
        std::fs::File::open(&lock_path).ok().and_then(|f| f.take(256).read_to_end(&mut buf).ok())?;
        Some(String::from_utf8_lossy(&buf).into_owned())
    } else {
        // Emacs writes the lock as a link whose target is the owner; read_link succeeds only on links.
        // A FIFO or device is still a lock and is never opened.
        std::fs::read_link(&lock_path).ok().map(|t| t.to_string_lossy().into_owned())
    };
    let owner = raw.and_then(|s| {
        let head = s.rsplit_once(':').map_or(s.as_str(), |(h, _)| h).trim().to_string();
        (!head.is_empty()).then_some(head)
    });
    Some(EmacsLock { lock_path, owner })
}

/// An Emacs lock `.#<name>` next to the file, or next to its canonical path. Never writes or removes it.
pub fn emacs_lock(path: &Path) -> Option<EmacsLock> {
    if let Some(l) = lock_beside(path) {
        return Some(l);
    }
    let canon = std::fs::canonicalize(path).ok()?;
    if canon != path { lock_beside(&canon) } else { None }
}

/// What to do about the on-disk state seen on a focus or watcher check.
pub fn decide(on_disk: OnDisk, dirty: bool) -> External {
    match on_disk {
        OnDisk::Same => External::Ignore,
        OnDisk::Changed(l) if !dirty => External::Reload(l),
        other => External::Conflict(other),
    }
}

/// The checks before any write: lossy, then the guard, then the lock, then the hash.
fn check(req: &SaveRequest) -> Result<(), SaveError> {
    if req.lossy {
        return Err(SaveError::Lossy);
    }
    if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
        org_index::protect::check_not_protected(req.path, &[]).map_err(SaveError::Protected)?;
    }
    if !req.ignore_lock {
        if let Some(lock) = emacs_lock(req.path) {
            return Err(SaveError::Locked(lock));
        }
    }
    match verify(req.path, req.expect).map_err(|e| SaveError::Io(e.to_string()))? {
        OnDisk::Same => Ok(()),
        other => Err(SaveError::Conflict(other)),
    }
}

/// The write step. `Absent` never replaces: a file that appeared since the check stays.
fn publish(path: &Path, bytes: &[u8], expect: &Expect) -> Result<(), SaveError> {
    let io = |e: std::io::Error| SaveError::Io(e.to_string());
    match expect {
        Expect::File(_) => atomic::write_atomic(path, bytes).map_err(io),
        Expect::Absent => match atomic::write_new(path, bytes) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => match verify(path, expect).map_err(io)? {
                // Something is there but reads as absent. Not `Conflict(Same)`: Keep mine would loop on it.
                OnDisk::Same => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    Err(SaveError::Io(format!("{name} is a link to a missing file; nothing was written")))
                }
                other => Err(SaveError::Conflict(other)),
            },
            r => r.map_err(io),
        },
    }
}

/// Writes only after the file on disk still matches what the buffer expects, in one synchronous call.
pub fn save(req: &SaveRequest) -> Result<Disk, SaveError> {
    check(req)?;
    let bytes = req.text.as_bytes();
    publish(req.path, bytes, req.expect)?;
    let meta = std::fs::metadata(req.path).map_err(|e| SaveError::Io(e.to_string()))?;
    Ok(Disk { len: bytes.len() as u64, mtime: meta.modified().ok(), hash: hash(bytes) })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    First,
    Second,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairResult {
    Both(Disk, Disk),
    FirstOnly { first: Disk, error: SaveError },
    Neither { side: Side, error: SaveError },
}

/// Two files, both checked before the first write; `first` (the target) is written first.
pub fn save_pair(first: &SaveRequest, second: &SaveRequest) -> PairResult {
    if let Err(error) = check(first) {
        return PairResult::Neither { side: Side::First, error };
    }
    if let Err(error) = check(second) {
        return PairResult::Neither { side: Side::Second, error };
    }
    let a = match save(first) {
        Ok(d) => d,
        Err(error) => return PairResult::Neither { side: Side::First, error },
    };
    match save(second) {
        Ok(b) => PairResult::Both(a, b),
        Err(error) => PairResult::FirstOnly { first: a, error },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No early check here: the publish itself must refuse a file that appeared.
    #[test]
    fn absent_save_publish_never_replaces() {
        let d = tempfile::TempDir::new().unwrap();
        let p = d.path().join("a.org");
        std::fs::write(&p, b"old").unwrap(); // gate: allowed
        match publish(&p, b"new", &Expect::Absent) {
            Err(SaveError::Conflict(OnDisk::Changed(l))) => assert_eq!(l.text, "old"),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
    }
}
