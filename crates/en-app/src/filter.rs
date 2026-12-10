//! The sidebar filter: a text and a set of TODO chips (pure; no GPUI).
use org_core::Defaults;
use org_index::Index;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    /// TODO keywords that are on.
    pub chips: BTreeSet<String>,
}

impl Filter {
    pub fn is_active(&self) -> bool {
        !self.text.is_empty() || !self.chips.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub keyword: String,
    pub count: usize,
    pub done: bool,
}

/// One chip per TODO keyword used by a heading: `Defaults` order (not-done words, then done words), then any other
/// keyword seen, by name. Computed when the index loads, not per render.
pub fn chips(index: &Index, defaults: &Defaults) -> Vec<Chip> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for f in index.files.values() {
        for k in f.headings.iter().filter_map(|h| h.todo.as_deref()) {
            *counts.entry(k).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    let known = defaults.todo.iter().flat_map(|s| s.active.iter().map(|k| (k, false))).chain(
        defaults.todo.iter().flat_map(|s| s.done.iter().map(|k| (k, true))),
    );
    for (k, done) in known {
        if let Some(count) = counts.remove(k.as_str()) {
            out.push(Chip { keyword: k.clone(), count, done });
        }
    }
    out.extend(counts.into_iter().map(|(k, count)| Chip { keyword: k.to_string(), count, done: false }));
    out
}
