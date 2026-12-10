//! Remembered fold state: per file, keyed by the blake3 hash of its text, saved in `view-state.json`.
use crate::app_data::AppData;
use org_core::{FileSettings, Startup};
use org_view::{InitialFold, Remembered, View};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Error, ErrorKind};
use std::path::Path;

const FILE: &str = "view-state.json";
/// The memory keeps this many files, dropping the least recently recorded.
pub const MAX_FILES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    /// blake3 hex of the text the state belongs to.
    hash: String,
    /// Recording order: higher is newer.
    seq: u64,
    state: Remembered,
}

/// root → relative path → entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    files: BTreeMap<String, BTreeMap<String, Entry>>,
}

impl Memory {
    fn len(&self) -> usize {
        self.files.values().map(|m| m.len()).sum()
    }

    fn newest_seq(&self) -> u64 {
        self.files.values().flat_map(|m| m.values()).map(|e| e.seq).max().unwrap_or(0)
    }

    /// Drops the least recently recorded files until at most `MAX_FILES` are left.
    fn trim(&mut self) {
        let excess = self.len().saturating_sub(MAX_FILES);
        if excess == 0 {
            return;
        }
        let mut all: Vec<(u64, String, String)> = self
            .files
            .iter()
            .flat_map(|(r, m)| m.iter().map(move |(p, e)| (e.seq, r.clone(), p.clone())))
            .collect();
        all.sort();
        for (_, r, p) in all.into_iter().take(excess) {
            if let Some(m) = self.files.get_mut(&r) {
                m.remove(&p);
                if m.is_empty() {
                    self.files.remove(&r);
                }
            }
        }
    }
}

fn key(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

/// Reads `view-state.json`; missing or unreadable gives an empty memory (the file is left alone).
pub fn load(data: &AppData) -> Memory {
    data.read(FILE).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Remembered state when the text is the one recorded, else `#+STARTUP`, else `default_fold`.
pub fn initial_for(
    m: &Memory,
    root: &Path,
    rel: &Path,
    text: &str,
    s: &FileSettings,
    default_fold: Startup,
) -> InitialFold {
    let hit = m
        .files
        .get(&key(root))
        .and_then(|f| f.get(&key(rel)))
        .filter(|e| e.hash == hash(text));
    match hit {
        Some(e) => InitialFold::Remembered(e.state.clone()),
        None => InitialFold::Startup(s.startup.unwrap_or(default_fold)),
    }
}

/// A file moved: its remembered state follows to the new relative path.
pub fn rekey(m: &mut Memory, root: &Path, old: &Path, new: &Path) {
    if let Some(files) = m.files.get_mut(&key(root)) {
        if let Some(e) = files.remove(&key(old)) {
            files.insert(key(new), e);
        }
    }
}

pub fn record(m: &mut Memory, root: &Path, rel: &Path, text: &str, view: &View) {
    let seq = m.newest_seq() + 1;
    m.files
        .entry(key(root))
        .or_default()
        .insert(key(rel), Entry { hash: hash(text), seq, state: view.remember() });
    m.trim();
}

/// Merges `m` over what is on disk (another window may have saved), then writes atomically.
/// `Err` when the file exists but does not parse: it is left as it is.
pub fn save(data: &AppData, m: &Memory) -> std::io::Result<()> {
    let mut merged = match data.read(FILE) {
        None if !data.dir.join(FILE).exists() => Memory::default(),
        None => return Err(Error::new(ErrorKind::InvalidData, "view-state.json is unreadable")),
        Some(t) => serde_json::from_str(&t)
            .map_err(|e| Error::new(ErrorKind::InvalidData, format!("view-state.json does not parse: {e}")))?,
    };
    for (root, files) in &m.files {
        let dst = merged.files.entry(root.clone()).or_default();
        for (rel, e) in files {
            match dst.get(rel) {
                Some(d) if d.seq > e.seq => {}
                _ => {
                    dst.insert(rel.clone(), e.clone());
                }
            }
        }
    }
    merged.trim();
    let text = serde_json::to_string(&merged).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
    data.write(FILE, &text)
}
