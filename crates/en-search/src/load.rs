//! Building a `Corpus` from the files of an index. Read-only.
use crate::text::Corpus;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Reads a file exactly as `en_app::open::read_document` does: UTF-8, else lossy; a BOM is kept.
pub fn read_text(path: &Path) -> io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadStats {
    pub files: usize,
    pub bytes: usize,
    pub failed: usize,
    pub ms: u64,
}

/// Reads every file (`rel` under `root`) and builds the corpus; a file that cannot be read is counted in `failed`.
pub fn build(root: &Path, files: &[(PathBuf, String)]) -> (Corpus, LoadStats) {
    let start = Instant::now();
    let mut corpus = Corpus::new();
    let mut failed = 0;
    for (rel, title) in files {
        match read_text(&root.join(rel)) {
            Ok(text) => corpus.set_file(rel, title, text),
            Err(_) => failed += 1,
        }
    }
    let stats = LoadStats {
        files: corpus.len(),
        bytes: corpus.bytes(),
        failed,
        ms: start.elapsed().as_millis() as u64,
    };
    (corpus, stats)
}
