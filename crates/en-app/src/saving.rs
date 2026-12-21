//! Saving the open files through `org_store::save`.
use crate::workspace::Workspace;
use gpui_kit::*;
use en_editor::{Buffer, OrgEditor};
use org_store::{EmacsLock, Expect, External, OnDisk};
use std::path::{Path, PathBuf};

/// How often a lock-paused file re-checks its Emacs lock.
pub const LOCK_POLL_MS: u64 = 2_000;

/// Idle time after the last edit before a dirty file is autosaved.
pub const AUTOSAVE_MS: u64 = 2_000;
/// How long after an edit a visible agenda follows it.
pub const LIVE_AGENDA_MS: u64 = 400;
/// Minimum interval between focus-triggered background folder refreshes.
pub const FOCUS_REFRESH_MS: u64 = 500;

/// Outcome of checking one open file against disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckOutcome {
    Unchanged,
    Reloaded,
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    Command,
    Autosave,
    Close,
    Blur,
    Quit,
    KeepMine,
    SaveAnyway,
    /// A move or refile saving a file it changed: like `Command`, but silent and never paused for composing.
    Refile,
    /// A capture saving the open file it was filed into: like `Refile`.
    Capture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pause {
    Conflict(org_store::OnDisk),
    Locked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveResult {
    Saved,
    Clean,
    Paused,
    Refused(String),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileState {
    pub expect: Expect,
    pub lossy: bool,
    pub pause: Option<Pause>,
    pub lock: Option<EmacsLock>,
    pub saving: bool,
    /// The file is being renamed on disk: saves queue and checks wait until it lands.
    pub moving: bool,
    pub again: Option<Why>,
    /// A check was asked for while a save was in flight: run it once the save lands.
    pub recheck: bool,
    /// A lock poll timer is running for this file.
    pub polling: bool,
}

thread_local! {
    static WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test hook: how many saves have landed on this thread (the UI thread, where `landed` runs).
pub fn writes() -> usize {
    WRITES.with(|w| w.get())
}

impl FileState {
    /// The state of a file just read: `disk` is what the buffer starts from.
    pub fn opened(disk: org_store::Disk, lossy: bool) -> Self {
        FileState { expect: Expect::File(disk), lossy, pause: None, lock: None, saving: false, moving: false, again: None, recheck: false, polling: false }
    }
}

/// How a quit ends once the saves and prompts allow it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// `app::quit`: the whole app exits.
    App,
    /// The window's close button: the window closes (by the platform when nothing was dirty, else by the flow).
    Window,
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Workspace {
    /// Saves the file open at `path` through `org_store::save`, off the UI thread. See Task 14a for the flow.
    pub fn save_file(&mut self, path: &Path, why: Why, cx: &mut Context<Self>) -> Task<SaveResult> {
        let name = name_of(path);
        if self.demo {
            return Task::ready(SaveResult::Refused("a demo run never saves".into()));
        }
        let Some(ed) = self.view_for(path, cx) else {
            return Task::ready(SaveResult::Refused(format!("{name} is not open")));
        };
        let command = why == Why::Command;
        let forced = matches!(why, Why::KeepMine | Why::SaveAnyway);
        let Some(st) = self.files.get_mut(path) else {
            return Task::ready(SaveResult::Refused(format!("{name} has no file state")));
        };
        if st.lossy {
            let m = format!("{name} is not UTF-8 and is read-only; not saved");
            if command {
                self.message(m.clone(), cx);
            }
            return Task::ready(SaveResult::Refused(m));
        }
        let dirty = ed.read(cx).is_dirty(cx);
        if !dirty && why != Why::KeepMine {
            if command {
                self.message("(No changes need to be saved)", cx);
            }
            return Task::ready(SaveResult::Clean);
        }
        if st.pause.is_some() && !forced {
            return Task::ready(SaveResult::Paused);
        }
        // A composition in any view of the buffer. `save_file` is never called from inside a view's update, which
        // `Buffer::composing` needs.
        if matches!(why, Why::Autosave | Why::Blur) && ed.read(cx).buffer().read(cx).composing(cx) {
            return Task::ready(SaveResult::Paused);
        }
        if st.saving || st.moving {
            st.again = Some(why);
            return Task::ready(SaveResult::Paused);
        }
        // Keep mine adopts the version the conflict bar was raised for, never a fresh read.
        let expect = match (&why, &st.pause) {
            (Why::KeepMine, Some(Pause::Conflict(org_store::OnDisk::Changed(l)))) => Expect::File(l.disk.clone()),
            (Why::KeepMine, Some(Pause::Conflict(org_store::OnDisk::Missing))) => Expect::Absent,
            _ => st.expect.clone(),
        };
        st.saving = true;
        let (text, id, version): (std::sync::Arc<str>, u64, u64) = {
            let e = ed.read(cx);
            (e.text(cx).into(), e.state_id(cx), e.version(cx))
        };
        let snapshot = text.clone();
        let (lossy, ignore_lock, target) = (st.lossy, why == Why::SaveAnyway, path.to_path_buf());
        let job = cx.background_spawn(async move {
            org_store::save(&org_store::SaveRequest { path: &target, text: &text, expect: &expect, lossy, ignore_lock })
        });
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let r = job.await;
            this.update(cx, |w, cx| w.landed(&path, why, id, version, snapshot, r, cx)).unwrap_or(SaveResult::Failed("window closed".into()))
        })
    }

    /// Back on the main thread: records the outcome of a save of buffer state `id`.
    fn landed(
        &mut self,
        path: &Path,
        why: Why,
        id: u64,
        version: u64,
        snapshot: std::sync::Arc<str>,
        r: Result<org_store::Disk, org_store::SaveError>,
        cx: &mut Context<Self>,
    ) -> SaveResult {
        use org_store::SaveError as E;
        let name = name_of(path);
        let command = why == Why::Command;
        let ed = self.view_for(path, cx);
        let Some(st) = self.files.get_mut(path) else { return SaveResult::Failed("file closed".into()) };
        st.saving = false;
        let mut saved = None;
        let (result, echo) = match r {
            Ok(disk) => {
                st.expect = Expect::File(disk.clone());
                st.pause = None;
                WRITES.with(|w| w.set(w.get() + 1));
                if let Some(ed) = &ed {
                    ed.update(cx, |e, cx| e.mark_saved(id, cx));
                }
                saved = Some(disk);
                (SaveResult::Saved, command.then(|| format!("Wrote {name}")))
            }
            Err(E::Locked(l)) => {
                if !matches!(st.pause, Some(Pause::Conflict(_))) {
                    st.pause = Some(Pause::Locked);
                }
                st.lock = Some(l);
                (SaveResult::Paused, None)
            }
            Err(E::Conflict(od)) => {
                st.pause = Some(Pause::Conflict(od));
                (SaveResult::Paused, None)
            }
            Err(E::Lossy) => {
                let m = format!("{name} is not UTF-8 and is read-only; not saved");
                (SaveResult::Refused(m.clone()), Some(m))
            }
            Err(E::Protected(m)) => (SaveResult::Refused(m.clone()), Some(m)),
            Err(E::Io(e)) => (SaveResult::Failed(e.clone()), Some(format!("Could not save {name}: {e}"))),
        };
        let again = st.again.take();
        let recheck = std::mem::take(&mut st.recheck);
        if let Some(disk) = saved {
            self.refresh_after_save(path, snapshot, version, &disk, cx);
        }
        if let Some(m) = echo {
            self.message(m, cx);
        }
        if let Some(w) = again {
            self.save_file(path, w, cx).detach();
        }
        if recheck {
            self.check_file(path, true, cx);
        }
        self.ensure_lock_poll(path, cx);
        cx.notify();
        result
    }

    /// Looks for an Emacs lock on the open file at `path` (background), then `lock_checked`. Never touches the lock.
    pub fn check_lock(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.files.contains_key(path) {
            return;
        }
        let target = path.to_path_buf();
        let job = cx.background_spawn(async move { org_store::emacs_lock(&target) });
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let lock = job.await;
            this.update(cx, |w, cx| w.lock_checked(&path, lock, cx)).ok();
        })
        .detach();
    }

    /// A lock found pauses the file unless a conflict is already paused (it takes precedence). A lock gone clears
    /// the pause and saves a dirty buffer.
    fn lock_checked(&mut self, path: &Path, lock: Option<EmacsLock>, cx: &mut Context<Self>) {
        let Some(st) = self.files.get_mut(path) else { return };
        if st.saving {
            return;
        }
        match lock {
            Some(l) => {
                st.lock = Some(l);
                if st.pause.is_none() {
                    st.pause = Some(Pause::Locked);
                }
            }
            None => {
                st.lock = None;
                if st.pause == Some(Pause::Locked) {
                    st.pause = None;
                    let dirty = self.view_for(path, cx).is_some_and(|e| e.read(cx).is_dirty(cx));
                    if dirty && self.settings.autosave {
                        self.save_file(path, Why::Autosave, cx).detach();
                    }
                }
            }
        }
        self.ensure_lock_poll(path, cx);
        cx.notify();
    }

    /// While `path` is lock-paused, re-checks its lock every `LOCK_POLL_MS`.
    fn ensure_lock_poll(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(st) = self.files.get_mut(path) else { return };
        if st.polling || st.pause != Some(Pause::Locked) {
            return;
        }
        st.polling = true;
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(LOCK_POLL_MS)).await;
            let Ok(next) = this.update(cx, |w, _| {
                let Some(st) = w.files.get_mut(&path) else { return None };
                if st.pause != Some(Pause::Locked) {
                    st.polling = false;
                    return None;
                }
                Some(path.clone())
            }) else {
                return;
            };
            let Some(target) = next else { return };
            let lock = cx.background_spawn(async move { org_store::emacs_lock(&target) }).await;
            let Ok(again) = this.update(cx, |w, cx| {
                w.lock_checked(&path, lock, cx);
                w.files.get_mut(&path).is_some_and(|st| {
                    if st.pause != Some(Pause::Locked) {
                        st.polling = false;
                    }
                    st.polling
                })
            }) else {
                return;
            };
            if !again {
                return;
            }
        })
        .detach();
    }

    /// Test hook: how many live agenda refreshes have run.
    #[doc(hidden)]
    pub fn live_refreshes(&self) -> usize {
        self.live_refreshes
    }

    /// `app::save_anyway`: saves past the lock test; the hash check still runs.
    pub fn save_anyway(&mut self, cx: &mut Context<Self>) {
        self.save_active(Why::SaveAnyway, cx);
    }

    /// An edit landed in the open file `path`: restarts its idle timer. When it fires, autosave saves it, or
    /// (autosave off) the index entry and the corpus are refreshed from the buffer.
    pub(crate) fn restart_idle_for(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.restart_file_timer(path, AUTOSAVE_MS, |w| &mut w.idle, |w, path, cx| {
            if w.settings.autosave {
                w.save_file(path, Why::Autosave, cx).detach();
            } else {
                w.refresh_from_buffer(path, cx);
            }
        }, cx);
    }

    /// An edit landed while an agenda is visible: after a short pause the file's index entry, and with it the
    /// agenda, follows the buffer. Nothing is saved.
    pub(crate) fn restart_live_for(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.restart_file_timer(path, LIVE_AGENDA_MS, |w| &mut w.live_ticks, |w, path, cx| {
            w.live_refreshes += 1;
            w.refresh_from_buffer(path, cx);
        }, cx);
    }

    /// Restarts `path`'s timer among `ticks`: only the newest one runs `fire`. The timer holds the buffer, not a
    /// view, so closing the view that typed does not cost the file its timer.
    fn restart_file_timer(
        &mut self,
        path: PathBuf,
        ms: u64,
        ticks: fn(&mut Self) -> &mut std::collections::HashMap<PathBuf, u64>,
        fire: fn(&mut Self, &Path, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let Some(buffer) = self.buffer_of(&path, cx).map(|b| b.downgrade()) else { return };
        let n = ticks(self).entry(path).or_insert(0);
        *n += 1;
        let tick = *n;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(ms)).await;
            this.update(cx, |w, cx| {
                // The file may have moved since: the buffer knows where it is now.
                let Some(path) = buffer.upgrade().and_then(|b| b.read(cx).path().cloned()) else { return };
                if ticks(w).get(&path) != Some(&tick) {
                    return;
                }
                ticks(w).remove(&path);
                fire(w, &path, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Autosave off: refreshes the index entry and the corpus from the buffer text so dirty tabs search right.
    /// The mtime is left at zero so a cached entry never looks current for a file that differs from the buffer.
    pub(crate) fn refresh_from_buffer(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(ed) = self.view_for(path, cx) else { return };
        let Ok(rel) = path.strip_prefix(&self.root) else { return };
        if self.index.is_none() || !org_index::is_indexed_path(rel) {
            return;
        }
        let (text, version): (std::sync::Arc<str>, u64) = {
            let e = ed.read(cx);
            (e.text(cx).into(), e.version(cx))
        };
        let (rel, ticket, defaults, len, plain) = (rel.to_path_buf(), self.index_gen, self.defaults(), text.len() as u64, self.plain_stamps());
        let search = self.corpus.is_some();
        let job = cx.background_spawn({
            let text = text.clone();
            async move { entry_and_doc(&rel, &text, len, (0, 0), &defaults, plain, search) }
        });
        cx.spawn(async move |this, cx| {
            let (entry, doc) = job.await;
            this.update(cx, |w, cx| w.entry_landed(ticket, entry, doc, text, version, cx)).ok();
        })
        .detach();
    }

    /// After a save: `file_entry` on the background executor, then `set_entry`, the corpus and the sidebar rows
    /// on the main thread. The entry is computed from the saved snapshot, never a fresh read.
    pub(crate) fn refresh_after_save(&mut self, path: &Path, snapshot: std::sync::Arc<str>, version: u64, disk: &org_store::Disk, cx: &mut Context<Self>) {
        let Ok(rel) = path.strip_prefix(&self.root) else { return };
        if self.index.is_none() || !org_index::is_indexed_path(rel) {
            return;
        }
        let (rel, ticket, defaults, plain) = (rel.to_path_buf(), self.index_gen, self.defaults(), self.plain_stamps());
        let mtime = disk
            .mtime
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
        let len = disk.len;
        let text = snapshot.clone();
        let search = self.corpus.is_some();
        let job = cx.background_spawn({
            let rel = rel.clone();
            async move { entry_and_doc(&rel, &text, len, mtime, &defaults, plain, search) }
        });
        cx.spawn(async move |this, cx| {
            let (entry, doc) = job.await;
            this.update(cx, |w, cx| w.entry_landed(ticket, entry, doc, snapshot, version, cx)).ok();
        })
        .detach();
    }

    /// Main thread: installs a refreshed entry in the index, the corpus and the sidebar.
    /// `doc` is the text already tokenised for search by the job that built the entry; without one (the corpus
    /// loaded after that job began) it is built here.
    pub(crate) fn entry_landed(
        &mut self,
        ticket: usize,
        entry: (org_index::FileEntry, std::sync::Arc<org_index::SourceFile>),
        doc: Option<en_search::text::Prepared>,
        text: std::sync::Arc<str>,
        version: u64,
        cx: &mut Context<Self>,
    ) {
        let (entry, source) = entry;
        if ticket != self.index_gen {
            return;
        }
        if self.indexed_version.get(&self.root.join(&entry.rel_path)).is_some_and(|&v| v > version) {
            return; // a refresh of newer text already landed
        }
        let (rel, title) = (entry.rel_path.clone(), crate::workspace::file_title(&entry));
        let Some(index) = self.index.as_mut() else { return };
        if let Some(old) = index.files.get(&rel) {
            crate::sidebar_rows::rekey_open(&mut self.open, &rel, &old.headings, &entry.headings);
        }
        index.set_entry(entry);
        self.agenda = self.agenda.with_source_file(source);
        // The entry was built from the text of editor version `version`.
        self.indexed_version.insert(self.root.join(&rel), version);
        if let Some(corpus) = self.corpus.as_mut() {
            let doc = doc.unwrap_or_else(|| en_search::text::prepare(&title, text.to_string()));
            std::sync::Arc::make_mut(corpus).set_prepared(&rel, doc);
            self.corpus_status = format!("Search: {} files", self.corpus.as_ref().map_or(0, |c| c.len()));
        }
        self.sync_index_meta();
        self.rebuild_rows(cx);
        self.refresh_search(cx);
        cx.notify();
    }

    /// Whether `path` is currently open with unsaved edits.
    pub(crate) fn is_open_dirty(&self, path: &Path, cx: &App) -> bool {
        self.view_for(path, cx).is_some_and(|e| e.read(cx).is_dirty(cx))
    }

    /// Saves the active tab's file.
    pub fn save_active(&mut self, why: Why, cx: &mut Context<Self>) {
        if matches!(why, Why::Command | Why::SaveAnyway) && self.refuse_sample_save(cx) {
            return;
        }
        if let Some(p) = self.active_path(cx) {
            self.save_file(&p, why, cx).detach();
        }
    }

    /// `file::reload` (`revert-buffer`): re-reads the active file from disk. Clean modified tabs reload cleanly
    /// (keeping folds/point/narrowing); dirty tabs never silently discard edits.
    pub fn reload_active(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.active_path(cx) else {
            self.message("No file to reload", cx);
            return;
        };
        let Some(buffer) = self.buffer_of(&path, cx).map(|b| b.downgrade()) else {
            self.message("No file to reload", cx);
            return;
        };
        let name = name_of(&path);
        let Some(st) = self.files.get(&path) else {
            self.message("No file to reload", cx);
            return;
        };
        if st.saving || st.moving {
            self.message(format!("{name} is busy; try again"), cx);
            return;
        }
        let expect = st.expect.clone();
        let target = path.clone();
        let defaults = self.defaults();
        let job = cx.background_spawn(async move {
            let on_disk = org_store::verify(&target, &expect)?;
            let doc = match &on_disk {
                OnDisk::Changed(l) => Some(org_core::Document::parse(l.text.clone(), &defaults)),
                _ => None,
            };
            Ok::<_, std::io::Error>((on_disk, doc))
        });
        cx.spawn(async move |this, cx| {
            let r = job.await;
            this.update(cx, |w, cx| w.reloaded_active(&path, buffer, r, cx)).ok();
        })
        .detach();
    }

    fn reloaded_active(
        &mut self,
        path: &Path,
        buffer: WeakEntity<Buffer>,
        r: Result<(OnDisk, Option<org_core::Document>), std::io::Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self.view_of_buffer(path, &buffer, cx) else { return };
        let Some(st) = self.files.get_mut(path) else { return };
        if st.saving || st.moving {
            return;
        }
        let name = name_of(path);
        match r {
            Err(e) => {
                self.message(format!("Could not reload {name}: {e}"), cx);
            }
            Ok((on_disk, doc)) => {
                let dirty = ed.read(cx).is_dirty(cx);
                if dirty {
                    match on_disk {
                        OnDisk::Changed(l) => {
                            if !matches!(st.pause, Some(Pause::Conflict(OnDisk::Changed(_)))) {
                                st.pause = Some(Pause::Conflict(OnDisk::Changed(l)));
                            }
                            self.message(format!("Unsaved changes in {name}: save or resolve before reloading"), cx);
                        }
                        OnDisk::Missing => {
                            if !matches!(st.pause, Some(Pause::Conflict(OnDisk::Changed(_)))) {
                                st.pause = Some(Pause::Conflict(OnDisk::Missing));
                            }
                            self.message(format!("Unsaved changes in {name}: {name} was deleted on disk"), cx);
                        }
                        OnDisk::Same => {
                            self.message(format!("Unsaved changes in {name}: save or resolve before reloading"), cx);
                        }
                    }
                    cx.notify();
                } else {
                    match on_disk {
                        OnDisk::Same => {
                            if matches!(st.pause, Some(Pause::Conflict(_))) {
                                st.pause = None;
                            }
                            self.message("Already up to date", cx);
                        }
                        OnDisk::Changed(l) => {
                            if let Some(doc) = doc {
                                self.reload_buffer(path, l, doc, cx);
                            }
                        }
                        OnDisk::Missing => {
                            st.pause = Some(Pause::Conflict(OnDisk::Missing));
                            if let Ok(rel) = path.strip_prefix(&self.root).map(Path::to_path_buf) {
                                self.remove_from_index(&rel, None, cx);
                            }
                            self.message(format!("{name} was deleted on disk"), cx);
                            cx.notify();
                        }
                    }
                }
            }
        }
    }

    /// Checks the open file at `path` against the disk: `verify` (a watcher event, `full`) or `quick_check` (focus),
    /// on the background executor, then `decide`. A clean tab reloads; a dirty one or a vanished file pauses on a
    /// conflict. A check made while the file is being saved runs once after the save lands.
    pub fn check_file(&mut self, path: &Path, full: bool, cx: &mut Context<Self>) {
        self.check_file_task(path, full, cx).detach();
    }

    pub(crate) fn check_file_task(&mut self, path: &Path, full: bool, cx: &mut Context<Self>) -> Task<CheckOutcome> {
        let Some(buffer) = self.buffer_of(path, cx).map(|b| b.downgrade()) else {
            return Task::ready(CheckOutcome::Unchanged);
        };
        let Some(st) = self.files.get_mut(path) else {
            return Task::ready(CheckOutcome::Unchanged);
        };
        if st.moving {
            return Task::ready(CheckOutcome::Unchanged); // the move's own events: both paths are ignored while it runs
        }
        if st.saving {
            st.recheck = true;
            return Task::ready(CheckOutcome::Unchanged);
        }
        let expect = st.expect.clone();
        let target = path.to_path_buf();
        let defaults = self.defaults();
        let job = cx.background_spawn(async move {
            let on_disk = if full { org_store::verify(&target, &expect) } else { org_store::quick_check(&target, &expect) }.ok()?;
            let doc = match &on_disk {
                OnDisk::Changed(l) => Some(org_core::Document::parse(l.text.clone(), &defaults)),
                _ => None,
            };
            Some((on_disk, doc))
        });
        let path = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let Some((on_disk, doc)) = job.await else { return CheckOutcome::Unchanged };
            this.update(cx, |w, cx| w.checked(&path, buffer, on_disk, doc, cx)).unwrap_or(CheckOutcome::Unchanged)
        })
    }

    fn checked(
        &mut self,
        path: &Path,
        buffer: WeakEntity<Buffer>,
        on_disk: OnDisk,
        doc: Option<org_core::Document>,
        cx: &mut Context<Self>,
    ) -> CheckOutcome {
        // The buffer, not a view of it: focus may have moved, but a closed and reopened file is another buffer.
        let Some(ed) = self.view_of_buffer(path, &buffer, cx) else { return CheckOutcome::Unchanged };
        let Some(st) = self.files.get_mut(path) else { return CheckOutcome::Unchanged };
        if st.moving {
            return CheckOutcome::Unchanged;
        }
        if st.saving {
            st.recheck = true;
            return CheckOutcome::Unchanged;
        }
        let dirty = ed.read(cx).is_dirty(cx);
        match org_store::decide(on_disk, dirty) {
            External::Ignore => CheckOutcome::Unchanged,
            External::Reload(l) => {
                if let Some(doc) = doc {
                    self.reload_buffer(path, l, doc, cx);
                    CheckOutcome::Reloaded
                } else {
                    CheckOutcome::Unchanged
                }
            }
            External::Conflict(x) => {
                // A Changed conflict records the version its bar was raised for; keep mine adopts exactly that.
                if !matches!(st.pause, Some(Pause::Conflict(OnDisk::Changed(_)))) {
                    st.pause = Some(Pause::Conflict(x));
                }
                cx.notify();
                CheckOutcome::Conflict
            }
        }
    }

    /// The view to drive for `path`, if its buffer is still `buffer`.
    pub(crate) fn view_of_buffer(&self, path: &Path, buffer: &WeakEntity<Buffer>, cx: &App) -> Option<Entity<OrgEditor>> {
        self.view_for(path, cx).filter(|e| e.read(cx).buffer().downgrade() == *buffer)
    }

    /// Replaces a clean buffer's text with what is on disk, each view keeping its folds,
    /// point and narrowing by outline path.
    pub(crate) fn reload_buffer(&mut self, path: &Path, l: org_store::Loaded, doc: org_core::Document, cx: &mut Context<Self>) {
        let Some(ed) = self.view_for(path, cx) else { return };
        let lossy = l.lossy;
        ed.update(cx, |e, cx| e.reload_document(doc.clone(), lossy, cx));
        let name = name_of(path);
        if let Some(st) = self.files.get_mut(path) {
            st.expect = Expect::File(l.disk.clone());
            st.pause = None;
            st.lossy = lossy;
        }
        self.set_lossy_bar(path, lossy.then(|| format!("Not UTF-8: {name} (shown read-only; \u{FFFD} marks bad bytes)")));
        let version = ed.read(cx).version(cx);
        self.refresh_after_save(path, doc.text.as_str().into(), version, &l.disk, cx);
        self.sync_active(cx);
        self.message(format!("Reloaded {name} from disk"), cx);
    }

    pub fn file_state(&self, path: &Path) -> Option<&FileState> {
        self.files.get(path)
    }

    pub fn file_state_mut(&mut self, path: &Path) -> Option<&mut FileState> {
        self.files.get_mut(path)
    }

    /// Paths of the dirty, saveable (UTF-8) files, once each, in open order.
    fn dirty_tabs(&self, cx: &App) -> Vec<PathBuf> {
        self.buffer_paths(cx)
            .into_iter()
            .filter(|p| {
                let lossy = self.files.get(p).is_some_and(|s| s.lossy);
                !lossy && self.view_for(p, cx).is_some_and(|e| e.read(cx).is_dirty(cx))
            })
            .collect()
    }

    /// Asks `msg` with `buttons` and waits for the index of the one pressed.
    async fn ask(this: &WeakEntity<Self>, cx: &mut AsyncWindowContext, msg: String, buttons: &'static [&'static str]) -> Option<usize> {
        let rx = this.update_in(cx, |_, window, cx| window.prompt(PromptLevel::Warning, &msg, None, buttons, cx)).ok()?;
        rx.await.ok()
    }

    /// Ctrl-W: closes `cur`, first saving a dirty file or asking about it.
    pub(crate) fn close_checked(&mut self, cur: Entity<crate::dock::TabPanel>, window: &mut Window, cx: &mut Context<Self>) {
        let (path, ed) = {
            let p = cur.read(cx);
            (p.path().map(Path::to_path_buf), p.editor().cloned())
        };
        let (Some(path), Some(ed)) = (path, ed) else { return self.close_panel(cur, window, cx) };
        let lossy = self.files.get(&path).is_some_and(|s| s.lossy);
        // Another pane still shows the file: only this view goes, so there is nothing to save or ask. Counted in
        // panes, never `Buffer::view_count()` (a closed view's entity may still be alive).
        if self.views_of(&path, cx).len() > 1 || lossy || !ed.read(cx).is_dirty(cx) {
            return self.close_panel(cur, window, cx);
        }
        if self.quitting {
            return;
        }
        self.quitting = true;
        let name = name_of(&path);
        let autosave = self.settings.autosave;
        // The tab that was asked about: by the time of the answer another view of the file may be the one
        // `find_tab` finds.
        let asked = cur.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let msg = format!("{name} has unsaved changes.");
            let close = if autosave {
                let saved = match this.update(cx, |w, cx| w.save_file(&path, Why::Close, cx)) {
                    Ok(t) => t.await == SaveResult::Saved,
                    Err(_) => return,
                };
                saved || Self::ask(&this, cx, msg, &["Close without saving", "Cancel"]).await == Some(0)
            } else {
                match Self::ask(&this, cx, msg, &["Save", "Don't save", "Cancel"]).await {
                    Some(0) => match this.update(cx, |w, cx| w.save_file(&path, Why::Close, cx)) {
                        Ok(t) => t.await == SaveResult::Saved,
                        Err(_) => return,
                    },
                    Some(1) => true,
                    _ => false,
                }
            };
            this.update_in(cx, |w, window, cx| {
                w.quitting = false;
                if close {
                    if let Some(p) = asked.upgrade().filter(|p| w.live(cx).contains(p)) {
                        w.close_panel(p, window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// `app::quit` and the window close. With nothing to save this finishes at once and returns true. Otherwise it
    /// returns false and runs the saves and prompts, finishing the quit itself when they allow it.
    pub(crate) fn quit_or_close(&mut self, finish: Finish, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quitting {
            return false;
        }
        if self.dirty_tabs(cx).is_empty() {
            match finish {
                Finish::App => self.finish_quit(finish, window, cx),
                // The platform closes the window when this returns true.
                Finish::Window => self.remember_all(cx),
            }
            return true;
        }
        self.quitting = true;
        let autosave = self.settings.autosave;
        cx.spawn_in(window, async move |this, cx| {
            if Self::quit_allowed(&this, autosave, cx).await {
                this.update_in(cx, |w, window, cx| {
                    w.quitting = false;
                    w.finish_quit(finish, window, cx);
                })
                .ok();
            } else {
                this.update(cx, |w, _| w.quitting = false).ok();
            }
        })
        .detach();
        false
    }

    /// Saves what should be saved and asks about the rest; true when the quit may go on.
    async fn quit_allowed(this: &WeakEntity<Self>, autosave: bool, cx: &mut AsyncWindowContext) -> bool {
        if !autosave {
            let n = this.update(cx, |w, cx| w.dirty_tabs(cx).len()).unwrap_or(0);
            let msg = format!("{n} {} unsaved changes.", if n == 1 { "file has" } else { "files have" });
            match Self::ask(this, cx, msg, &["Save all", "Quit without saving", "Cancel"]).await {
                Some(0) => {}
                Some(1) => return true,
                _ => return false,
            }
        }
        let paths = this.update(cx, |w, cx| w.dirty_tabs(cx)).unwrap_or_default();
        let mut tasks = Vec::new();
        for p in &paths {
            match this.update(cx, |w, cx| w.save_file(p, Why::Quit, cx)) {
                Ok(t) => tasks.push(t),
                Err(_) => return false,
            }
        }
        for t in tasks {
            t.await;
        }
        let left = this.update(cx, |w, cx| w.dirty_tabs(cx).len()).unwrap_or(0);
        if left == 0 {
            return true;
        }
        let msg = format!("{left} {} unsaved changes.", if left == 1 { "file has" } else { "files have" });
        Self::ask(this, cx, msg, &["Quit without saving", "Cancel"]).await == Some(0)
    }

    fn remember_all(&mut self, cx: &mut Context<Self>) {
        let all = self.live(cx);
        self.remember(&all, cx);
        self.save_state();
    }

    /// Remembers the fold state and the open tabs, then exits or closes the window.
    fn finish_quit(&mut self, finish: Finish, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_all(cx);
        match finish {
            Finish::App => cx.quit(),
            Finish::Window => window.remove_window(),
        }
    }
}

/// Background half of an entry refresh: the index entry with its agenda source and, when a search corpus is
/// loaded (`search`), the text tokenised for it. Both read the whole text, so neither runs on the UI thread.
#[allow(clippy::type_complexity)]
fn entry_and_doc(
    rel: &Path,
    text: &str,
    len: u64,
    mtime: (u64, u32),
    defaults: &org_core::Defaults,
    plain: bool,
    search: bool,
) -> ((org_index::FileEntry, std::sync::Arc<org_index::SourceFile>), Option<en_search::text::Prepared>) {
    let entry = crate::workspace::entry_with_source(rel, text, len, mtime, defaults, plain);
    let doc = search.then(|| en_search::text::prepare(&crate::workspace::file_title(&entry.0), text.to_string()));
    (entry, doc)
}
