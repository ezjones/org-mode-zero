//! The snapshot the agenda and the lists read.
use crate::entry::{FileEntry, IxStamp};
use crate::scan::Index;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceHeading {
    pub offset: usize,
    pub level: usize,
    pub olpath: Arc<[String]>,
    pub title: String,
    pub keyword: Option<String>,
    pub done: bool,
    pub priority: Option<char>,
    pub tags: Vec<String>,
    pub scheduled: Option<IxStamp>,
    pub deadline: Option<IxStamp>,
    pub closed: Option<IxStamp>,
    pub plain_stamps: Vec<IxStamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub rel: PathBuf,
    pub category: String,
    pub size: u64,
    pub mtime: (u64, u32),
    pub headings: Arc<[SourceHeading]>,
    pub planned: Arc<[usize]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgendaSource {
    pub files: Arc<BTreeMap<PathBuf, Arc<SourceFile>>>,
    pub planned: usize,
}

/// Inherited tags: `#+FILETAGS:`, then each ancestor's, outermost first, then the heading's own; no repeats.
/// `stack` holds `(level, tags)` of the open ancestors.
fn inherited(filetags: &[String], stack: &[(usize, &[String])], own: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in filetags.iter().chain(stack.iter().flat_map(|(_, t)| t.iter())).chain(own) {
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    out
}

impl SourceFile {
    /// One file's snapshot. Pure, so the workspace builds it on the background executor with `file_entry`.
    pub fn from_entry(e: &FileEntry) -> SourceFile {
        let mut stack: Vec<(usize, &[String])> = Vec::new();
        let mut planned = Vec::new();
        let mut headings = Vec::with_capacity(e.headings.len());
        for (i, h) in e.headings.iter().enumerate() {
            while stack.last().is_some_and(|(l, _)| *l >= h.level) {
                stack.pop();
            }
            if h.scheduled.is_some() || h.deadline.is_some() || h.closed.is_some() || !h.plain_stamps.is_empty() {
                planned.push(i);
            }
            headings.push(SourceHeading {
                offset: h.offset,
                level: h.level,
                olpath: h.olpath.as_slice().into(),
                title: h.title.clone(),
                keyword: h.todo.clone(),
                done: h.done,
                priority: h.priority,
                tags: inherited(&e.filetags, &stack, &h.tags),
                scheduled: h.scheduled.clone(),
                deadline: h.deadline.clone(),
                closed: h.closed.clone(),
                plain_stamps: h.plain_stamps.clone(),
            });
            stack.push((h.level, h.tags.as_slice()));
        }
        SourceFile {
            rel: e.rel_path.clone(),
            category: e.category.clone(),
            size: e.size,
            mtime: e.mtime,
            headings: headings.into(),
            planned: planned.into(),
        }
    }
}

impl AgendaSource {
    fn from_files(files: BTreeMap<PathBuf, Arc<SourceFile>>) -> Self {
        let planned = files.values().map(|f| f.planned.len()).sum();
        AgendaSource { files: Arc::new(files), planned }
    }

    pub fn build(index: &Index) -> Self {
        Self::from_files(
            index.files.iter().map(|(rel, e)| (rel.clone(), Arc::new(SourceFile::from_entry(e)))).collect(),
        )
    }

    /// `entry` replaces (or adds) its file; every other file keeps its `Arc`.
    pub fn with_file(&self, entry: &FileEntry) -> Self {
        self.with_source_file(Arc::new(SourceFile::from_entry(entry)))
    }

    /// The same, for a `SourceFile` already built elsewhere (on the background executor).
    pub fn with_source_file(&self, file: Arc<SourceFile>) -> Self {
        let mut files = (*self.files).clone();
        files.insert(file.rel.clone(), file);
        Self::from_files(files)
    }

    pub fn without(&self, rel: &Path) -> Self {
        let mut files = (*self.files).clone();
        files.remove(rel);
        Self::from_files(files)
    }
}
