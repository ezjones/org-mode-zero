//! Reading a file for display. Never writes (saving is `org_store::save`).
use org_core::{Defaults, Document};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub doc: Document,
    /// The bytes were not UTF-8; the text is `from_utf8_lossy`. Such a tab is read-only and must never be saved.
    pub lossy: bool,
    /// What was on disk when read: length, mtime and blake3 hash.
    pub disk: org_store::Disk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    Io(PathBuf, String),
}

pub fn read_document(path: &Path, defaults: &Defaults) -> Result<Opened, OpenError> {
    let l = org_store::load(path).map_err(|e| OpenError::Io(path.to_path_buf(), e.to_string()))?;
    Ok(Opened { doc: Document::parse(l.text, defaults), lossy: l.lossy, disk: l.disk })
}
