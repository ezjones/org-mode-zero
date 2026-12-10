//! Acting on an agenda row (plan 7, Task 13a): jump to its heading, and change its TODO state.
//!
//! The heading acted on is the one the row's `HeadingRef` names: its `Basis` must still match (the buffer's
//! version, or the closed file's size and mtime), and `heading_matching` must find it by offset and outline path
//! in a document read or held in the same step; a title is never searched for. A closed file is loaded only after
//! every prompt (fast selection, note) is answered, once, and saved through the door with
//! `Expect::File(that load's disk)`. An open file changes only its buffer (one undo step, as `C-c C-t` does).
use crate::agenda_view::AgendaState;
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::outline_move::{before_door, log_write, mtime_of, name_of, Basis, HeadingRef, Via};
use crate::saving::Pause;
use crate::workspace::Workspace;
use gpui_kit::*;
use org_core::{log_plan, next_todo, set_todo, Document, LogWhat, TodoHow};
use org_index::{AgendaRow, RowKey};
use org_store::{Expect, SaveError, SaveRequest};
use std::cell::RefCell;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context as TaskContext, Poll, Waker};

/// What an agenda state change did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgendaOutcome {
    Changed,
    Refused(String),
    Failed(String),
}

const STALE: &str = "The outline changed; nothing was changed";
const NO_ROW: &str = "No agenda item here";

fn changed(name: &str) -> String {
    format!("{name} changed on disk; nothing was changed")
}
fn locked(name: &str) -> String {
    format!("{name} is being edited in Emacs; nothing was changed")
}
fn lossy(name: &str) -> String {
    format!("{name} is not UTF-8 and is read-only; nothing was changed")
}
fn paused(name: &str) -> String {
    format!("{name} has unresolved changes on disk; nothing was changed")
}
fn saving(name: &str) -> String {
    format!("{name} is being saved; try again")
}
fn opening(name: &str) -> String {
    format!("{name} is being opened; try again")
}

// ---- a one-shot answer for a task whose prompts need the window ----

struct Slot {
    value: Option<AgendaOutcome>,
    waker: Option<Waker>,
}

/// Completes the task; when every clone is dropped unanswered (a prompt was dismissed), the task is `Refused`.
struct SenderInner(Rc<RefCell<Slot>>);
type Sender = Rc<SenderInner>;

impl SenderInner {
    fn put(&self, v: AgendaOutcome) {
        let mut s = self.0.borrow_mut();
        if s.value.is_none() {
            s.value = Some(v);
        }
        if let Some(w) = s.waker.take() {
            w.wake();
        }
    }
}

impl Drop for SenderInner {
    fn drop(&mut self) {
        self.put(AgendaOutcome::Refused("Quit".into()));
    }
}

struct Receiver(Rc<RefCell<Slot>>);

impl Future for Receiver {
    type Output = AgendaOutcome;
    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<AgendaOutcome> {
        let mut s = self.0.borrow_mut();
        match s.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

fn channel() -> (Sender, Receiver) {
    let slot = Rc::new(RefCell::new(Slot { value: None, waker: None }));
    (Rc::new(SenderInner(slot.clone())), Receiver(slot))
}

// ---- jumping ----

/// The heading a jump lands on in `doc`: the one at `offset` with this outline path; else the one with an equal
/// outline path nearest to `offset`; else the heading around `offset`.
pub(crate) fn resolve_jump(doc: &Document, offset: usize, olpath: &[String]) -> Option<usize> {
    if let Some(i) = org_core::heading_matching(&doc.outline, &doc.text, offset, olpath) {
        return Some(i);
    }
    let near = (0..doc.outline.headlines.len())
        .filter(|&i| {
            let p = org_core::outline_path(&doc.outline, &doc.text, i);
            p.len() == olpath.len() && p.iter().zip(olpath).all(|(a, b)| *a == b.as_str())
        })
        .min_by_key(|&i| doc.outline.headlines[i].line_start.abs_diff(offset));
    near.or_else(|| org_core::heading_index_at(&doc.outline, offset))
}

/// What a closed file's state change reads once.
pub(crate) struct Read {
    pub(crate) loaded: org_store::Loaded,
    pub(crate) doc: Document,
    pub(crate) lock: Option<org_store::EmacsLock>,
}

pub(crate) fn read_file(path: &std::path::Path, defaults: &org_core::Defaults) -> Result<Read, String> {
    let loaded = org_store::load(path).map_err(|e| format!("Could not read {}: {e}; nothing was changed", name_of(path)))?;
    let doc = Document::parse(loaded.text.clone(), defaults);
    let lock = org_store::emacs_lock(path);
    Ok(Read { loaded, doc, lock })
}

/// A planned closed-file write.
struct Planned {
    text: String,
    expect: Expect,
    doc: Document,
    idx: usize,
    to: Option<String>,
    was_done: bool,
}

impl Workspace {
    /// The row of the agenda tab with this key.
    pub(crate) fn agenda_row(&self, key: &RowKey, cx: &App) -> Option<AgendaRow> {
        let s: AgendaState = self.agenda_state(cx)?;
        s.days.into_iter().flat_map(|d| d.rows).find(|r| r.key == *key)
    }

    fn agenda_selected_key(&mut self, cx: &mut Context<Self>) -> Option<RowKey> {
        let key = self.agenda_state(cx).and_then(|s| s.selected);
        if key.is_none() {
            self.message(NO_ROW, cx);
        }
        key
    }

    /// `Enter`: opens the row's file (or focuses its tab), unfolds to the heading and puts the caret on it. A jump
    /// reads only: when the heading is not where the index said, it lands on the nearest equal outline path.
    pub fn agenda_jump(&mut self, key: &RowKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.agenda_row(key, cx) else { return self.message(NO_ROW, cx) };
        self.open_heading_checked(&row.rel, row.offset, row.olpath.clone(), window, cx);
    }

    /// `Tab`: the same in the other pane, leaving the agenda where it is.
    pub fn agenda_jump_other(&mut self, key: &RowKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.agenda_row(key, cx) else { return self.message(NO_ROW, cx) };
        self.open_heading_checked_other(&row.rel, row.offset, row.olpath.clone(), window, cx);
    }

    pub(crate) fn agenda_jump_selected(&mut self, other: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.agenda_selected_key(cx) else { return };
        if other {
            self.agenda_jump_other(&key, window, cx)
        } else {
            self.agenda_jump(&key, window, cx)
        }
    }

    /// `t`: change the state of the selected row as `C-c C-t` does.
    pub(crate) fn agenda_todo_selected(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.agenda_selected_key(cx) else { return };
        self.agenda_todo(&key, TodoHow::Cycle { repeated: false }, cx).detach();
    }

    // ---- changing the state ----

    /// Changes the TODO state of the heading `key`'s row names, as `how` says (the same `set_todo`, logging
    /// settings, clock and repeater as `C-c C-t`). Prompts first (the fast selection, a note), then reads a
    /// closed file once, checks it against the row's basis and writes it through the door. Every refusal is echoed
    /// and nothing has been written.
    pub fn agenda_todo(&mut self, key: &RowKey, how: TodoHow, cx: &mut Context<Self>) -> Task<AgendaOutcome> {
        let (tx, rx) = channel();
        self.todo_start(key, how, tx, cx);
        cx.spawn(async move |_, _| rx.await)
    }

    fn todo_refuse(&mut self, tx: &Sender, m: String, cx: &mut Context<Self>) {
        self.message(m.clone(), cx);
        tx.put(AgendaOutcome::Refused(m));
    }

    fn todo_fail(&mut self, tx: &Sender, m: String, cx: &mut Context<Self>) {
        self.message(m.clone(), cx);
        tx.put(AgendaOutcome::Failed(m));
    }

    fn todo_start(&mut self, key: &RowKey, how: TodoHow, tx: Sender, cx: &mut Context<Self>) {
        let Some(row) = self.agenda_row(key, cx) else { return self.todo_refuse(&tx, NO_ROW.into(), cx) };
        // The row's offset only names its heading while the shown rows match the index: refuse while a newer
        // build is in flight, and when the heading the index has there is not the row's.
        let href = if self.agenda_pending(cx) { None } else { self.indexed_heading_ref(&row.rel, row.offset, cx) };
        let Some(href) = href.filter(|h| h.olpath == row.olpath) else {
            self.agenda_request(cx);
            return self.todo_refuse(&tx, STALE.into(), cx);
        };
        match self.find_tab_editor(&href.path, cx) {
            Some(ed) => self.todo_open(ed, href, how, tx, cx),
            None => self.todo_closed(href, how, tx, cx),
        }
    }

    /// An open file's checks, run before the prompts and again in the turn the change is applied: the file's
    /// state (pause, lock, saving, lossy, read-only), the buffer's version against the row's `Basis::Buffer`, and
    /// `heading_matching` on the live text. `Ok` is the live heading's index; every `Err` is echoed by the caller
    /// (a stale one also refreshes the index entry and the agenda).
    pub(crate) fn open_checks(&mut self, ed: &Entity<en_editor::OrgEditor>, href: &HeadingRef, cx: &mut Context<Self>) -> Result<usize, String> {
        let (full, name) = (href.path.clone(), name_of(&href.path));
        let Some(st) = self.files.get(&full) else { return Err(STALE.into()) };
        let refusal = match &st.pause {
            Some(Pause::Conflict(_)) => Some(paused(&name)),
            Some(Pause::Locked) => Some(locked(&name)),
            None if st.lock.is_some() => Some(locked(&name)),
            None if st.saving || st.moving => Some(saving(&name)),
            None if st.lossy => Some(lossy(&name)),
            None => None,
        };
        if let Some(m) = refusal {
            return Err(m);
        }
        let (version, ro) = {
            let e = ed.read(cx);
            (e.version(cx), e.read_only(cx))
        };
        if ro {
            return Err(format!("{name} is read-only; nothing was changed"));
        }
        let idx = (href.basis == Basis::Buffer(version)).then(|| {
            let e = ed.read(cx);
            let d = e.document(cx);
            org_core::heading_matching(&d.outline, &d.text, href.offset, &href.olpath)
        });
        let Some(idx) = idx.flatten() else {
            self.refresh_from_buffer(&full, cx);
            self.agenda_request(cx);
            return Err(STALE.into());
        };
        if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
            org_index::protect::check_not_protected(&full, &[])?;
        }
        Ok(idx)
    }

    /// An open file: its checks, the prompts, then `todo_apply_open` re-checks and applies in one turn.
    fn todo_open(&mut self, ed: Entity<en_editor::OrgEditor>, href: HeadingRef, how: TodoHow, tx: Sender, cx: &mut Context<Self>) {
        let idx = match self.open_checks(&ed, &href, cx) {
            Ok(i) => i,
            Err(m) => return self.todo_refuse(&tx, m, cx),
        };
        let doc = ed.read(cx).document(cx).clone();
        if matches!(how, TodoHow::Cycle { .. }) && doc.settings.has_fast_keys() {
            return self.later(cx, move |w, window, cx| w.todo_pick(doc, idx, href, tx, window, cx));
        }
        self.todo_note(doc, idx, href, how, tx, cx);
    }

    /// The open file's change: re-checks the version and the heading on the live text in this turn, applies
    /// `C-c C-t`'s op to the buffer (one undo step; nothing is written), then refreshes the index entry.
    fn todo_apply_open(&mut self, ed: Entity<en_editor::OrgEditor>, href: HeadingRef, how: TodoHow, note: Option<String>, tx: Sender, cx: &mut Context<Self>) {
        let idx = match self.open_checks(&ed, &href, cx) {
            Ok(i) => i,
            Err(m) => return self.todo_refuse(&tx, m, cx),
        };
        // The user is not looking at the file: refuse rather than drop what any view's narrowing excludes.
        // A change that cannot be computed is reported by `finish`.
        let doc = ed.read(cx).document(cx);
        let planned = next_todo(doc, idx, &how).ok().and_then(|to| set_todo(doc, idx, to.as_deref(), &how, &self.now(), note.as_deref()).ok());
        if planned.is_some_and(|r| self.outside_narrowing(&href.path, &r.splices, cx)) {
            let m = format!("{} is narrowed; widen it first; nothing was changed", name_of(&href.path));
            return self.todo_refuse(&tx, m, cx);
        }
        if !crate::todo_ui::finish(self, &ed, idx, how, note, cx) {
            let m = self.echo().map(|s| s.to_string()).unwrap_or_else(|| STALE.into());
            return tx.put(AgendaOutcome::Refused(m));
        }
        // State first: the index entry follows the buffer, and the agenda rebuilds from it.
        self.refresh_from_buffer(&href.path, cx);
        // The agenda tab is the active one, so the editor's own edit event does not reach the autosave timer.
        self.restart_idle_for(href.path.clone(), cx);
        tx.put(AgendaOutcome::Changed);
    }

    /// A closed file: read it only to know which prompts apply, ask them, then `todo_commit` reads it again.
    fn todo_closed(&mut self, href: HeadingRef, how: TodoHow, tx: Sender, cx: &mut Context<Self>) {
        let (full, name) = (href.path.clone(), name_of(&href.path));
        if self.pending.contains(&full) {
            return self.todo_refuse(&tx, opening(&name), cx);
        }
        if self.files.get(&full).is_some_and(|s| s.saving || s.moving) || self.door_writes.contains(&full) {
            return self.todo_refuse(&tx, saving(&name), cx);
        }
        let defaults = self.defaults();
        let job = cx.background_spawn(async move { read_file(&full, &defaults).map(|r| r.doc) });
        cx.spawn(async move |this, cx| {
            let peek = job.await;
            this.update(cx, |w, cx| w.todo_prompts(href, how, peek, tx, cx)).ok();
        })
        .detach();
    }

    fn todo_prompts(&mut self, href: HeadingRef, how: TodoHow, peek: Result<Document, String>, tx: Sender, cx: &mut Context<Self>) {
        let doc = match peek {
            Ok(d) => d,
            Err(m) => return self.todo_fail(&tx, m, cx),
        };
        let Some(idx) = org_core::heading_matching(&doc.outline, &doc.text, href.offset, &href.olpath) else {
            // The authoritative load decides (and refuses) below.
            return self.todo_commit(href, how, None, tx, cx);
        };
        if matches!(how, TodoHow::Cycle { .. }) && doc.settings.has_fast_keys() {
            return self.later(cx, move |w, window, cx| w.todo_pick(doc, idx, href, tx, window, cx));
        }
        self.todo_note(doc, idx, href, how, tx, cx);
    }

    /// The fast selection for a file that is not open: a minibuffer over its keywords.
    fn todo_pick(&mut self, doc: Document, idx: usize, href: HeadingRef, tx: Sender, window: &mut Window, cx: &mut Context<Self>) {
        let mut cands: Vec<Candidate> = Vec::new();
        for seq in &doc.settings.todo {
            for k in &seq.keywords {
                let annotation = k.key.map(|c| format!("[{c}]"));
                cands.push(Candidate { text: k.name.clone(), annotation, payload: Payload::None });
            }
        }
        cands.push(Candidate { text: "(none)".into(), annotation: Some("[SPC]".into()), payload: Payload::None });
        let sources = vec![Source { name: "keywords", narrow: None, candidates: cands }];
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            let text = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(t) => t,
            };
            let to = (text != "(none)").then_some(text);
            w.todo_note(doc.clone(), idx, href.clone(), TodoHow::To(to), tx.clone(), cx);
        });
        let req = Request::new("Todo state: ", "todo-state", sources, accept);
        self.completing_read(req, window, cx);
    }

    /// The note prompt when the log entry needs one (`C-g` applies the change without the entry), then the commit.
    fn todo_note(&mut self, doc: Document, idx: usize, href: HeadingRef, how: TodoHow, tx: Sender, cx: &mut Context<Self>) {
        let needs_note = next_todo(&doc, idx, &how)
            .map(|to| matches!(log_plan(&doc, idx, to.as_deref(), &how).entry, Some((_, LogWhat::Note))))
            .unwrap_or(false);
        if !needs_note {
            return self.todo_commit(href, how, None, tx, cx);
        }
        self.later(cx, move |w, window, cx| {
            let (h1, h2, how1, how2, tx1, tx2) = (href.clone(), href, how.clone(), how, tx.clone(), tx);
            let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
                let Accepted::Input(text) = a else { return };
                w.todo_commit(h1.clone(), how1.clone(), Some(text), tx1.clone(), cx);
            });
            let mut req = Request::new("Note: ", "todo-note", Vec::new(), accept);
            req.require_match = false;
            req.restore = Some(Rc::new(move |_, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
                w.todo_commit(h2.clone(), how2.clone(), None, tx2.clone(), cx);
            }));
            w.completing_read(req, window, cx);
        });
    }

    /// The one load of a closed file, its checks and splices on the main thread, the door write off it.
    fn todo_commit(&mut self, href: HeadingRef, how: TodoHow, note: Option<String>, tx: Sender, cx: &mut Context<Self>) {
        if matches!(href.basis, Basis::Buffer(_)) {
            if let Some(ed) = self.find_tab_editor(&href.path, cx) {
                return self.todo_apply_open(ed, href, how, note, tx, cx);
            }
        }
        let (path, defaults) = (href.path.clone(), self.defaults());
        let job = cx.background_spawn({
            let path = path.clone();
            async move { read_file(&path, &defaults) }
        });
        cx.spawn(async move |this, cx| {
            let read = job.await;
            let planned = this.update(cx, |w, cx| w.todo_plan(&href, &how, note.as_deref(), read, &tx, cx));
            let Ok(Some(plan)) = planned else { return };
            let Planned { text, expect, doc, idx, to, was_done } = plan;
            let (p, t) = (path.clone(), text.clone());
            let job = cx.background_spawn(async move {
                org_store::save(&SaveRequest { path: &p, text: &t, expect: &expect, lossy: false, ignore_lock: false })
            });
            let result = job.await;
            this.update(cx, |w, cx| w.todo_written(result, &path, text, &doc, idx, to, was_done, &how, &tx, cx)).ok();
        })
        .detach();
    }

    /// The checks (basis, lock, lossy, guard, the heading) and the splices, from the one load. `None`: finished.
    fn todo_plan(&mut self, href: &HeadingRef, how: &TodoHow, note: Option<&str>, read: Result<Read, String>, tx: &Sender, cx: &mut Context<Self>) -> Option<Planned> {
        let name = name_of(&href.path);
        let read = match read {
            Ok(r) => r,
            Err(m) => {
                self.todo_fail(tx, m, cx);
                return None;
            }
        };
        let d = &read.loaded.disk;
        let refuse = |w: &mut Workspace, m: String, cx: &mut Context<Self>| {
            w.todo_refuse(tx, m, cx);
            None
        };
        if read.lock.is_some() {
            return refuse(self, locked(&name), cx);
        }
        if read.loaded.lossy {
            return refuse(self, lossy(&name), cx);
        }
        // A mismatch refreshes the file's index entry from this load, so the agenda shows what is there.
        match &href.basis {
            Basis::Disk { len, mtime } if d.len == *len && mtime_of(d) == *mtime => {}
            other => {
                let disk = d.clone();
                self.entry_after_write(&href.path, read.loaded.text.as_str().into(), &disk, cx);
                let m = if matches!(other, Basis::Disk { .. }) { changed(&name) } else { STALE.into() };
                return refuse(self, m, cx);
            }
        }
        if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
            if let Err(m) = org_index::protect::check_not_protected(&href.path, &[]) {
                return refuse(self, m, cx);
            }
        }
        let doc = read.doc;
        let Some(idx) = org_core::heading_matching(&doc.outline, &doc.text, href.offset, &href.olpath) else {
            return refuse(self, STALE.into(), cx);
        };
        let to = match next_todo(&doc, idx, how) {
            Ok(to) => to,
            Err(e) => return refuse(self, e.text(), cx),
        };
        let now = self.now();
        let r = match set_todo(&doc, idx, to.as_deref(), how, &now, note) {
            Ok(r) => r,
            Err(e) => return refuse(self, e.text(), cx),
        };
        let was_done = doc.outline.headlines[idx].keyword.as_ref().is_some_and(|k| doc.settings.is_done(&doc.text[k.clone()]));
        let text = org_core::apply_splices(&doc.text, &r.splices);
        before_door(&href.path);
        if let Some(m) = self.door_begin(&[&href.path], cx) {
            return refuse(self, m, cx);
        }
        Some(Planned { text, expect: Expect::File(read.loaded.disk.clone()), doc, idx, to, was_done })
    }

    #[allow(clippy::too_many_arguments)]
    fn todo_written(
        &mut self,
        result: Result<org_store::Disk, SaveError>,
        path: &PathBuf,
        text: String,
        doc: &Document,
        idx: usize,
        to: Option<String>,
        was_done: bool,
        how: &TodoHow,
        tx: &Sender,
        cx: &mut Context<Self>,
    ) {
        self.door_end(&[path.as_path()]);
        let name = name_of(path);
        match result {
            Ok(disk) => {
                log_write(path, Via::Door);
                self.entry_after_write(path, text.as_str().into(), &disk, cx);
                let now = self.now();
                crate::todo_ui::echo_after(self, doc, idx, how, to.as_deref(), was_done, &now, cx);
                tx.put(AgendaOutcome::Changed);
            }
            Err(SaveError::Conflict(_)) => self.todo_refuse(tx, changed(&name), cx),
            Err(SaveError::Locked(_)) => self.todo_refuse(tx, locked(&name), cx),
            Err(SaveError::Lossy) => self.todo_refuse(tx, lossy(&name), cx),
            Err(SaveError::Protected(m)) => self.todo_refuse(tx, m, cx),
            Err(SaveError::Io(e)) => self.todo_fail(tx, format!("Could not save {name}: {e}; nothing was changed"), cx),
        }
    }
}
