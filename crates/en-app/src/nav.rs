//! Back/forward history of places (pure; no GPUI).
use std::path::PathBuf;

/// A file and, when known, a heading's offset in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub rel: PathBuf,
    pub offset: Option<usize>,
}

/// Most places kept.
pub const CAP: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    entries: Vec<Place>,
    /// Index of the current place in `entries` (meaningless while empty).
    at: usize,
}

impl History {
    /// Records `p` after the current place, dropping any forward entries. The current place again records nothing.
    pub fn visit(&mut self, p: Place) {
        if self.entries.get(self.at) == Some(&p) {
            return;
        }
        if !self.entries.is_empty() {
            self.entries.truncate(self.at + 1);
        }
        self.entries.push(p);
        if self.entries.len() > CAP {
            self.entries.remove(0);
        }
        self.at = self.entries.len() - 1;
    }

    /// A file moved: every place in it follows.
    pub fn retarget(&mut self, old: &std::path::Path, new: &std::path::Path) {
        for p in self.entries.iter_mut().filter(|p| p.rel == old) {
            p.rel = new.to_path_buf();
        }
    }

    pub fn can_go_back(&self) -> bool {
        self.at > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.at + 1 < self.entries.len()
    }

    pub fn back(&mut self) -> Option<&Place> {
        if !self.can_go_back() {
            return None;
        }
        self.at -= 1;
        self.entries.get(self.at)
    }

    pub fn forward(&mut self) -> Option<&Place> {
        if !self.can_go_forward() {
            return None;
        }
        self.at += 1;
        self.entries.get(self.at)
    }
}
