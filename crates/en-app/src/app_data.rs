//! The app data folder: the only place en-app writes. Atomic writes of plain file names.
use std::io::Write;
use std::path::{Path, PathBuf};

/// Minibuffer and file history, one file for all prompts.
pub const HISTORY_FILE: &str = "minibuffer-history.json";

pub struct AppData {
    pub dir: PathBuf,
}

impl AppData {
    /// Refuses a dir inside a protected path (the user's org folders) or inside/equal to a root.
    pub fn new(dir: PathBuf, roots: &[&Path]) -> Result<AppData, String> {
        org_index::protect::check_not_protected(&dir, roots)
            .map_err(|p| format!("refusing app data inside {p}"))?;
        Ok(AppData { dir })
    }

    pub fn read(&self, name: &str) -> Option<String> {
        if !plain_name(name) {
            return None;
        }
        std::fs::read_to_string(self.dir.join(name)).ok()
    }

    /// Atomic: temp file in the same dir, fsync, rename. `name` must be a plain file name.
    pub fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        if !plain_name(name) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("not a plain file name: {name:?}"),
            ));
        }
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!(".{name}.{}.emacsnext-tmp", std::process::id()));
        let res = (|| {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&tmp, self.dir.join(name))
        })();
        if res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        res
    }

    /// Deletes a plain file name in the app data folder; a missing file is `Ok`.
    pub fn remove(&self, name: &str) -> std::io::Result<()> {
        if !plain_name(name) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("not a plain file name: {name:?}"),
            ));
        }
        match std::fs::remove_file(self.dir.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
        && !name.contains(':')
}

/// The app data folder under `base` (`dirs::data_local_dir()`): `orgzero/`. The product used to be
/// called orgsidian, and before that emacsnext; when `orgzero/` does not exist and an old folder does
/// (`orgsidian/` first, else `emacsnext/`) it is renamed to the new name once (no overwrite, no merge,
/// no copy, nothing deleted). If that rename fails the old folder is used for this run, with a note
/// for the echo.
pub fn default_dir(base: &Path) -> (PathBuf, Option<String>) {
    let new = base.join("orgzero");
    // `symlink_metadata`: a dangling or odd entry still counts as "exists", so nothing is overwritten.
    if std::fs::symlink_metadata(&new).is_ok() {
        return (new, None);
    }
    for name in ["orgsidian", "emacsnext"] {
        let old = base.join(name);
        if !old.is_dir() {
            continue;
        }
        return match std::fs::rename(&old, &new) {
            Ok(()) => (new, None),
            Err(e) => {
                let note = format!("could not move settings folder to orgzero ({e}); using the old {name} folder this run");
                (old, Some(note))
            }
        };
    }
    (new, None)
}
