//! The only file that writes a user file's bytes: temp file beside the target, fsync, rename.
use crate::rename::rename_noreplace;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// A temp path in the SAME directory as `target` (rename is only atomic within one filesystem). The pid
/// and a counter make the name unique per call.
fn temp_beside(target: &Path) -> PathBuf {
    let mut tmp: PathBuf = target.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let stem = target.file_name().and_then(|s| s.to_str()).unwrap_or("document");
    let unique = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    tmp.push(format!(".{stem}.{}-{unique}.emacsnext-tmp", std::process::id()));
    tmp
}

/// `create_new` (O_EXCL): anything already at the temp path, a planted symlink included, is never
/// opened or followed.
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::File::create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Make a rename in `target`'s folder durable; best effort, some filesystems refuse.
fn sync_dir_of(target: &Path) {
    #[cfg(unix)]
    if let Some(dir) = target.parent() {
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = target;
}

/// Temp file beside the target, fsync, then rename over the target. The target is canonicalised
/// first so a symlink survives and the real file gets the new contents. No directory is created.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let tmp = temp_beside(&target);

    let result = (|| -> io::Result<()> {
        write_synced(&tmp, bytes)?;
        // Keep the original mode: a private 0600 file must not become 0644.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(&target) {
                fs::set_permissions(&tmp, fs::Permissions::from_mode(meta.permissions().mode()))?;
            }
        }
        fs::rename(&tmp, &target)?;
        sync_dir_of(&target);
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// A new file only: temp beside, fsync, then the OS no-replace rename. A file already at `path`
/// (a symlink included) stays and the error is `AlreadyExists`. No directory is created.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = temp_beside(path);
    let result = write_synced(&tmp, bytes).and_then(|()| rename_noreplace(&tmp, path));
    match result {
        Ok(()) => sync_dir_of(path),
        Err(_) => {
            let _ = fs::remove_file(&tmp);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{write_atomic, write_new};
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn no_temp_left_on_failure() {
        let d = TempDir::new().unwrap();
        let target = d.path().join("a.org");
        fs::create_dir(&target).unwrap(); // gate: allowed
        assert!(write_atomic(&target, b"x").is_err());
        let names: Vec<String> =
            fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["a.org".to_string()], "no .emacsnext-tmp left: {names:?}");
    }

    /// No early existence check here: the publishing rename itself must refuse.
    #[test]
    fn write_new_never_replaces() {
        let d = TempDir::new().unwrap();
        let p = d.path().join("out.pdf");
        fs::write(&p, b"old").unwrap(); // gate: allowed
        assert_eq!(write_new(&p, b"new").unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&p).unwrap(), b"old");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1, "temp removed");
    }

    #[test]
    fn concurrent_saves_never_mix() {
        let d = TempDir::new().unwrap();
        let p = d.path().join("a.org");
        let a = vec![b'a'; 200_000];
        let b = vec![b'b'; 200_000];
        std::thread::scope(|s| {
            for i in 0..8 {
                let (p, a, b) = (&p, &a, &b);
                s.spawn(move || write_atomic(p, if i % 2 == 0 { a } else { b }).unwrap());
            }
        });
        let got = fs::read(&p).unwrap();
        assert!(got == a || got == b);
    }
}
