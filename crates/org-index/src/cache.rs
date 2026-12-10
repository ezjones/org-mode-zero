//! On-disk index cache. The only place the index crate writes files.
use crate::entry::FileEntry;
use crate::scan::{Index, IndexOptions, OpenStats};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

const VERSION: u64 = 6;

pub fn cache_path(cache_dir: &Path, root: &Path) -> PathBuf {
    let h = blake3::hash(root.to_string_lossy().as_bytes()).to_hex();
    cache_dir.join(format!("index-{}.json", &h.as_str()[..16]))
}

/// Entries from a valid cache for this root; anything wrong (missing, corrupt, old, other root, other `plain_stamps`) is empty.
fn load(cache_dir: &Path, root: &Path, plain_stamps: bool) -> BTreeMap<PathBuf, FileEntry> {
    let Ok(bytes) = std::fs::read(cache_path(cache_dir, root)) else { return BTreeMap::new() };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return BTreeMap::new() };
    if v.get("version").and_then(|x| x.as_u64()) != Some(VERSION)
        || v.get("plain_stamps").and_then(|x| x.as_bool()) != Some(plain_stamps)
        || v.get("root").and_then(|x| x.as_str()) != Some(root.to_string_lossy().as_ref())
    {
        return BTreeMap::new();
    }
    let Some(files) = v.get("files").cloned() else { return BTreeMap::new() };
    let Ok(files) = serde_json::from_value::<Vec<FileEntry>>(files) else { return BTreeMap::new() };
    files.into_iter().map(|f| (f.rel_path.clone(), f)).collect()
}

impl Index {
    /// Load the cache (if any), stat every indexed path, and parse only what changed.
    pub fn open(opts: &IndexOptions) -> io::Result<(Index, OpenStats)> {
        let cached = opts.cache_dir.as_deref().map(|d| load(d, &opts.root, opts.plain_stamps)).unwrap_or_default();
        Self::scan(opts, &cached)
    }

    /// Write the cache via a temp file and rename. No cache dir means nothing to do.
    pub fn save_cache(&self) -> io::Result<()> {
        let Some(dir) = &self.cache_dir else { return Ok(()) };
        std::fs::create_dir_all(dir)?;
        let doc = serde_json::json!({
            "version": VERSION,
            "plain_stamps": self.plain_stamps,
            "root": self.root.to_string_lossy(),
            "files": self.files.values().collect::<Vec<_>>(),
        });
        let bytes = serde_json::to_vec(&doc).map_err(io::Error::other)?;
        let dest = cache_path(dir, &self.root);
        let tmp = dir.join(format!(".index-{}.tmp", std::process::id()));
        let res = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, &dest));
        if res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        res
    }
}
