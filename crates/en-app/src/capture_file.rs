//! The filing engine (plan 7, Task 10a): a capture into a closed or a new file, through the one door.
//!
//! Closed target: the file is loaded once (off the UI thread), the insert is computed from that load, and
//! `org_store::save` writes it with `Expect::File(that load's disk)`; a missing `Head` file uses
//! `Expect::Absent`. Every refusal leaves the panel open with its text. A target open in a tab is Task 10b: it
//! is refused here, never written through the door. Nothing here writes a file except `org_store::save`.
use crate::capture::{place_of, CapturePhase, FilingTarget};
use crate::outline_move::{before_door, log_write, mtime_of, name_of, Basis, DestRef, Via};
use crate::saving::{Pause, SaveResult, Why};
use crate::sidebar_rows;
use crate::workspace::Workspace;
use en_editor::MotionEvent;
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::{Document, Place};
use org_store::{EmacsLock, Expect, Loaded, SaveError, SaveRequest};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::capture::TargetSpec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOutcome {
    Filed { rel: PathBuf, saved: bool },
    Refused(String),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTarget {
    Template(TargetSpec),
    /// Task 11b: `C-c C-w` from the panel.
    Refile(DestRef),
}

thread_local! {
    static DURING: RefCell<Option<Rc<dyn Fn(&Path)>>> = const { RefCell::new(None) };
}

/// Test hook: called after the last check, right before the door write is dispatched (outside any update).
pub fn set_during_door_write(f: Rc<dyn Fn(&Path)>) {
    DURING.with(|h| *h.borrow_mut() = Some(f));
}

fn during_door(path: &Path) {
    let hook = DURING.with(|h| h.borrow().clone());
    if let Some(f) = hook {
        f(path);
    }
}

/// What the background read found.
enum Read {
    Refused(String),
    Failed(String),
    Missing { lock: Option<EmacsLock> },
    Loaded { loaded: Loaded, doc: Document, lock: Option<EmacsLock> },
}

/// A path under the root, spelled as a plain relative name: no `..`, no absolute part, no dot component, and a
/// name the index would show.
fn clean_rel(s: &str) -> Option<PathBuf> {
    let p = Path::new(s);
    let ok = !s.is_empty() && p.components().all(|c| matches!(c, std::path::Component::Normal(_)));
    (ok && org_index::is_indexed_path(p)).then(|| p.to_path_buf())
}

fn outside(name: &str) -> String {
    format!("{name} is not a file in the org folder; nothing was captured")
}

fn read_target(root: &Path, rel: &Path, full: &Path, head: bool, defaults: &org_core::Defaults) -> Read {
    let name = name_of(full);
    if head && !full.exists() {
        if let Some(parent) = full.parent().filter(|p| *p != root) {
            let folder = sidebar_rows::rel_str(rel.parent().unwrap_or(Path::new("")));
            if !parent.is_dir() {
                return Read::Refused(format!("{folder}/ does not exist; nothing was captured"));
            }
            let inside = match (std::fs::canonicalize(parent), std::fs::canonicalize(root)) {
                (Ok(p), Ok(r)) => p.starts_with(r),
                _ => false,
            };
            if !inside {
                return Read::Refused(outside(&name));
            }
        }
    }
    let lock = org_store::emacs_lock(full);
    match org_store::load(full) {
        Ok(loaded) => {
            let doc = Document::parse(loaded.text.clone(), defaults);
            Read::Loaded { loaded, doc, lock }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Read::Missing { lock },
        Err(e) => Read::Failed(format!("Could not read {name}: {e}; nothing was captured")),
    }
}

/// Where the entry went, from the text after the insert: the heading it sits under (offset, outline path).
fn landed_under(doc: &Document, entry_at: usize) -> Option<(usize, Vec<String>, String)> {
    let hs = &doc.outline.headlines;
    let mut i = org_core::heading_index_at(&doc.outline, entry_at)?;
    if hs[i].line_start == entry_at {
        i = hs[i].parent?; // the entry is itself a heading: it went under its parent
    }
    let title = |k: usize| doc.text[hs[k].title.clone()].trim().to_string();
    let mut path = vec![title(i)];
    let mut k = i;
    while let Some(p) = hs[k].parent {
        path.insert(0, title(p));
        k = p;
    }
    Some((hs[i].line_start, path, title(i)))
}

struct Written {
    before: Option<String>,
    entry_at: usize,
    result: Result<org_store::Disk, SaveError>,
    text: String,
    under: Option<(usize, Vec<String>, String)>,
}

impl Workspace {
    /// Files `text` (the panel's text, LF-only) into `target`. Sets `Filing`, then `Filed` or `Refused`; the
    /// panel closes only on `Filed`.
    pub fn capture_file(&mut self, text: String, place: Place, target: FileTarget, cx: &mut Context<Self>) -> Task<FileOutcome> {
        let (spec, refile) = match target {
            FileTarget::Template(s) => (Some(s), None),
            FileTarget::Refile(d) => (None, Some(d)),
        };
        // The file name (a `Head` pattern is expanded now, nothing is evaluated).
        let ctx = org_core::Ctx {
            now: self.now(),
            initial: String::new(),
            annotation: String::new(),
            clipboard: String::new(),
            file_name: String::new(),
            file_path: String::new(),
            user: String::new(),
            answers: Vec::new(),
            new_id: crate::capture::new_id(&self.now()),
        };
        let (name_text, head, is_head) = match (&spec, &refile) {
            (Some(TargetSpec::File { file } | TargetSpec::Datetree { file } | TargetSpec::Headline { file, .. } | TargetSpec::Olp { file, .. }), _) => {
                (file.clone(), String::new(), false)
            }
            (Some(TargetSpec::Head { pattern, head }), _) => (org_core::expand_head(pattern, &ctx), org_core::expand_head(head, &ctx), true),
            (None, Some(d)) => match d.path().strip_prefix(&self.root) {
                Ok(r) => (r.to_string_lossy().into_owned(), String::new(), false),
                Err(_) => (String::new(), String::new(), false),
            },
            (None, None) => (String::new(), String::new(), false),
        };
        let olpath = match (&spec, &refile) {
            (Some(TargetSpec::Headline { headline, .. }), _) => vec![headline.clone()],
            (Some(TargetSpec::Olp { path, .. }), _) => path.clone(),
            (None, Some(DestRef::Into(h) | DestRef::Before(h) | DestRef::After(h))) => h.olpath.clone(),
            _ => Vec::new(),
        };
        let Some(rel) = clean_rel(&name_text) else {
            return Task::ready(self.capture_refuse(outside(&name_text), cx));
        };
        let full = self.root.join(&rel);
        let name = name_of(&full);
        self.capture.phase = CapturePhase::Filing { target: FilingTarget { rel: rel.clone(), olpath, sidebar_key: sidebar_rows::file_key(&rel) } };
        self.draft_filing(&rel, cx);
        self.capture_set_read_only(true, cx);
        cx.notify();
        if let Some(buffer) = self.buffer_of(&full, cx) {
            // An open file changes only its buffer and reaches disk through `save_file`, never the door.
            return self.capture_into_buffer(buffer.downgrade(), text, place, refile, rel, full, cx);
        }
        if self.pending.contains(&full) {
            return Task::ready(self.capture_refuse(format!("{name} is being opened; try again"), cx));
        }
        let (root, defaults) = (self.root.clone(), self.defaults());
        let job = cx.background_spawn({
            let (rel, full, defaults) = (rel.clone(), full.clone(), defaults.clone());
            async move { read_target(&root, &rel, &full, is_head, &defaults) }
        });
        cx.spawn(async move |this, cx| {
            let read = job.await;
            let gone = || FileOutcome::Refused("window closed".into());
            let planned = this.update(cx, |w, cx| w.capture_plan(read, spec.as_ref(), refile.as_ref(), &place, &text, &head, &rel, &full, cx));
            let plan = match planned {
                Ok(Ok(p)) => p,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            // Between the load and the write (the test seam runs here, outside any update), a tab may have opened.
            before_door(&full);
            let opened = this.update(cx, |w, cx| {
                w.door_begin(&[&full], cx).map(|m| w.capture_refuse(m, cx))
            });
            match opened {
                Ok(Some(o)) => return o,
                Ok(None) => {}
                Err(_) => return gone(),
            }
            let (path, text, expect, entry_at, defaults, before) = (full.clone(), plan.text, plan.expect, plan.entry_at, defaults, plan.before);
            // A tab that opens now (after the last check) reads before the write lands, so it holds the old bytes
            // and its own `FileState.expect` makes its next save a conflict; the captured entry is never overwritten.
            // The expected bytes' hash goes into the quick draft before the write is dispatched.
            let planned = org_store::hash(text.as_bytes());
            if this.update(cx, |w, _| w.quick_draft_filed(&planned)).is_err() {
                return gone();
            }
            during_door(&full);
            let job = cx.background_spawn(async move {
                let result = org_store::save(&SaveRequest { path: &path, text: &text, expect: &expect, lossy: false, ignore_lock: false });
                let under = if result.is_ok() { landed_under(&Document::parse(text.clone(), &defaults), entry_at) } else { None };
                Written { before, entry_at, result, text, under }
            });
            let w = job.await;
            this.update(cx, |w2, cx| w2.capture_written(w, &rel, &full, cx)).unwrap_or_else(|_| gone())
        })
    }

    /// The panel editor takes no typing while `Filing`, so the filed text is exactly the panel text.
    fn capture_set_read_only(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(ed) = self.capture.editor.clone() {
            ed.update(cx, |e, cx| e.set_read_only(on, cx));
        }
    }

    /// Phase `Refused`, the echo, and the outcome; the panel stays open with its text.
    fn capture_refuse(&mut self, m: String, cx: &mut Context<Self>) -> FileOutcome {
        self.capture_set_read_only(false, cx);
        self.capture.phase = CapturePhase::Refused(m.clone());
        self.draft_refused(cx);
        self.message(m.clone(), cx);
        FileOutcome::Refused(m)
    }

    /// The main-thread checks and the insert, from the one load. `Err` is the finished outcome.
    #[allow(clippy::too_many_arguments)]
    fn capture_plan(
        &mut self,
        read: Read,
        spec: Option<&TargetSpec>,
        refile: Option<&DestRef>,
        place: &Place,
        text: &str,
        head: &str,
        rel: &Path,
        full: &Path,
        cx: &mut Context<Self>,
    ) -> Result<Planned, FileOutcome> {
        let name = name_of(full);
        let nothing = |m: String| format!("{m}; nothing was captured");
        let mut before = None;
        let (new_text, expect, entry_at) = match read {
            Read::Refused(m) => return Err(self.capture_refuse(m, cx)),
            Read::Failed(m) => {
                self.capture_set_read_only(false, cx);
                self.capture.phase = CapturePhase::Refused(m.clone());
                self.draft_refused(cx);
                self.message(m.clone(), cx);
                return Err(FileOutcome::Failed(m));
            }
            Read::Missing { lock } => {
                if lock.is_some() {
                    return Err(self.capture_refuse(nothing(format!("{name} is being edited in Emacs")), cx));
                }
                if !matches!(spec, Some(TargetSpec::Head { .. })) {
                    return Err(self.capture_refuse(nothing(format!("{name} does not exist")), cx));
                }
                let t = org_core::new_file_text(head, text, "\n");
                let at = t.len() - text_len_lf(text, &t);
                (t, Expect::Absent, at)
            }
            Read::Loaded { loaded, doc, lock } => {
                if lock.is_some() {
                    return Err(self.capture_refuse(nothing(format!("{name} is being edited in Emacs")), cx));
                }
                if loaded.lossy {
                    return Err(self.capture_refuse(nothing(format!("{name} is not UTF-8 and is read-only")), cx));
                }
                let now = self.now();
                let today = org_core::Date { year: now.year, month: now.month, day: now.day };
                let refiled;
                let place = match refile {
                    Some(d) => {
                        let d_ = match d.basis() {
                            Basis::Disk { len, mtime } if loaded.disk.len == *len && mtime_of(&loaded.disk) == *mtime => None,
                            Basis::Disk { .. } => Some(format!("{name} changed on disk")),
                            Basis::Buffer(_) => Some("The outline changed".to_string()),
                        };
                        if let Some(m) = d_ {
                            return Err(self.capture_refuse(nothing(m), cx));
                        }
                        match refile_place(&doc, d, place) {
                            Some(p) => {
                                refiled = p;
                                &refiled
                            }
                            None => return Err(self.capture_refuse(nothing("The outline changed".into()), cx)),
                        }
                    }
                    None => place,
                };
                let r = match org_core::capture_place(&doc, place, text, today) {
                    Ok(r) => r,
                    Err(e) => return Err(self.capture_refuse(nothing(capture_error_message(&name, e)), cx)),
                };
                before = Some(loaded.text.clone());
                (org_core::apply_splices(&loaded.text, &r.splices), Expect::File(loaded.disk.clone()), r.caret)
            }
        };
        let _ = (rel, spec);
        Ok(Planned { before, text: new_text, expect, entry_at })
    }

    /// The door write landed (or refused).
    fn capture_written(&mut self, w: Written, rel: &Path, full: &Path, cx: &mut Context<Self>) -> FileOutcome {
        let name = name_of(full);
        self.door_end(&[full]);
        if crate::capture_draft::crash_before_written() {
            // The process "died" here: only the window plumbing carries on so the test can reopen.
            self.capture.phase = CapturePhase::Closed;
            return FileOutcome::Filed { rel: rel.to_path_buf(), saved: true };
        }
        let disk = match w.result {
            Ok(d) => d,
            Err(e) => {
                let m = match &e {
                    SaveError::Conflict(_) => format!("{name} changed on disk; nothing was captured"),
                    SaveError::Locked(_) => format!("{name} is being edited in Emacs; nothing was captured"),
                    SaveError::Lossy => format!("{name} is not UTF-8 and is read-only; nothing was captured"),
                    SaveError::Protected(m) => m.clone(),
                    SaveError::Io(e) => format!("Could not save {name}: {e}; nothing was captured"),
                };
                self.capture_set_read_only(false, cx);
                self.capture.phase = CapturePhase::Refused(m.clone());
                self.draft_refused(cx);
                self.message(m.clone(), cx);
                return if matches!(e, SaveError::Io(_)) { FileOutcome::Failed(m) } else { FileOutcome::Refused(m) };
            }
        };
        log_write(full, Via::Door);
        self.entry_after_write(full, w.text.as_str().into(), &disk, cx);
        let entry_at = w.entry_at;
        self.quick_note_door(full, w.before, &disk);
        self.capture_filed(rel, full, w.under, entry_at, None, cx)
    }

    /// The filing is confirmed (on disk, or in the buffer for a dirty target): the state, the echo, the event.
    /// `unsaved` is why an open target is not on disk.
    fn capture_filed(
        &mut self,
        rel: &Path,
        full: &Path,
        under: Option<(usize, Vec<String>, String)>,
        entry_at: usize,
        unsaved: Option<String>,
        cx: &mut Context<Self>,
    ) -> FileOutcome {
        let name = name_of(full);
        let jump = self.capture.template.as_ref().is_some_and(|t| t.jump_to_captured);
        let (olpath, heading_offset, under) = match under {
            Some((off, path, title)) => (path, Some(off), Some(title)),
            None => (Vec::new(), None, None),
        };
        let mut sidebar_key = sidebar_rows::file_key(rel);
        if let Some(off) = heading_offset {
            let k = sidebar_rows::heading_key(rel, off);
            if self.rows.iter().any(|r| r.key == k) {
                sidebar_key = k;
            }
        }
        *self.capture.filed.entry(rel.to_path_buf()).or_insert(0) += 1;
        self.quick_note_entry(full, entry_at);
        self.draft_filed();
        self.capture.editor = None;
        self.capture.template = None;
        self.capture.sub = None;
        self.capture.answers.clear();
        self.capture.phase = CapturePhase::Filed { target: FilingTarget { rel: rel.to_path_buf(), olpath, sidebar_key } };
        self.message(
            match (&unsaved, under) {
                (Some(why), _) => format!("Captured to {name} (unsaved: {why})"),
                (None, Some(h)) => format!("Captured to {name} under {h}"),
                (None, None) => format!("Captured to {name}"),
            },
            cx,
        );
        let target = full.to_path_buf();
        self.later(cx, move |w, window, cx| {
            if jump {
                w.open_at(&target, crate::workspace::JumpTo::Point(entry_at), window, cx);
            } else {
                match w.editor().cloned() {
                    Some(ed) => {
                        let h = ed.read(cx).focus_handle().clone();
                        h.focus(window, cx);
                    }
                    None => w.focus.focus(window, cx),
                }
            }
        });
        cx.emit(MotionEvent::CaptureFiled { file: full.to_path_buf(), heading_offset });
        FileOutcome::Filed { rel: rel.to_path_buf(), saved: unsaved.is_none() }
    }

    /// `capture::finalize`: the panel's text goes to the template's target.
    pub(crate) fn capture_file_from_panel(&mut self, cx: &mut Context<Self>) {
        let (Some(ed), Some(tpl)) = (self.capture.editor.clone(), self.capture.template.clone()) else { return };
        let text = en_editor::normalize_newlines(ed.read(cx).text(cx), "\n");
        let place = place_of(&tpl);
        self.capture_file(text, place, FileTarget::Template(tpl.target.clone()), cx).detach();
    }
}

struct Planned {
    /// The file's text before the insert (`None` for a new file).
    before: Option<String>,
    text: String,
    expect: Expect,
    entry_at: usize,
}

/// The tail of a new file's text that is the entry: `new_file_text` ends with the entry (plus a newline).
fn text_len_lf(entry: &str, whole: &str) -> usize {
    let e = entry.replace("\r\n", "\n");
    let e = if e.ends_with('\n') { e } else { format!("{e}\n") };
    debug_assert!(whole.ends_with(&e));
    e.len()
}

/// `place` aimed at the heading `d` names in `doc`: the one `heading_matching` finds by offset and outline path
/// (never by title alone), or the file's end for a file top. `None` when the heading is gone.
fn refile_place(doc: &Document, d: &DestRef, place: &Place) -> Option<Place> {
    let target = match d {
        DestRef::Into(h) => org_core::Target::HeadingAt(org_core::heading_matching(&doc.outline, &doc.text, h.offset, &h.olpath)?),
        DestRef::FileTop { .. } => org_core::Target::File,
        _ => return None,
    };
    Some(Place { target, ..place.clone() })
}

fn capture_error_message(name: &str, e: org_core::CaptureError) -> String {
    match e {
        org_core::CaptureError::NoSuchHeading(h) => format!("{name} has no heading \"{h}\""),
        org_core::CaptureError::NotUnderHeading => format!("{name} has no heading to capture under"),
        org_core::CaptureError::FolderMissing(f) => format!("{f}/ does not exist"),
        org_core::CaptureError::Unsupported(u) => format!("Not supported: {u}"),
    }
}

/// What the main-thread apply into a buffer found.
struct Applied {
    dirty: bool,
    entry_at: usize,
    under: Option<(usize, Vec<String>, String)>,
}

impl Workspace {
    /// A target open in a tab (Task 10b). The sync half of the preflight now; the Emacs lock off the UI thread;
    /// then, in one main-thread turn, the same checks again, the insert from the LIVE document as one undo step,
    /// and `save_file` only when the buffer was clean. A dirty buffer is never saved.
    fn capture_into_buffer(
        &mut self,
        buffer: WeakEntity<en_editor::Buffer>,
        text: String,
        place: Place,
        refile: Option<DestRef>,
        rel: PathBuf,
        full: PathBuf,
        cx: &mut Context<Self>,
    ) -> Task<FileOutcome> {
        let name = name_of(&full);
        let version = match self.capture_buffer_pre(&full, &buffer, None, cx) {
            Ok((_, v)) => v,
            Err(m) => return Task::ready(self.capture_refuse(m, cx)),
        };
        let lock_path = full.clone();
        let job = cx.background_spawn(async move { org_store::emacs_lock(&lock_path) });
        cx.spawn(async move |this, cx| {
            let gone = || FileOutcome::Refused("window closed".into());
            let lock = job.await;
            // The test seam: the buffer may change here, outside any update.
            before_door(&full);
            let applied = this.update(cx, |w, cx| {
                if lock.is_some() {
                    return Err(w.capture_refuse(format!("{name} is being edited in Emacs; nothing was captured"), cx));
                }
                let ed = match w.capture_buffer_pre(&full, &buffer, Some(version), cx) {
                    Ok((ed, _)) => ed,
                    Err(m) => return Err(w.capture_refuse(m, cx)),
                };
                w.capture_apply_buffer(&ed, &place, refile.as_ref(), &text, &full, cx)
            });
            let (applied, saving) = match applied {
                Ok(Ok(a)) => a,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let unsaved = match saving {
                None => Some("the file has other changes".to_string()),
                Some(task) => match task.await {
                    SaveResult::Saved => None,
                    SaveResult::Clean => Some("nothing was written".to_string()),
                    SaveResult::Paused => Some("the file has a pause".to_string()),
                    SaveResult::Refused(m) | SaveResult::Failed(m) => Some(m),
                },
            };
            this.update(cx, |w, cx| {
                if unsaved.is_none() {
                    log_write(&full, Via::Buffer);
                }
                w.capture_filed(&rel, &full, applied.under, applied.entry_at, unsaved, cx)
            })
            .unwrap_or_else(|_| gone())
        })
    }

    /// The checks on an open target that must hold both at the preflight and in the turn the insert is applied:
    /// still the same open buffer, no pause, not saving or moving, not lossy, writable, and (the second time) the
    /// buffer's version is the preflight's. Returns the view to apply through (this turn only) and the version.
    fn capture_buffer_pre(
        &mut self,
        full: &Path,
        buffer: &WeakEntity<en_editor::Buffer>,
        version: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Result<(Entity<OrgEditor>, u64), String> {
        let name = name_of(full);
        let nothing = |m: String| format!("{m}; nothing was captured");
        let Some(ed) = self.view_of_buffer(full, buffer, cx) else { return Err(nothing(format!("{name} changed on disk"))) };
        let Some(st) = self.files.get(full) else { return Err(nothing(format!("{name} changed on disk"))) };
        match &st.pause {
            Some(Pause::Conflict(_)) => return Err(nothing(format!("{name} has unresolved changes on disk"))),
            Some(Pause::Locked) => return Err(nothing(format!("{name} is being edited in Emacs"))),
            None => {}
        }
        if st.saving || st.moving {
            return Err(format!("{name} is being saved; try again"));
        }
        if st.lossy {
            return Err(nothing(format!("{name} is not UTF-8 and is read-only")));
        }
        let (now, ro) = {
            let e = ed.read(cx);
            (e.version(cx), e.read_only(cx))
        };
        if ro {
            return Err(nothing(format!("{name} is read-only")));
        }
        if version.is_some_and(|v| v != now) {
            return Err(nothing(format!("{name} changed on disk")));
        }
        if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
            org_index::protect::check_not_protected(full, &[])?;
        }
        Ok((ed, now))
    }

    /// In one turn: recompute the placement from the live document, apply it as one undo step (the entry
    /// arrives folded), and start the save when the buffer was clean. `Err` is the finished refusal.
    #[allow(clippy::type_complexity)]
    fn capture_apply_buffer(
        &mut self,
        ed: &Entity<OrgEditor>,
        place: &Place,
        refile: Option<&DestRef>,
        text: &str,
        full: &Path,
        cx: &mut Context<Self>,
    ) -> Result<(Applied, Option<Task<SaveResult>>), FileOutcome> {
        let name = name_of(full);
        let now = self.now();
        let today = org_core::Date { year: now.year, month: now.month, day: now.day };
        // The checks read every view, so they come before the update of one.
        let planned = (|| {
            let e = ed.read(cx);
            let dirty = e.is_dirty(cx);
            let doc = e.document(cx);
            let refiled;
            let place = match refile {
                Some(d) => {
                    if !matches!(d.basis(), Basis::Buffer(v) if *v == e.version(cx)) {
                        return Err("The outline changed".to_string());
                    }
                    refiled = refile_place(doc, d, place).ok_or_else(|| "The outline changed".to_string())?;
                    &refiled
                }
                None => place,
            };
            let r = org_core::capture_place(doc, place, text, today).map_err(|err| capture_error_message(&name, err))?;
            if self.outside_narrowing(full, &r.splices, cx) {
                return Err(format!("{name} is narrowed; widen it first"));
            }
            Ok((r, dirty, place.kind))
        })();
        let result: Result<Applied, String> = planned.and_then(|(r, dirty, kind)| {
            ed.update(cx, |e, cx| {
                let doc = e.document(cx);
                let entry_at = r.caret;
                let at = r.splices.first().map_or(0, |s| s.from);
                let (before, k) = (doc.outline.headlines.len(), doc.outline.headlines.iter().filter(|h| h.line_start < at).count());
                if !e.apply_op(r, Vec::new(), cx) {
                    return Err(format!("{name} is read-only"));
                }
                let n = e.document(cx).outline.headlines.len().saturating_sub(before);
                if n > 0 && kind == org_core::EntryKind::Entry {
                    // Headings the capture created above the entry (a datetree's dates) stay open.
                    let own = e.document(cx).outline.headlines.iter().filter(|h| h.line_start < entry_at).count();
                    if own < k + n {
                        e.fold_arrived(own..k + n, cx);
                    }
                }
                let under = landed_under(e.document(cx), entry_at);
                Ok(Applied { dirty, entry_at, under })
            })
        });
        match result {
            Err(m) => Err(self.capture_refuse(format!("{m}; nothing was captured"), cx)),
            Ok(a) => {
                if !a.dirty {
                    // The bytes the save will write, recorded before it starts.
                    let h = org_store::hash(ed.read(cx).text(cx).to_string().as_bytes());
                    self.quick_draft_filed(&h);
                }
                let task = (!a.dirty).then(|| self.save_file(full, Why::Capture, cx));
                Ok((a, task))
            }
        }
    }
}
