use crate::entry::{file_entry, is_indexed_path, FileEntry, HeadingEntry};
use org_core::Defaults;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub rel_path: PathBuf,
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skipped {
    NotUtf8,
    Io(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexOptions {
    pub root: PathBuf,
    pub cache_dir: Option<PathBuf>,
    pub defaults: Defaults,
    pub plain_stamps: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub root: PathBuf,
    pub files: BTreeMap<PathBuf, FileEntry>,
    pub skipped: BTreeMap<PathBuf, Skipped>,
    pub duplicate_ids: BTreeMap<String, Vec<Location>>,
    ids: BTreeMap<String, Location>,
    pub plain_stamps: bool,
    pub(crate) defaults: Defaults,
    pub(crate) cache_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenStats {
    pub files: usize,
    pub parsed: usize,
    pub from_cache: usize,
    pub elapsed: Duration,
}

impl Index {
    /// Scan and parse everything; no cache is read.
    pub fn build(opts: &IndexOptions) -> io::Result<(Index, OpenStats)> {
        Self::scan(opts, &BTreeMap::new())
    }

    /// Walk the root, reuse `reuse` entries whose `(size, mtime)` match, parse the rest.
    pub(crate) fn scan(opts: &IndexOptions, reuse: &BTreeMap<PathBuf, FileEntry>) -> io::Result<(Index, OpenStats)> {
        let start = Instant::now();
        let (paths, mut skipped) = walk(&opts.root)?;
        let mut files = BTreeMap::new();
        let mut cached = 0;
        for r in load(&opts.root, &paths, &opts.defaults, opts.plain_stamps, reuse) {
            match r {
                Ok((e, was_cached)) => {
                    cached += usize::from(was_cached);
                    files.insert(e.rel_path.clone(), e);
                }
                Err((p, why)) => {
                    skipped.insert(p, why);
                }
            }
        }
        let n_files = files.len();
        let stats = OpenStats { files: n_files, parsed: n_files - cached, from_cache: cached, elapsed: start.elapsed() };
        let mut idx = Index {
            root: opts.root.clone(),
            files,
            skipped,
            duplicate_ids: BTreeMap::new(),
            ids: BTreeMap::new(),
            plain_stamps: opts.plain_stamps,
            defaults: opts.defaults.clone(),
            cache_dir: opts.cache_dir.clone(),
        };
        idx.rebuild_ids();
        Ok((idx, stats))
    }

    /// Replaces the entry at `e.rel_path` with one computed elsewhere (`file_entry`), clears it from `skipped`
    /// and rebuilds the `:ID:` locations. `update_file` is the variant that re-reads the disk.
    pub fn set_entry(&mut self, e: FileEntry) {
        self.skipped.remove(&e.rel_path);
        let has_ids = |f: &FileEntry| f.file_id.is_some() || f.headings.iter().any(|h| h.id.is_some());
        let had = has_ids(&e);
        let old = self.files.insert(e.rel_path.clone(), e);
        // A file with no `:ID:` before or after changes no location: skip the walk over every file's headings
        // (this runs after each save and each live agenda refresh).
        if had || old.as_ref().is_some_and(has_ids) {
            self.rebuild_ids();
        }
    }

    pub(crate) fn rebuild_ids(&mut self) {
        // Path order: BTreeMap iterates files sorted; headings in file order.
        let mut all: BTreeMap<String, Vec<Location>> = BTreeMap::new();
        for (rel, f) in &self.files {
            if let Some(id) = &f.file_id {
                all.entry(id.clone()).or_default().push(Location { rel_path: rel.clone(), offset: None });
            }
            for h in &f.headings {
                if let Some(id) = &h.id {
                    all.entry(id.clone()).or_default().push(Location { rel_path: rel.clone(), offset: Some(h.offset) });
                }
            }
        }
        self.ids.clear();
        self.duplicate_ids.clear();
        for (id, locs) in all {
            self.ids.insert(id.clone(), locs[0].clone());
            if locs.len() > 1 {
                self.duplicate_ids.insert(id, locs);
            }
        }
    }

    pub fn resolve_id(&self, id: &str) -> Option<&Location> {
        self.ids.get(id)
    }
    pub fn refile_targets(&self) -> Vec<(&Path, Option<&HeadingEntry>)> {
        let mut out = Vec::new();
        for (rel, f) in &self.files {
            out.push((rel.as_path(), None));
            out.extend(f.headings.iter().map(|h| (rel.as_path(), Some(h))));
        }
        out
    }
}

pub(crate) fn walk(root: &Path) -> io::Result<(Vec<PathBuf>, BTreeMap<PathBuf, Skipped>)> {
    std::fs::read_dir(root)?; // fail early if the root is unreadable
    let mut skipped = BTreeMap::new();
    let mut paths = Vec::new();
    for ent in WalkDir::new(root).follow_links(false).sort_by_file_name() {
        let Ok(ent) = ent else { continue };
        if !ent.file_type().is_file() {
            continue;
        }
        let Ok(rel) = ent.path().strip_prefix(root) else { continue };
        if !is_indexed_path(rel) {
            continue;
        }
        if rel.to_str().is_none() {
            skipped.insert(rel.to_path_buf(), Skipped::Io("non-UTF-8 path".into()));
            continue;
        }
        paths.push(rel.to_path_buf());
    }
    Ok((paths, skipped))
}

type Loaded = Result<(FileEntry, bool), (PathBuf, Skipped)>;

pub(crate) fn load(root: &Path, paths: &[PathBuf], defaults: &Defaults, plain_stamps: bool, reuse: &BTreeMap<PathBuf, FileEntry>) -> Vec<Loaded> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = paths.len().div_ceil(n).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = paths
            .chunks(chunk)
            .map(|c| (c, s.spawn(move || c.iter().map(|rel| read_entry(root, rel, defaults, plain_stamps, reuse)).collect::<Vec<_>>())))
            .collect();
        handles
            .into_iter()
            .flat_map(|(c, h)| {
                h.join().unwrap_or_else(|_| {
                    c.iter().map(|p| Err((p.clone(), Skipped::Io("parser panicked".into())))).collect()
                })
            })
            .collect()
    })
}

pub(crate) fn read_entry(root: &Path, rel: &Path, defaults: &Defaults, plain_stamps: bool, reuse: &BTreeMap<PathBuf, FileEntry>) -> Loaded {
    let full = root.join(rel);
    let io = |e: io::Error| (rel.to_path_buf(), Skipped::Io(e.to_string()));
    let meta = std::fs::metadata(&full).map_err(io)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    if let Some(e) = reuse.get(rel) {
        if e.size == meta.len() && e.mtime == mtime {
            return Ok((e.clone(), true));
        }
    }
    let bytes = std::fs::read(&full).map_err(io)?;
    let text = String::from_utf8(bytes).map_err(|_| (rel.to_path_buf(), Skipped::NotUtf8))?;
    Ok((file_entry(rel, &text, meta.len(), mtime, defaults, plain_stamps), false))
}
