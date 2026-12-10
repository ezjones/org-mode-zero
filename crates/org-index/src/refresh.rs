use crate::entry::is_indexed_path;
use crate::scan::{load, walk, Index, Skipped};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshStats {
    pub changed: usize,
    pub added: usize,
    pub removed: usize,
}

impl Index {
    /// Re-walk the root; re-read files whose `(size, mtime)` moved, new files, and drop vanished ones.
    pub fn refresh_stale(&mut self) -> RefreshStats {
        let Ok((paths, walk_skipped)) = walk(&self.root) else {
            return RefreshStats { changed: 0, added: 0, removed: 0 };
        };
        let on_disk: BTreeSet<&PathBuf> = paths.iter().collect();
        let gone: Vec<PathBuf> = self.files.keys().filter(|p| !on_disk.contains(p)).cloned().collect();
        let removed = gone.len();
        for p in &gone {
            self.files.remove(p);
        }
        let (mut changed, mut added) = (0, 0);
        let mut skipped = walk_skipped;
        for r in load(&self.root, &paths, &self.defaults, self.plain_stamps, &self.files) {
            match r {
                Ok((_, true)) => {} // unchanged
                Ok((e, false)) => {
                    if self.files.contains_key(&e.rel_path) {
                        changed += 1;
                    } else {
                        added += 1;
                    }
                    self.files.insert(e.rel_path.clone(), e);
                }
                Err((p, why)) => {
                    if self.files.remove(&p).is_some() {
                        changed += 1;
                    }
                    skipped.insert(p, why);
                }
            }
        }
        self.skipped = skipped;
        self.rebuild_ids();
        RefreshStats { changed, added, removed }
    }

    /// Re-read one file (a watcher hint): update, add, move to skipped, or remove it.
    pub fn update_file(&mut self, rel: &Path) {
        if !is_indexed_path(rel) {
            return;
        }
        self.files.remove(rel);
        self.skipped.remove(rel);
        if rel.to_str().is_none() {
            self.skipped.insert(rel.to_path_buf(), Skipped::Io("non-UTF-8 path".into()));
        } else if self.root.join(rel).is_file() {
            let one = [rel.to_path_buf()];
            for r in load(&self.root, &one, &self.defaults, self.plain_stamps, &Default::default()) {
                match r {
                    Ok((e, _)) => {
                        self.files.insert(e.rel_path.clone(), e);
                    }
                    Err((p, why)) => {
                        self.skipped.insert(p, why);
                    }
                }
            }
        }
        self.rebuild_ids();
    }
}
