//! Background indexing, OS file watcher, search corpus, external sync, and folder refresh.
use super::{entry_with_source, file_title, Workspace};
use crate::app_data::AppData;
use crate::filter;
use crate::library::Place as LibPlace;
use crate::nav::History;
use crate::settings;
use crate::sidebar::SidebarAnim;
use crate::sidebar_rows::{self, Open};
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::Defaults;
use org_index::{Index, IndexOptions};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl Workspace {
    /// Opens the index of the current root off the UI thread, then saves the cache on the same task.
    pub(super) fn start_index(&mut self, cx: &mut Context<Self>) {
        self.index_gen += 1;
        let ticket = self.index_gen;
        let defaults = self.defaults();
        // The cache does not record the defaults its entries were parsed with, so custom ones skip it.
        let custom = defaults != Defaults::default();
        let opts = IndexOptions {
            root: self.root.clone(),
            cache_dir: self.data.as_ref().filter(|_| !custom).map(|d| d.dir.clone()),
            defaults,
            plain_stamps: self.settings.agenda_plain_timestamps,
        };
        let task = cx.background_spawn(async move {
            if !opts.root.is_dir() {
                return Err(format!("Folder not found: {}", opts.root.display()));
            }
            let (index, _stats) = Index::open(&opts).map_err(|e| format!("Index failed: {e}"))?;
            let _ = index.save_cache();
            let source = org_index::AgendaSource::build(&index);
            Ok((index, source))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |w, cx| if w.index_gen == ticket { w.index_built(r, cx) }).ok();
        })
        .detach();
    }

    /// The index and its agenda snapshot, both built off the UI thread.
    fn index_built(&mut self, r: Result<(Index, org_index::AgendaSource), String>, cx: &mut Context<Self>) {
        self.index_landed(r.map(|(i, s)| (i, Some(s))), cx);
    }

    pub fn index_done(&mut self, r: Result<Index, String>, cx: &mut Context<Self>) {
        self.index_landed(r.map(|i| (i, None)), cx);
    }

    fn index_landed(&mut self, r: Result<(Index, Option<org_index::AgendaSource>), String>, cx: &mut Context<Self>) {
        match r {
            Ok((index, source)) => {
                // `index_done` (tests, no snapshot yet) builds it here.
                self.agenda = source.unwrap_or_else(|| org_index::AgendaSource::build(&index));
                self.index_status = match index.files.len() {
                    0 => "No Org files in this folder".to_string(),
                    1 => "1 file".to_string(),
                    n => format!("{n} files"),
                };
                let saved: Open = self.settings.sidebar_open.iter().cloned().collect();
                self.open = sidebar_rows::prune(&saved, &index);
                self.chip_list = filter::chips(&index, &self.defaults());
                self.chips_on.retain(|k| self.chip_list.iter().any(|c| &c.keyword == k));
                let files: Vec<(PathBuf, String)> = index
                    .files
                    .values()
                    .map(|f| (f.rel_path.clone(), file_title(f)))
                    .collect();
                self.index = Some(index);
                // Every entry now comes from disk, open dirty files included: none matches its buffer until
                // `refresh_from_buffer` lands.
                self.indexed_version.clear();
                for path in self.buffer_paths(cx) {
                    self.refresh_from_buffer(&path, cx);
                }
                self.rebuild_rows(cx);
                self.refresh_search(cx);
                self.start_corpus(files, cx);
                self.start_watcher(cx);
            }
            Err(msg) => {
                self.index_status = msg;
                self.corpus_status.clear();
            }
        }
        cx.notify();
    }

    /// Starts the root watcher (once per index start) and forwards its events to `file_changed` on the main thread.
    /// The receiver is a blocking `std::sync::mpsc` one, so a foreground task polls it with `try_recv`.
    fn start_watcher(&mut self, cx: &mut Context<Self>) {
        self.watcher = None;
        self.watcher_failed = false;
        if !self.watch {
            return;
        }
        let (watcher, rx) = match org_index::watch::Watcher::start(&self.root) {
            Ok(w) => w,
            Err(_) => {
                self.watcher_failed = true;
                self.message("File watcher unavailable; use Refresh Folder to reload external changes", cx);
                return;
            }
        };
        self.watcher = Some(watcher);
        let ticket = self.index_gen;
        cx.spawn(async move |this, cx| loop {
            let mut got = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(rel) => got.push(rel),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                }
            }
            let alive = this
                .update(cx, |w, cx| {
                    if w.index_gen != ticket {
                        return false;
                    }
                    got.sort();
                    got.dedup();
                    for rel in &got {
                        w.file_changed(rel, cx);
                    }
                    true
                })
                .unwrap_or(false);
            if !alive {
                return;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(150)).await; // gate: allowed (a retry timer, not motion)
        })
        .detach();
    }

    /// True when the OS file watcher could not be started for the current root.
    pub fn watcher_failed(&self) -> bool {
        self.watcher_failed
    }

    /// Reads the indexed files into a search corpus on the background executor; a root switch drops the result.
    fn start_corpus(&mut self, files: Vec<(PathBuf, String)>, cx: &mut Context<Self>) {
        let ticket = self.index_gen;
        let root = self.root.clone();
        self.corpus_status = "Reading files for search\u{2026}".into();
        let task = cx.background_spawn(async move { en_search::load::build(&root, &files).0 });
        cx.spawn(async move |this, cx| {
            let corpus = task.await;
            this.update(cx, |w, cx| w.corpus_done(ticket, Arc::new(corpus), cx)).ok();
        })
        .detach();
    }

    /// Stores a finished corpus build when `ticket` is still the current index start; an older one is ignored.
    pub fn corpus_done(&mut self, ticket: usize, corpus: Arc<en_search::text::Corpus>, cx: &mut Context<Self>) {
        if ticket != self.index_gen {
            return;
        }
        self.corpus_status = format!("Search: {} files", corpus.len());
        self.corpus = Some(corpus.clone());
        self.search_corpus_ready(corpus, cx);
        cx.notify();
    }

    /// Updates `index_status` and sidebar TODO chips from the current `self.index`.
    pub(crate) fn sync_index_meta(&mut self) {
        let Some(index) = &self.index else { return };
        self.index_status = match index.files.len() {
            0 => "No Org files in this folder".to_string(),
            1 => "1 file".to_string(),
            n => format!("{n} files"),
        };
        self.chip_list = filter::chips(index, &self.defaults());
        self.chips_on.retain(|k| self.chip_list.iter().any(|c| &c.keyword == k));
    }

    /// Removes `rel` from `self.index`, `self.agenda`, and `self.corpus` without touching the disk.
    /// Returns true if an indexed entry was removed.
    fn apply_index_remove(&mut self, rel: &Path, skipped: Option<org_index::Skipped>) -> bool {
        let defaults = self.defaults();
        let plain = self.plain_stamps();
        let Some(index) = self.index.as_mut() else { return false };
        let existed = index.files.contains_key(rel);
        let had_ids = index
            .files
            .get(rel)
            .is_some_and(|f| f.file_id.is_some() || f.headings.iter().any(|h| h.id.is_some()));
        if had_ids {
            // Rebuilds `:ID:` tables cleanly without any filesystem access on the UI thread.
            index.set_entry(org_index::file_entry(rel, "", 0, (0, 0), &defaults, plain));
        }
        index.files.remove(rel);
        match skipped {
            Some(why) => {
                index.skipped.insert(rel.to_path_buf(), why);
            }
            None => {
                index.skipped.remove(rel);
            }
        }
        self.agenda = self.agenda.without(rel);
        if let Some(corpus) = self.corpus.as_mut() {
            Arc::make_mut(corpus).remove_file(rel); // gate: allowed (in-memory Corpus::remove_file, no fs)
        }
        existed
    }

    /// Removes `rel` from the index, agenda, corpus, sidebar, and open search overlay.
    pub(crate) fn remove_from_index(&mut self, rel: &Path, skipped: Option<org_index::Skipped>, cx: &mut Context<Self>) {
        let had_skip = self.index.as_ref().is_some_and(|ix| ix.skipped.contains_key(rel));
        let removed = self.apply_index_remove(rel, skipped.clone());
        if !removed && !had_skip && skipped.is_none() {
            return;
        }
        if let Some(index) = &self.index {
            self.open = sidebar_rows::prune(&self.open, index);
        }
        if let Some(corpus) = &self.corpus {
            self.corpus_status = format!("Search: {} files", corpus.len());
        }
        self.sync_index_meta();
        self.rebuild_rows(cx);
        self.refresh_search(cx);
        cx.notify();
    }

    /// A file under the root changed on disk (or was created/removed): checks any open tab, then re-reads and
    /// re-indexes the file off the UI thread so index, sidebar, headings/IDs, corpus, search, and agenda all stay
    /// in sync. Dirty open tabs keep their live buffer-derived index entry.
    pub fn file_changed(&mut self, rel: &Path, cx: &mut Context<Self>) {
        let full = self.root.join(rel);
        if self.files.get(&full).is_some_and(|st| st.moving) {
            return;
        }
        if self.files.contains_key(&full) {
            self.check_file(&full, true, cx);
        }
        if self.index.is_none() || !org_index::is_indexed_path(rel) {
            return;
        }
        if self.files.get(&full).is_some_and(|st| st.saving) || self.is_open_dirty(&full, cx) {
            return;
        }
        let ticket = self.index_gen;
        let rel = rel.to_path_buf();
        let path = full;
        let defaults = self.defaults();
        let plain = self.plain_stamps();
        let search = self.corpus.is_some();
        let rel_bg = rel.clone();
        let task = cx.background_spawn(async move { read_indexed_file(&path, &rel_bg, &defaults, plain, search) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            this.update(cx, |w, cx| w.external_file_landed(ticket, &rel, outcome, cx)).ok();
        })
        .detach();
    }

    fn external_file_landed(&mut self, ticket: usize, rel: &Path, outcome: DiskFileOutcome, cx: &mut Context<Self>) {
        if self.index_gen != ticket {
            return;
        }
        let full = self.root.join(rel);
        if self.files.get(&full).is_some_and(|st| st.moving || st.saving) || self.is_open_dirty(&full, cx) {
            return;
        }
        match outcome {
            DiskFileOutcome::Present { entry, source, doc, text } => {
                let Some(index) = self.index.as_mut() else { return };
                let same_entry = index
                    .files
                    .get(rel)
                    .is_some_and(|old| old.size == entry.size && old.mtime == entry.mtime && old.headings == entry.headings && old.title == entry.title);
                let corpus_has = self.corpus.as_ref().is_none_or(|c| c.text(rel).is_some_and(|t| t == text.as_ref()));
                if same_entry && corpus_has {
                    return;
                }
                let title = file_title(&entry);
                if let Some(old) = index.files.get(rel) {
                    sidebar_rows::rekey_open(&mut self.open, rel, &old.headings, &entry.headings);
                }
                index.set_entry(entry);
                self.agenda = self.agenda.with_source_file(source);
                if let Some(corpus) = self.corpus.as_mut() {
                    let doc = doc.unwrap_or_else(|| en_search::text::prepare(&title, text.to_string()));
                    Arc::make_mut(corpus).set_prepared(rel, doc);
                    self.corpus_status = format!("Search: {} files", corpus.len());
                }
                self.sync_index_meta();
                self.rebuild_rows(cx);
                self.refresh_search(cx);
                cx.notify();
            }
            DiskFileOutcome::Removed => {
                self.remove_from_index(rel, None, cx);
            }
            DiskFileOutcome::Skipped(why) => {
                self.remove_from_index(rel, Some(why), cx);
            }
        }
    }

    /// Silent, debounced background stale-check run when the window regains focus.
    pub(super) fn refresh_stale_on_focus(&mut self, cx: &mut Context<Self>) {
        self.refresh_folder(false, cx);
    }

    /// `file::refresh_folder` (`refresh-folder`): re-walks the root folder off the UI thread, checks open tabs,
    /// refreshes index/corpus/sidebar/agenda, and echoes a summary.
    pub fn refresh_folder_command(&mut self, cx: &mut Context<Self>) {
        self.refresh_folder(true, cx);
    }

    fn refresh_folder(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.index.is_none() {
            if manual {
                for p in self.buffer_paths(cx) {
                    self.check_file(&p, true, cx);
                    self.check_lock(&p, cx);
                }
                self.start_index(cx);
                self.message("Refreshing folder\u{2026}", cx);
            }
            return;
        }
        if !manual {
            if self.folder_refreshing {
                return;
            }
            let now = cx.background_executor().now();
            if self
                .last_focus_refresh
                .is_some_and(|t| now.saturating_duration_since(t) < std::time::Duration::from_millis(crate::saving::FOCUS_REFRESH_MS))
            {
                return;
            }
            self.last_focus_refresh = Some(now);
        } else if self.folder_refreshing {
            self.folder_refresh_queued = true;
            return;
        }
        self.folder_refreshing = true;
        let ticket = self.index_gen;
        let open_checks: Vec<(PathBuf, Task<crate::saving::CheckOutcome>)> = if manual {
            self.buffer_paths(cx)
                .into_iter()
                .map(|p| {
                    self.check_lock(&p, cx);
                    let t = self.check_file_task(&p, true, cx);
                    (p, t)
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut idx = self.index.as_ref().unwrap().clone();
        let mut dirty_rels = BTreeSet::new();
        for p in self.buffer_paths(cx) {
            if !self.is_open_dirty(&p, cx) {
                continue;
            }
            let Ok(rel) = p.strip_prefix(&self.root) else { continue };
            let rel = rel.to_path_buf();
            dirty_rels.insert(rel.clone());
            // Dirty open tabs have `mtime == (0, 0)` from `refresh_from_buffer`; seed the clone with the last
            // known disk `(size, mtime)` so unchanged dirty files are not spuriously re-read or counted as changed.
            if let (Some(e), Some(st)) = (idx.files.get_mut(&rel), self.files.get(&p)) {
                if let org_store::Expect::File(disk) = &st.expect {
                    e.size = disk.len;
                    e.mtime = disk_mtime(disk);
                }
            }
        }
        let old_meta: BTreeMap<PathBuf, (u64, (u64, u32))> = idx.files.iter().map(|(k, v)| (k.clone(), (v.size, v.mtime))).collect();
        let folder_job = cx.background_spawn(async move { background_folder_refresh(idx, old_meta, dirty_rels) });
        cx.spawn(async move |this, cx| {
            let outcome = folder_job.await;
            let mut reloaded = Vec::new();
            let mut conflicts = 0usize;
            for (path, task) in open_checks {
                match task.await {
                    crate::saving::CheckOutcome::Reloaded => reloaded.push(path),
                    crate::saving::CheckOutcome::Conflict => conflicts += 1,
                    crate::saving::CheckOutcome::Unchanged => {}
                }
            }
            this.update(cx, |w, cx| w.folder_refresh_landed(ticket, manual, outcome, reloaded, conflicts, cx)).ok();
        })
        .detach();
    }

    fn folder_refresh_landed(
        &mut self,
        ticket: usize,
        manual: bool,
        outcome: FolderRefreshOutcome,
        reloaded: Vec<PathBuf>,
        conflicts: usize,
        cx: &mut Context<Self>,
    ) {
        if self.index_gen != ticket {
            return;
        }
        self.folder_refreshing = false;
        let mut updated_paths: BTreeSet<PathBuf> = BTreeSet::new();
        let mut added = 0usize;
        let mut removed_count = 0usize;
        let mut any_index_change = false;
        if let FolderRefreshOutcome::Changed { skipped, upserts, removed } = outcome {
            for rel in &removed {
                let full = self.root.join(rel);
                if self.files.get(&full).is_some_and(|st| st.saving || st.moving) || self.is_open_dirty(&full, cx) {
                    continue;
                }
                let why = skipped.get(rel).cloned();
                if self.apply_index_remove(rel, why) {
                    removed_count += 1;
                    any_index_change = true;
                }
            }
            for (entry, source, doc, existed) in upserts {
                let rel = entry.rel_path.clone();
                let full = self.root.join(&rel);
                if self.files.get(&full).is_some_and(|st| st.saving || st.moving) || self.is_open_dirty(&full, cx) {
                    continue;
                }
                if existed {
                    updated_paths.insert(full);
                } else {
                    added += 1;
                }
                if let Some(index) = self.index.as_mut() {
                    let already_same = index
                        .files
                        .get(&rel)
                        .is_some_and(|old| old.size == entry.size && old.mtime == entry.mtime && old.headings == entry.headings && old.title == entry.title);
                    if !already_same {
                        if let Some(old) = index.files.get(&rel) {
                            sidebar_rows::rekey_open(&mut self.open, &rel, &old.headings, &entry.headings);
                        }
                        index.set_entry(entry);
                        self.agenda = self.agenda.with_source_file(source);
                        any_index_change = true;
                    }
                }
                if let (Some(corpus), Some(doc)) = (self.corpus.as_mut(), doc) {
                    Arc::make_mut(corpus).set_prepared(&rel, doc);
                    any_index_change = true;
                }
            }
            for (rel, why) in skipped {
                let full = self.root.join(&rel);
                if self.is_open_dirty(&full, cx) {
                    continue;
                }
                if let Some(index) = self.index.as_mut() {
                    if !index.files.contains_key(&rel) {
                        index.skipped.insert(rel, why);
                    }
                }
            }
            if any_index_change {
                if removed_count > 0 {
                    if let Some(index) = &self.index {
                        self.open = sidebar_rows::prune(&self.open, index);
                    }
                }
                if let Some(corpus) = &self.corpus {
                    self.corpus_status = format!("Search: {} files", corpus.len());
                }
                self.sync_index_meta();
                self.rebuild_rows(cx);
                self.refresh_search(cx);
                cx.notify();
            }
        }
        for p in reloaded {
            updated_paths.insert(p);
        }
        if manual {
            self.message(format_refresh_summary(updated_paths.len(), added, removed_count, conflicts), cx);
        }
        if std::mem::take(&mut self.folder_refresh_queued) {
            self.refresh_folder(true, cx);
        }
    }

    /// Makes `dir` the root: saves it to the settings, re-opens the index in the background and rebuilds the
    /// sidebar. Open tabs stay open. Nothing is written into `dir`.
    ///
    /// If the app data folder sits inside `dir`, the root is still saved (with the old, valid data folder), then
    /// data persistence stops for this run (no settings, fold memory or cache writes) and the status says so.
    pub fn open_folder_at(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if dir == self.root {
            return;
        }
        self.root = dir;
        self.settings.root = self.root.clone();
        self.settings.sidebar_open.clear();
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        self.data = self.data_dir.clone().and_then(|d| AppData::new(d, &[self.root.as_path()]).ok());
        self.file_note = (self.data.is_none() && self.data_dir.is_some())
            .then(|| "Settings are not saved: the app data folder is inside this folder".to_string());
        self.index = None;
        self.agenda = org_index::AgendaSource::default();
        self.corpus = None;
        self.corpus_status.clear();
        self.index_status = "Indexing\u{2026}".into();
        self.open = Open::new();
        self.chip_list.clear();
        self.chips_on.clear();
        self.history = History::default();
        self.jump = None;
        self.jump_olpath = None;
        self.no_visit.clear();
        self.anim = SidebarAnim::new(cx.background_executor().now());
        self.rows.clear();
        self.rows_gen += 1;
        self.library.clear();
        self.library_place = LibPlace::All;
        self.place_files.clear();
        self.list.reset(0);
        self.list_loaded = false;
        self.selected = None;
        self.watcher_failed = false;
        self.folder_refreshing = false;
        self.folder_refresh_queued = false;
        self.last_focus_refresh = None;
        self.start_index(cx);
        cx.notify();
    }

    /// A file just opened: when its index entry was built from the bytes just read, it was built from the
    /// buffer as it is now; otherwise the entry is rebuilt from the buffer. With no index yet, `index_done`
    /// does it.
    pub(super) fn index_version_at_open(&mut self, path: &Path, disk: &org_store::Disk, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        let Some(index) = &self.index else { return };
        let Ok(rel) = path.strip_prefix(&self.root) else { return };
        let mtime = disk.mtime.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
        match index.files.get(rel) {
            Some(f) if f.size == disk.len && f.mtime == mtime => {
                self.indexed_version.insert(path.to_path_buf(), ed.read(cx).version(cx));
            }
            _ => self.refresh_from_buffer(path, cx),
        }
    }

}

enum DiskFileOutcome {
    Present {
        entry: org_index::FileEntry,
        source: Arc<org_index::SourceFile>,
        doc: Option<en_search::text::Prepared>,
        text: Arc<str>,
    },
    Removed,
    Skipped(org_index::Skipped),
}

enum FolderRefreshOutcome {
    Unchanged,
    Changed {
        skipped: BTreeMap<PathBuf, org_index::Skipped>,
        upserts: Vec<(org_index::FileEntry, Arc<org_index::SourceFile>, Option<en_search::text::Prepared>, bool)>,
        removed: Vec<PathBuf>,
    },
}

fn disk_mtime(disk: &org_store::Disk) -> (u64, u32) {
    disk.mtime
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()))
}

fn read_indexed_file(path: &Path, rel: &Path, defaults: &Defaults, plain: bool, search: bool) -> DiskFileOutcome {
    if rel.to_str().is_none() {
        return DiskFileOutcome::Skipped(org_index::Skipped::Io("non-UTF-8 path".into()));
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return DiskFileOutcome::Removed,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return DiskFileOutcome::Removed,
        Err(e) => return DiskFileOutcome::Skipped(org_index::Skipped::Io(e.to_string())),
    };
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return DiskFileOutcome::Removed,
        Err(e) => return DiskFileOutcome::Skipped(org_index::Skipped::Io(e.to_string())),
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return DiskFileOutcome::Skipped(org_index::Skipped::NotUtf8);
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    let (entry, source) = entry_with_source(rel, &text, meta.len(), mtime, defaults, plain);
    let doc = search.then(|| en_search::text::prepare(&file_title(&entry), text.clone()));
    DiskFileOutcome::Present { entry, source, doc, text: text.into() }
}

fn background_folder_refresh(
    mut idx: Index,
    old_meta: BTreeMap<PathBuf, (u64, (u64, u32))>,
    dirty_rels: BTreeSet<PathBuf>,
) -> FolderRefreshOutcome {
    let stats = idx.refresh_stale();
    if stats.changed == 0 && stats.added == 0 && stats.removed == 0 {
        return FolderRefreshOutcome::Unchanged;
    }
    let _ = idx.save_cache();
    let mut upserts = Vec::new();
    for (rel, entry) in &idx.files {
        if dirty_rels.contains(rel) {
            continue;
        }
        let prev = old_meta.get(rel);
        let existed = prev.is_some();
        if prev.is_none_or(|&(s, m)| s != entry.size || m != entry.mtime) {
            let source = Arc::new(org_index::SourceFile::from_entry(entry));
            let doc = en_search::load::read_text(&idx.root.join(rel))
                .ok()
                .map(|text| en_search::text::prepare(&file_title(entry), text));
            upserts.push((entry.clone(), source, doc, existed));
        }
    }
    let removed = old_meta
        .keys()
        .filter(|rel| !idx.files.contains_key(*rel) && !dirty_rels.contains(*rel))
        .cloned()
        .collect();
    FolderRefreshOutcome::Changed { skipped: idx.skipped, upserts, removed }
}

fn format_refresh_summary(updated: usize, added: usize, removed: usize, conflicts: usize) -> String {
    let mut parts = Vec::new();
    if updated > 0 {
        parts.push(format!("{updated} updated"));
    }
    if added > 0 {
        parts.push(format!("{added} added"));
    }
    if removed > 0 {
        parts.push(format!("{removed} removed"));
    }
    if conflicts > 0 {
        parts.push(format!("{conflicts} {}", if conflicts == 1 { "conflict" } else { "conflicts" }));
    }
    if parts.is_empty() {
        "Folder up to date".to_string()
    } else {
        format!("Refreshed folder ({})", parts.join(", "))
    }
}

