//! Subtree archiving (`org-archive-subtree`) and clocking (`org-clock-in`, `org-clock-out`,
//! `org-clock-cancel`) UI commands and footer clock indicator.
//!
//! Archiving follows the repo's single-write-door and target-first rules:
//! - Closed/new `<file>_archive` targets are loaded via `org_store::load` and written via
//!   `org_store::save` with `Expect::File` / `Expect::Absent` and Emacs `.#` lock checks.
//! - Open `<file>_archive` targets are updated via `OrgEditor::apply_op` and saved via
//!   `Workspace::save_file`.
//! - The subtree is removed from the source buffer ONLY after the archive target write succeeds,
//!   as a single undo step.
//!
//! Clocking mutates only the live buffer via `OrgEditor::apply_op` (single undo step) and never
//! writes directly to disk.
use crate::outline_move::{before_door, log_write, name_of, Via};
use crate::saving::{Pause, SaveResult, Why};
use crate::sidebar_rows;
use crate::workspace::Workspace;
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::{
    apply_splices, archive_rel_path, archive_subtree, clock_cancel, clock_in, clock_out,
    find_open_clock, heading_index_at, map_offset, subtree_range, ArchiveMeta, ClockTime, Document,
    OpError, OpResult, Splice,
};
use org_store::{EmacsLock, Expect, Loaded, OnDisk, SaveError, SaveRequest};
use std::path::{Path, PathBuf};

const OUTSIDE_NARROW: &str = "Cannot edit outside narrowed region";
const ARCHIVE_OUTSIDE_NARROW: &str = "Cannot archive outside narrowed region";
const CLOCK_OUTSIDE_NARROW: &str = "Open clock is outside narrowed region; widen first";
const MAX_CLOCK_TITLE_CHARS: usize = 32;

/// Outcome of an archive operation (useful for headless tests and callers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveOutcome {
    Archived(PathBuf),
    Refused(String),
    Failed(String),
}

enum TargetRead {
    Missing,
    Loaded { loaded: Loaded, doc: Document },
    IoError(String),
}

struct OpenBufSnap {
    path: PathBuf,
    buffer: WeakEntity<en_editor::Buffer>,
    version: u64,
    expect: Expect,
}

fn archive_time_str(now: ClockTime) -> String {
    let s = now.format_inactive();
    s.trim_start_matches('[').trim_end_matches(']').to_string()
}

fn archive_target_path(source: &Path) -> (PathBuf, String) {
    let name = archive_rel_path(&name_of(source));
    (source.with_file_name(&name), name)
}

fn load_archive_target(path: &Path, defaults: &org_core::Defaults) -> TargetRead {
    match org_store::load(path) {
        Ok(loaded) => {
            let doc = Document::parse(loaded.text.clone(), defaults);
            TargetRead::Loaded { loaded, doc }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => TargetRead::Missing,
        Err(e) => TargetRead::IoError(e.to_string()),
    }
}

fn save_refusal_msg(name: &str, e: &SaveError) -> String {
    match e {
        SaveError::Conflict(_) => format!("{name} changed on disk; nothing was archived"),
        SaveError::Locked(_) => format!("{name} is being edited in Emacs; nothing was archived"),
        SaveError::Lossy => format!("{name} is not UTF-8 and is read-only; nothing was archived"),
        SaveError::Protected(m) => m.clone(),
        SaveError::Io(e) => format!("Could not save {name}: {e}; nothing was archived"),
    }
}

fn save_result_reason(r: &SaveResult) -> String {
    match r {
        SaveResult::Saved | SaveResult::Clean => "nothing was written".into(),
        SaveResult::Paused => "the file is paused or locked".into(),
        SaveResult::Refused(m) | SaveResult::Failed(m) => m.clone(),
    }
}

fn check_write_guard(path: &Path) -> Result<(), String> {
    if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
        org_index::protect::check_not_protected(path, &[])?;
    }
    Ok(())
}

fn truncate_clock_title(title: &str, max_chars: usize) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return "(untitled)".to_string();
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = trimmed.chars().take(keep).collect();
    out.push('\u{2026}');
    out
}

fn check_clock_writable(ws: &mut Workspace, ed: &Entity<OrgEditor>, cx: &mut Context<Workspace>) -> bool {
    let (read_only, path) = ed.read_with(cx, |e, cx| (e.read_only(cx), e.path(cx).cloned()));
    if path.as_ref().is_some_and(|p| ws.files.get(p).is_some_and(|st| st.lossy)) {
        ws.message("Buffer is read-only (not UTF-8)", cx);
        return false;
    }
    if read_only {
        ws.message("Buffer is read-only", cx);
        return false;
    }
    true
}

fn finish_clock_edit(
    ws: &mut Workspace,
    ed: &Entity<OrgEditor>,
    splices: Vec<Splice>,
    point: usize,
    cx: &mut Context<Workspace>,
) -> Result<(), &'static str> {
    if splices.is_empty() {
        return Ok(());
    }
    let caret = map_offset(&splices, point);
    let applied = ed.update(cx, |e, cx| e.apply_op(OpResult { splices, caret }, Vec::new(), cx));
    if !applied {
        return Err(if ed.read(cx).read_only(cx) { "Buffer is read-only" } else { OUTSIDE_NARROW });
    }
    if let Some(path) = ed.read(cx).path(cx).cloned() {
        ws.refresh_from_buffer(&path, cx);
        ws.sync_style_from_buffer(&path, ed, cx);
    }
    cx.notify();
    Ok(())
}

impl Workspace {
    /// Checks all pre-write guards for an open buffer participating in archiving.
    fn archive_buffer_guard(
        &self,
        path: &Path,
        buffer: Option<&WeakEntity<en_editor::Buffer>>,
        expected_version: Option<u64>,
        cx: &App,
    ) -> Result<(Entity<OrgEditor>, OpenBufSnap), String> {
        let name = name_of(path);
        let nothing = |m: String| format!("{m}; nothing was archived");
        let ed = match buffer {
            Some(w) => self.view_of_buffer(path, w, cx),
            None => self.find_tab_editor(path, cx),
        }
        .ok_or_else(|| nothing(format!("{name} is not open")))?;
        let Some(st) = self.files.get(path) else {
            return Err(nothing(format!("{name} has no file state")));
        };
        if st.lossy {
            return Err(nothing(format!("{name} is not UTF-8 and is read-only")));
        }
        match &st.pause {
            Some(Pause::Conflict(OnDisk::Missing)) => {
                return Err(nothing(format!("{name} was deleted on disk")));
            }
            Some(Pause::Conflict(_)) => {
                return Err(nothing(format!("{name} has unresolved changes on disk")));
            }
            Some(Pause::Locked) => {
                return Err(nothing(format!("{name} is being edited in Emacs")));
            }
            None => {}
        }
        if st.saving || st.moving {
            return Err(format!("{name} is being saved; try again"));
        }
        let (version, ro, buf) = ed.read_with(cx, |e, cx| {
            (e.version(cx), e.read_only(cx), e.buffer().downgrade())
        });
        if ro {
            return Err(nothing(format!("{name} is read-only")));
        }
        if expected_version.is_some_and(|v| v != version) {
            return Err(nothing(format!("{name} changed during archiving")));
        }
        check_write_guard(path)?;
        Ok((
            ed,
            OpenBufSnap {
                path: path.to_path_buf(),
                buffer: buf,
                version,
                expect: st.expect.clone(),
            },
        ))
    }

    fn archive_refuse(&mut self, msg: String, cx: &mut Context<Self>) -> ArchiveOutcome {
        self.message(msg.clone(), cx);
        ArchiveOutcome::Refused(msg)
    }

    fn archive_fail(&mut self, msg: String, cx: &mut Context<Self>) -> ArchiveOutcome {
        self.message(msg.clone(), cx);
        ArchiveOutcome::Failed(msg)
    }

    /// `org::archive_subtree` (`org-archive-subtree`): safely append the subtree at point to
    /// `<file>_archive` first, then remove it from the active source buffer as one undo step.
    pub fn org_archive_subtree(&mut self, cx: &mut Context<Self>) -> Task<ArchiveOutcome> {
        let Some(ed) = self.editor().cloned() else {
            return Task::ready(self.archive_refuse("No file".into(), cx));
        };
        let Some(source_path) = ed.read(cx).path(cx).cloned() else {
            return Task::ready(self.archive_refuse("Buffer has no file".into(), cx));
        };
        if self.demo {
            return Task::ready(self.archive_refuse("A demo run never saves; nothing was archived".into(), cx));
        }
        let (src_ed, src_snap) = match self.archive_buffer_guard(&source_path, None, None, cx) {
            Ok(x) => x,
            Err(m) => return Task::ready(self.archive_refuse(m, cx)),
        };
        let (doc, point) = src_ed.read_with(cx, |e, cx| (e.document(cx).clone(), e.point()));
        let Some(heading_idx) = heading_index_at(&doc.outline, point) else {
            return Task::ready(self.archive_refuse(OpError::NotOnHeading.message().into(), cx));
        };
        let range = subtree_range(&doc.outline, heading_idx);
        let check_removal = Splice { from: range.start, to: range.end, insert: String::new() };
        if self.outside_narrowing(&source_path, std::slice::from_ref(&check_removal), cx) {
            return Task::ready(self.archive_refuse(ARCHIVE_OUTSIDE_NARROW.into(), cx));
        }
        let (archive_path, archive_name) = archive_target_path(&source_path);
        if let Err(m) = check_write_guard(&archive_path) {
            return Task::ready(self.archive_refuse(m, cx));
        }
        let rel_display = source_path
            .strip_prefix(&self.root)
            .ok()
            .map(sidebar_rows::rel_str)
            .unwrap_or_else(|| name_of(&source_path));
        let time_str = archive_time_str(ClockTime::from_stamp(&self.now()));
        let meta = match ArchiveMeta::from_heading(&doc, heading_idx, rel_display, time_str) {
            Ok(m) => m,
            Err(e) => return Task::ready(self.archive_refuse(e.message().into(), cx)),
        };

        if self.buffer_of(&archive_path, cx).is_some() {
            return self.archive_to_open_target(src_snap, heading_idx, meta, archive_path, archive_name, cx);
        }
        if self.pending.contains(&archive_path) {
            return Task::ready(self.archive_refuse(format!("{archive_name} is being opened; try again"), cx));
        }
        if self.door_writes.contains(&archive_path) {
            return Task::ready(self.archive_refuse(format!("{archive_name} is being saved; try again"), cx));
        }
        self.archive_to_closed_target(src_snap, heading_idx, meta, archive_path, archive_name, cx)
    }

    fn archive_to_closed_target(
        &mut self,
        src: OpenBufSnap,
        heading_idx: usize,
        meta: ArchiveMeta,
        archive_path: PathBuf,
        archive_name: String,
        cx: &mut Context<Self>,
    ) -> Task<ArchiveOutcome> {
        let sp = src.path.clone();
        let tp = archive_path.clone();
        let defaults = self.defaults();
        let read_job = cx.background_spawn(async move {
            let src_lock = org_store::emacs_lock(&sp);
            let tgt_lock = org_store::emacs_lock(&tp);
            let tgt_read = load_archive_target(&tp, &defaults);
            (src_lock, tgt_lock, tgt_read)
        });
        cx.spawn(async move |this, cx| {
            let gone = || ArchiveOutcome::Refused("window closed".into());
            let (src_lock, tgt_lock, tgt_read) = read_job.await;
            before_door(&archive_path);
            let planned = this.update(cx, |w, cx| {
                w.plan_archive_closed(&src, heading_idx, &meta, &archive_path, &archive_name, src_lock, tgt_lock, tgt_read, cx)
            });
            let (new_target_text, expect, remove_splices) = match planned {
                Ok(Ok(p)) => p,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let write_path = archive_path.clone();
            let write_job = cx.background_spawn(async move {
                org_store::save(&SaveRequest {
                    path: &write_path,
                    text: &new_target_text,
                    expect: &expect,
                    lossy: false,
                    ignore_lock: false,
                })
            });
            let res = write_job.await;
            this.update(cx, |w, cx| {
                w.door_end(&[&archive_path]);
                match res {
                    Ok(_) => {
                        log_write(&archive_path, Via::Door);
                        w.finish_archive_source_removal(&src, remove_splices, archive_path, &archive_name, cx)
                    }
                    Err(e) => {
                        let m = save_refusal_msg(&archive_name, &e);
                        if matches!(e, SaveError::Io(_)) {
                            w.archive_fail(m, cx)
                        } else {
                            w.archive_refuse(m, cx)
                        }
                    }
                }
            })
            .unwrap_or_else(|_| gone())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_archive_closed(
        &mut self,
        src: &OpenBufSnap,
        heading_idx: usize,
        meta: &ArchiveMeta,
        archive_path: &Path,
        archive_name: &str,
        src_lock: Option<EmacsLock>,
        tgt_lock: Option<EmacsLock>,
        tgt_read: TargetRead,
        cx: &mut Context<Self>,
    ) -> Result<(String, Expect, Vec<Splice>), ArchiveOutcome> {
        let source_name = name_of(&src.path);
        if src_lock.is_some() {
            return Err(self.archive_refuse(format!("{source_name} is being edited in Emacs; nothing was archived"), cx));
        }
        if tgt_lock.is_some() {
            return Err(self.archive_refuse(format!("{archive_name} is being edited in Emacs; nothing was archived"), cx));
        }
        let (src_ed, _) = match self.archive_buffer_guard(&src.path, Some(&src.buffer), Some(src.version), cx) {
            Ok(x) => x,
            Err(m) => return Err(self.archive_refuse(m, cx)),
        };
        let (tgt_doc, expect) = match tgt_read {
            TargetRead::Missing => (None, Expect::Absent),
            TargetRead::Loaded { loaded, .. } if loaded.lossy => {
                return Err(self.archive_refuse(format!("{archive_name} is not UTF-8 and is read-only; nothing was archived"), cx));
            }
            TargetRead::Loaded { loaded, doc } => (Some(doc), Expect::File(loaded.disk)),
            TargetRead::IoError(e) => {
                return Err(self.archive_fail(format!("Could not read {archive_name}: {e}; nothing was archived"), cx));
            }
        };
        let plan = {
            let doc = src_ed.read(cx).document(cx);
            match archive_subtree(doc, heading_idx, tgt_doc.as_ref(), meta) {
                Ok(p) => p,
                Err(e) => return Err(self.archive_refuse(e.message().into(), cx)),
            }
        };
        if self.outside_narrowing(&src.path, &plan.remove_from_source, cx) {
            return Err(self.archive_refuse(ARCHIVE_OUTSIDE_NARROW.into(), cx));
        }
        let new_target_text = match &tgt_doc {
            Some(t) => apply_splices(&t.text, &plan.append_to_target),
            None => plan.archived_text,
        };
        if let Some(m) = self.door_begin(&[archive_path], cx) {
            return Err(self.archive_refuse(m, cx));
        }
        Ok((new_target_text, expect, plan.remove_from_source))
    }

    fn archive_to_open_target(
        &mut self,
        src: OpenBufSnap,
        heading_idx: usize,
        meta: ArchiveMeta,
        archive_path: PathBuf,
        archive_name: String,
        cx: &mut Context<Self>,
    ) -> Task<ArchiveOutcome> {
        let (_, tgt) = match self.archive_buffer_guard(&archive_path, None, None, cx) {
            Ok(x) => x,
            Err(m) => return Task::ready(self.archive_refuse(m, cx)),
        };
        let (sp, tp, texp) = (src.path.clone(), tgt.path.clone(), tgt.expect.clone());
        let check_job = cx.background_spawn(async move {
            (org_store::emacs_lock(&sp), org_store::emacs_lock(&tp), org_store::verify(&tp, &texp))
        });
        cx.spawn(async move |this, cx| {
            let gone = || ArchiveOutcome::Refused("window closed".into());
            let (src_lock, tgt_lock, tgt_verify) = check_job.await;
            let step = this.update(cx, |w, cx| {
                w.apply_archive_open_target(&src, &tgt, heading_idx, &meta, &archive_name, src_lock, tgt_lock, tgt_verify, cx)
            });
            let (save_task, remove_splices) = match step {
                Ok(Ok(x)) => x,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let saved = save_task.await;
            this.update(cx, |w, cx| {
                if saved != SaveResult::Saved {
                    let sname = name_of(&src.path);
                    let m = format!(
                        "Could not save {archive_name}: {}; subtree kept in {sname}",
                        save_result_reason(&saved)
                    );
                    return w.archive_fail(m, cx);
                }
                log_write(&archive_path, Via::Buffer);
                w.finish_archive_source_removal(&src, remove_splices, archive_path, &archive_name, cx)
            })
            .unwrap_or_else(|_| gone())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_archive_open_target(
        &mut self,
        src: &OpenBufSnap,
        tgt: &OpenBufSnap,
        heading_idx: usize,
        meta: &ArchiveMeta,
        archive_name: &str,
        src_lock: Option<EmacsLock>,
        tgt_lock: Option<EmacsLock>,
        tgt_verify: std::io::Result<OnDisk>,
        cx: &mut Context<Self>,
    ) -> Result<(Task<SaveResult>, Vec<Splice>), ArchiveOutcome> {
        let source_name = name_of(&src.path);
        if src_lock.is_some() {
            return Err(self.archive_refuse(format!("{source_name} is being edited in Emacs; nothing was archived"), cx));
        }
        if tgt_lock.is_some() {
            return Err(self.archive_refuse(format!("{archive_name} is being edited in Emacs; nothing was archived"), cx));
        }
        match tgt_verify {
            Ok(OnDisk::Same) => {}
            Ok(_) => return Err(self.archive_refuse(format!("{archive_name} changed on disk; nothing was archived"), cx)),
            Err(e) => return Err(self.archive_fail(format!("Could not read {archive_name}: {e}; nothing was archived"), cx)),
        }
        let (src_ed, _) = match self.archive_buffer_guard(&src.path, Some(&src.buffer), Some(src.version), cx) {
            Ok(x) => x,
            Err(m) => return Err(self.archive_refuse(m, cx)),
        };
        let (tgt_ed, _) = match self.archive_buffer_guard(&tgt.path, Some(&tgt.buffer), Some(tgt.version), cx) {
            Ok(x) => x,
            Err(m) => return Err(self.archive_refuse(m, cx)),
        };
        let plan = {
            let sdoc = src_ed.read(cx).document(cx);
            let tdoc = tgt_ed.read(cx).document(cx);
            match archive_subtree(sdoc, heading_idx, Some(tdoc), meta) {
                Ok(p) => p,
                Err(e) => return Err(self.archive_refuse(e.message().into(), cx)),
            }
        };
        if self.outside_narrowing(&src.path, &plan.remove_from_source, cx) {
            return Err(self.archive_refuse(ARCHIVE_OUTSIDE_NARROW.into(), cx));
        }
        if self.outside_narrowing(&tgt.path, &plan.append_to_target, cx) {
            return Err(self.archive_refuse(format!("{archive_name} is narrowed; widen it first"), cx));
        }
        let tgt_point = tgt_ed.read(cx).point();
        let tgt_caret = map_offset(&plan.append_to_target, tgt_point);
        let applied = tgt_ed.update(cx, |e, cx| {
            e.apply_op(OpResult { splices: plan.append_to_target, caret: tgt_caret }, Vec::new(), cx)
        });
        if !applied {
            return Err(self.archive_refuse(format!("{archive_name} is read-only; nothing was archived"), cx));
        }
        let save_task = self.save_file(&tgt.path, Why::Refile, cx);
        Ok((save_task, plan.remove_from_source))
    }

    fn finish_archive_source_removal(
        &mut self,
        src: &OpenBufSnap,
        remove_splices: Vec<Splice>,
        archive_path: PathBuf,
        archive_name: &str,
        cx: &mut Context<Self>,
    ) -> ArchiveOutcome {
        let source_name = name_of(&src.path);
        let (src_ed, _) = match self.archive_buffer_guard(&src.path, Some(&src.buffer), Some(src.version), cx) {
            Ok(x) => x,
            Err(_) => {
                let m = format!("Archived to {archive_name}, but {source_name} changed; subtree kept in source");
                self.message(m.clone(), cx);
                return ArchiveOutcome::Failed(m);
            }
        };
        if self.outside_narrowing(&src.path, &remove_splices, cx) {
            let m = format!("Archived to {archive_name}, but {source_name} was narrowed; subtree kept in source");
            self.message(m.clone(), cx);
            return ArchiveOutcome::Failed(m);
        }
        let caret = map_offset(&remove_splices, src_ed.read(cx).point());
        let applied = src_ed.update(cx, |e, cx| {
            e.apply_op(OpResult { splices: remove_splices, caret }, Vec::new(), cx)
        });
        if !applied {
            let m = format!("Archived to {archive_name}, but could not update {source_name}");
            self.message(m.clone(), cx);
            return ArchiveOutcome::Failed(m);
        }
        self.refresh_from_buffer(&src.path, cx);
        self.sync_style_from_buffer(&src.path, &src_ed, cx);
        self.message(format!("Archived to {archive_name}"), cx);
        ArchiveOutcome::Archived(archive_path)
    }

    // ---- Clocking ----

    /// `org::clock_in` (`org-clock-in`): start a `CLOCK:` entry in `:LOGBOOK:` under the heading at
    /// point. If another heading in this buffer has an open clock, closes it first in the same undo step.
    pub fn org_clock_in(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor().cloned() else {
            self.message("No file", cx);
            return;
        };
        if !check_clock_writable(self, &ed, cx) {
            return;
        }
        let (doc, point, narrowed, path) = ed.read_with(cx, |e, cx| {
            (e.document(cx).clone(), e.point(), e.view().narrowed(), e.path(cx).cloned())
        });
        let Some(heading_idx) = heading_index_at(&doc.outline, point) else {
            self.message(OpError::NotOnHeading.message(), cx);
            return;
        };
        if let Some(ref range) = narrowed {
            let h = &doc.outline.headlines[heading_idx];
            if h.line_start < range.start || h.line_start >= range.end {
                self.message(OUTSIDE_NARROW, cx);
                return;
            }
        }
        let now = ClockTime::from_stamp(&self.now());
        let mut splices = Vec::new();
        if let Some(open) = find_open_clock(&doc) {
            if open.heading == heading_idx {
                self.message("Already clocked in on this heading", cx);
                return;
            }
            let out_splices = match clock_out(&doc, now) {
                Ok(s) => s,
                Err(e) => {
                    self.message(e.message(), cx);
                    return;
                }
            };
            if path.as_ref().is_some_and(|p| self.outside_narrowing(p, &out_splices, cx))
                || narrowed.as_ref().is_some_and(|r| out_splices.iter().any(|s| s.from < r.start || s.to > r.end))
            {
                self.message(CLOCK_OUTSIDE_NARROW, cx);
                return;
            }
            splices.extend(out_splices);
        }
        let in_splices = match clock_in(&doc, heading_idx, now, true) {
            Ok(s) => s,
            Err(e) => {
                self.message(e.message(), cx);
                return;
            }
        };
        if path.as_ref().is_some_and(|p| self.outside_narrowing(p, &in_splices, cx))
            || narrowed.as_ref().is_some_and(|r| in_splices.iter().any(|s| s.from < r.start || s.to > r.end))
        {
            self.message(OUTSIDE_NARROW, cx);
            return;
        }
        splices.extend(in_splices);
        splices.sort_by_key(|s| (s.from, s.to));
        let title = doc.text[doc.outline.headlines[heading_idx].title.clone()].trim().to_string();
        if let Err(m) = finish_clock_edit(self, &ed, splices, point, cx) {
            self.message(m, cx);
            return;
        }
        self.message(format!("Clocked in: {title}"), cx);
    }

    /// `org::clock_out` (`org-clock-out`): close the open `CLOCK:` entry in the active buffer.
    pub fn org_clock_out(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor().cloned() else {
            self.message("No file", cx);
            return;
        };
        if !check_clock_writable(self, &ed, cx) {
            return;
        }
        let (doc, point, narrowed, path) = ed.read_with(cx, |e, cx| {
            (e.document(cx).clone(), e.point(), e.view().narrowed(), e.path(cx).cloned())
        });
        let Some(open) = find_open_clock(&doc) else {
            self.message("No open clock in this file", cx);
            return;
        };
        let now = ClockTime::from_stamp(&self.now());
        let elapsed = now.minutes_since(open.start);
        let hours = elapsed / 60;
        let mins = elapsed % 60;
        let splices = match clock_out(&doc, now) {
            Ok(s) => s,
            Err(e) => {
                self.message(e.message(), cx);
                return;
            }
        };
        if path.as_ref().is_some_and(|p| self.outside_narrowing(p, &splices, cx))
            || narrowed.as_ref().is_some_and(|r| splices.iter().any(|s| s.from < r.start || s.to > r.end))
        {
            self.message(CLOCK_OUTSIDE_NARROW, cx);
            return;
        }
        if let Err(m) = finish_clock_edit(self, &ed, splices, point, cx) {
            self.message(m, cx);
            return;
        }
        self.message(format!("Clocked out ({hours}:{mins:02})"), cx);
    }

    /// `org::clock_cancel` (`org-clock-cancel`): remove the open `CLOCK:` entry (and empty `:LOGBOOK:`)
    /// in the active buffer.
    pub fn org_clock_cancel(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor().cloned() else {
            self.message("No file", cx);
            return;
        };
        if !check_clock_writable(self, &ed, cx) {
            return;
        }
        let (doc, point, narrowed, path) = ed.read_with(cx, |e, cx| {
            (e.document(cx).clone(), e.point(), e.view().narrowed(), e.path(cx).cloned())
        });
        if find_open_clock(&doc).is_none() {
            self.message("No open clock in this file", cx);
            return;
        }
        let splices = match clock_cancel(&doc) {
            Ok(s) => s,
            Err(e) => {
                self.message(e.message(), cx);
                return;
            }
        };
        if path.as_ref().is_some_and(|p| self.outside_narrowing(p, &splices, cx))
            || narrowed.as_ref().is_some_and(|r| splices.iter().any(|s| s.from < r.start || s.to > r.end))
        {
            self.message(CLOCK_OUTSIDE_NARROW, cx);
            return;
        }
        if let Err(m) = finish_clock_edit(self, &ed, splices, point, cx) {
            self.message(m, cx);
            return;
        }
        self.message("Clock cancelled", cx);
    }

    /// Footer indicator label when the active buffer has a running `CLOCK:` entry.
    pub fn active_clock_label(&self, cx: &App) -> Option<String> {
        let ed = self.editor()?;
        let doc = ed.read(cx).document(cx);
        let open = find_open_clock(doc)?;
        let raw_title = doc
            .outline
            .headlines
            .get(open.heading)
            .map(|h| doc.text[h.title.clone()].trim())
            .unwrap_or("");
        let title = truncate_clock_title(raw_title, MAX_CLOCK_TITLE_CHARS);
        Some(format!("Clock: {title} (since {:02}:{:02})", open.start.hour, open.start.minute))
    }
}
