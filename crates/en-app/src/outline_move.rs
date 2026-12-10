//! The move engine: heading references with a basis, preflight, same-file and closed-file moves (plan 5, Task 12a-1).
//!
//! Every disk read and door write runs on the background executor; the checks, the splices and the echoes run
//! on the main thread. A closed file is loaded once and saved with `Expect::File(that load's disk)`; an open
//! file changes only its buffer. One open side is Task 12a-2; both open is Task 12a-3.
use crate::saving::{Pause, SaveResult, Why};
use crate::workspace::Workspace;
use gpui_kit::*;
use org_core::{Dest, Document};
use org_store::{EmacsLock, Expect, SaveError, SaveRequest};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// What a reference was taken from: a buffer's version, or a closed file's disk state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Basis {
    Buffer(u64),
    Disk { len: u64, mtime: (u64, u32) },
}

/// A heading as the user pointed at it. `path` is absolute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingRef {
    pub path: PathBuf,
    pub offset: usize,
    pub olpath: Vec<String>,
    pub basis: Basis,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestRef {
    Before(HeadingRef),
    After(HeadingRef),
    Into(HeadingRef),
    FileTop { path: PathBuf, basis: Basis },
}

impl DestRef {
    pub fn path(&self) -> &Path {
        match self {
            DestRef::Before(h) | DestRef::After(h) | DestRef::Into(h) => &h.path,
            DestRef::FileTop { path, .. } => path,
        }
    }

    pub fn basis(&self) -> &Basis {
        match self {
            DestRef::Before(h) | DestRef::After(h) | DestRef::Into(h) => &h.basis,
            DestRef::FileTop { basis, .. } => basis,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveOutcome {
    Moved,
    Unchanged,
    Refused(String),
    Duplicated(String),
}

/// How a write the engine caused reached disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Door,
    Buffer,
}

thread_local! {
    static BEFORE_DOOR: RefCell<Option<Rc<dyn Fn(&Path)>>> = const { RefCell::new(None) };
    static AFTER_TARGET: RefCell<Option<Rc<dyn Fn(&Path)>>> = const { RefCell::new(None) };
    static LOG: RefCell<Vec<(PathBuf, Via)>> = const { RefCell::new(Vec::new()) };
}

/// Test hook: called between a door side's load and its `save`.
pub fn set_before_door_write(f: Rc<dyn Fn(&Path)>) {
    BEFORE_DOOR.with(|h| *h.borrow_mut() = Some(f));
}

/// Test hook: every write the engine caused on this thread, in order.
pub fn write_log() -> Vec<(PathBuf, Via)> {
    LOG.with(|l| l.borrow().clone())
}

/// Test hook: called right after the target's save was dispatched, before it is awaited (both-open moves).
pub fn set_after_target_applied(f: Rc<dyn Fn(&Path)>) {
    AFTER_TARGET.with(|h| *h.borrow_mut() = Some(f));
}

fn after_target(path: &Path) {
    let hook = AFTER_TARGET.with(|h| h.borrow().clone());
    if let Some(f) = hook {
        f(path);
    }
}

pub(crate) fn log_write(path: &Path, via: Via) {
    LOG.with(|l| l.borrow_mut().push((path.to_path_buf(), via)));
}

pub(crate) fn before_door(path: &Path) {
    let hook = BEFORE_DOOR.with(|h| h.borrow().clone());
    if let Some(f) = hook {
        f(path);
    }
}

const STALE: &str = "The outline changed; nothing was moved";

pub(crate) fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub(crate) fn mtime_of(d: &org_store::Disk) -> (u64, u32) {
    d.mtime.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()))
}

fn changed(name: &str) -> String {
    format!("{name} changed on disk; nothing was moved")
}

fn locked(name: &str) -> String {
    format!("{name} is being edited in Emacs; nothing was moved")
}

fn lossy_msg(name: &str) -> String {
    format!("{name} is not UTF-8 and is read-only; nothing was moved")
}

/// Why a door write refused, as a refusal echo (nothing was written).
fn save_refusal(name: &str, e: &SaveError) -> String {
    match e {
        SaveError::Conflict(_) => changed(name),
        SaveError::Locked(_) => locked(name),
        SaveError::Lossy => lossy_msg(name),
        SaveError::Protected(m) => m.clone(),
        SaveError::Io(e) => format!("Could not save {name}: {e}; nothing was moved"),
    }
}

/// Why a door write failed, for the "now in both" text.
fn save_reason(e: &SaveError) -> String {
    match e {
        SaveError::Conflict(_) => "changed on disk".into(),
        SaveError::Locked(_) => "being edited in Emacs".into(),
        SaveError::Lossy => "not UTF-8".into(),
        SaveError::Protected(m) => m.clone(),
        SaveError::Io(e) => e.clone(),
    }
}

/// A closed file, read once: its text and disk state, its parse and any Emacs lock.
struct Side {
    path: PathBuf,
    loaded: org_store::Loaded,
    doc: Document,
    lock: Option<EmacsLock>,
}

fn load_side(path: &Path, defaults: &org_core::Defaults) -> Result<Side, String> {
    let loaded = org_store::load(path).map_err(|e| format!("Could not read {}: {e}; nothing was moved", name_of(path)))?;
    let doc = Document::parse(loaded.text.clone(), defaults);
    let lock = org_store::emacs_lock(path);
    Ok(Side { path: path.to_path_buf(), loaded, doc, lock })
}

/// The index of the heading `r` points at in `doc`.
fn resolve(doc: &Document, r: &HeadingRef) -> Option<usize> {
    org_core::heading_matching(&doc.outline, &doc.text, r.offset, &r.olpath)
}

fn dest_in(doc: &Document, to: &DestRef) -> Option<Dest> {
    Some(match to {
        DestRef::Before(h) => Dest::Before(resolve(doc, h)?),
        DestRef::After(h) => Dest::After(resolve(doc, h)?),
        DestRef::Into(h) => Dest::Into(resolve(doc, h)?),
        DestRef::FileTop { .. } => Dest::FileTop,
    })
}

fn title_at(doc: &Document, idx: usize) -> String {
    doc.outline.headlines.get(idx).map(|h| doc.text[h.title.clone()].to_string()).unwrap_or_default()
}

/// One door write.
struct Write {
    path: PathBuf,
    text: String,
    expect: Expect,
}

impl Write {
    fn request(&self) -> SaveRequest<'_> {
        SaveRequest { path: &self.path, text: &self.text, expect: &self.expect, lossy: false, ignore_lock: false }
    }
}

/// What the main-thread planning step decides.
enum Plan<T> {
    Done(MoveOutcome),
    Go(T),
}

struct SamePlan {
    /// The motion event's offsets in the written file.
    at: (usize, usize),
    write: Write,
    title: String,
}

struct PairPlan {
    /// The motion event's offsets in the target file.
    at: (usize, usize),
    target: Write,
    source: Write,
    title: String,
}

/// An open file in a cross-file move: its buffer, the version the preflight saw and the disk state it expects.
/// No view is kept: one is resolved in the turn that needs it, and a closed one is released at once.
struct BufSide {
    path: PathBuf,
    buffer: WeakEntity<en_editor::Buffer>,
    version: u64,
    expect: Expect,
    /// The buffer had unsaved changes before the move, so its save also saves them.
    dirty: bool,
}

/// The echo's tail for saved buffers that had other edits: ` (also saved other changes in b.org)`.
fn also_saved(sides: &[&BufSide]) -> String {
    let names: Vec<String> = sides.iter().filter(|b| b.dirty).map(|b| name_of(&b.path)).collect();
    if names.is_empty() {
        String::new()
    } else {
        format!(" (also saved other changes in {})", names.join(" and "))
    }
}

const BOUNDARY: &str = "Cannot move past superior level or boundary";

const CLOSED: &str = "it was closed";

fn result_reason(r: &SaveResult) -> String {
    match r {
        SaveResult::Saved | SaveResult::Clean => "saved".into(),
        SaveResult::Paused => "paused".into(),
        SaveResult::Refused(m) | SaveResult::Failed(m) => m.clone(),
    }
}

fn gone() -> MoveOutcome {
    MoveOutcome::Refused("window closed".into())
}

impl Workspace {
    /// Whether any splice reaches outside the narrowed range of any view of `path`. It reads every view, so
    /// never call it from inside the update of one of them.
    pub(crate) fn outside_narrowing(&self, path: &Path, splices: &[org_core::Splice], cx: &App) -> bool {
        self.views_of(path, cx).iter().filter_map(|p| p.read(cx).editor()).any(|e| {
            e.read(cx).view().narrowed().is_some_and(|r| splices.iter().any(|s| s.from < r.start || s.to > r.end))
        })
    }

    // ---- dragging a heading row in the sidebar ----

    /// A press on `key` became a drag. Only heading rows are carried, and not while a filter hides rows.
    /// An open, dirty file's entry is refreshed from the buffer first (the rows show the saved text).
    pub fn sidebar_drag_start(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        // A genuinely new drag (GPUI's on_drag): an Escape from the last one no longer applies.
        self.drag_escaped = false;
        self.sidebar_drag_begin(key, cx)
    }

    fn sidebar_drag_begin(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        use crate::sidebar_rows::RowKind;
        self.drag = None;
        let Some(kind) = self.rows.iter().find(|r| r.key == key).map(|r| r.kind.clone()) else { return false };
        if !crate::sidebar_drag::can_drag(&self.rows, key, &self.filter(cx)) {
            return false;
        }
        if let RowKind::File { rel } = kind {
            self.drag = Some(crate::sidebar::DragState { rel, olpath: Vec::new(), nth: 0, file: true, hover: None });
            return true;
        }
        let RowKind::Heading { rel, offset, .. } = kind else { return false };
        let Some(f) = self.index.as_ref().and_then(|i| i.files.get(&rel)) else { return false };
        let Some(h) = f.headings.iter().find(|h| h.offset == offset) else { return false };
        let nth = f.headings.iter().filter(|x| x.olpath == h.olpath && x.offset < offset).count();
        self.drag = Some(crate::sidebar::DragState { rel: rel.clone(), olpath: h.olpath.clone(), nth, file: false, hover: None });
        let full = self.root.join(&rel);
        if self.find_tab_editor(&full, cx).is_some_and(|e| e.read(cx).is_dirty(cx)) {
            self.refresh_from_buffer(&full, cx);
        }
        true
    }

    /// The key of the carried row in the rows as they are now (a refresh may have moved every offset).
    fn drag_key(&self) -> Option<String> {
        let d = self.drag.as_ref()?;
        if d.file {
            return Some(crate::sidebar_rows::file_key(&d.rel));
        }
        let f = self.index.as_ref()?.files.get(&d.rel)?;
        let h = f.headings.iter().filter(|h| h.olpath == d.olpath).nth(d.nth)?;
        Some(crate::sidebar_rows::heading_key(&d.rel, h.offset))
    }

    /// The index of the carried row, for the lifted look.
    pub fn sidebar_drag_row(&self) -> Option<usize> {
        let k = self.drag_key()?;
        self.rows.iter().position(|r| r.key == k)
    }

    /// The pointer is over row `over` (None: below the rows) with row `key` in hand.
    pub fn sidebar_hover(&mut self, key: &str, over: Option<usize>, pointer: crate::sidebar_drag::Pointer, cx: &mut Context<Self>) {
        // After Escape GPUI's drag goes on while the button is held: it must not restart.
        if self.drag_escaped {
            return;
        }
        if self.drag.is_none() && !self.sidebar_drag_begin(key, cx) {
            return;
        }
        let Some(k) = self.drag_key() else { return };
        let next = crate::sidebar_drag::resolve(&self.rows, &k, pointer).map(|plan| crate::sidebar::Hover { over, pointer, plan });
        if let Some(d) = self.drag.as_mut() {
            if d.hover != next {
                let old = d.hover.as_ref().map_or(crate::sidebar_drag::Mark::None, |h| h.plan.mark.clone());
                d.hover = next;
                self.drag_mark_changed(old, cx);
                cx.notify();
            }
        }
    }

    /// What the sidebar draws for the drag in flight.
    pub fn sidebar_mark(&self) -> crate::sidebar_drag::Mark {
        self.drag.as_ref().and_then(|d| d.hover.as_ref()).map_or(crate::sidebar_drag::Mark::None, |h| h.plan.mark.clone())
    }

    /// Escape, or a release over nothing: nothing is done and nothing stays drawn. True if a drag was in flight.
    pub fn sidebar_drag_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let had = self.drag.take().is_some();
        if had {
            self.drag_motion_end();
            cx.notify();
        }
        had
    }

    /// Released over row `over` (None: below the rows): does what was drawn, if it was drawn for this spot and
    /// still holds for the rows as they are now.
    pub fn sidebar_drop(&mut self, over: Option<usize>, cx: &mut Context<Self>) {
        use crate::sidebar_drag::{DropAction, HeadingDrop};
        let key = self.drag_key();
        let escaped = std::mem::take(&mut self.drag_escaped);
        // Paint only, and gone in this turn: the rows are about to change.
        self.drag_motion_clear();
        if escaped {
            self.drag = None;
            return;
        }
        let Some(hover) = self.drag.take().and_then(|d| d.hover) else { return };
        cx.notify();
        if hover.over != over {
            return;
        }
        let again = key.and_then(|k| crate::sidebar_drag::resolve(&self.rows, &k, hover.pointer));
        if again.as_ref().map(|p| &p.action) != Some(&hover.plan.action) {
            return self.message(STALE, cx);
        }
        let (rel, offset, to) = match hover.plan.action {
            DropAction::MoveHeading { rel, offset, to } => (rel, offset, to),
            DropAction::MoveFile { rel, to_dir } => {
                let dir = if to_dir.as_os_str().is_empty() { self.root.clone() } else { self.root.join(to_dir) };
                let from = self.root.join(rel);
                return self.move_file_to(&from, &dir, cx);
            }
        };
        let dest = match &to {
            HeadingDrop::Before { rel, offset } => self.indexed_heading_ref(rel, *offset, cx).map(DestRef::Before),
            HeadingDrop::After { rel, offset } => self.indexed_heading_ref(rel, *offset, cx).map(DestRef::After),
            HeadingDrop::Into { rel, offset } => self.indexed_heading_ref(rel, *offset, cx).map(DestRef::Into),
            HeadingDrop::FileTop { rel } => self.indexed_file_basis(rel, cx).map(|basis| DestRef::FileTop { path: self.root.join(rel), basis }),
        };
        let (Some(from), Some(dest)) = (self.indexed_heading_ref(&rel, offset, cx), dest) else {
            return self.message(STALE, cx);
        };
        self.move_heading(from, dest, cx).detach();
    }

    /// The basis of the whole file `rel` as the index knows it (see `indexed_heading_ref`).
    fn indexed_file_basis(&self, rel: &Path, cx: &App) -> Option<Basis> {
        let full = self.root.join(rel);
        let f = self.index.as_ref()?.files.get(rel)?;
        if self.find_tab(&full, cx).is_some() {
            Some(Basis::Buffer(*self.indexed_version.get(&full)?))
        } else {
            Some(Basis::Disk { len: f.size, mtime: f.mtime })
        }
    }

    /// Moves the heading `from` to `to`. Same file: an open one changes its buffer (one undo step), a closed one
    /// is loaded, moved and saved through the door. Two closed files go through `save_pair`, target first.
    /// An open side changes only its buffer and is saved with `save_file`; the target is always saved first.
    pub fn move_heading(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let from_open = self.find_tab_editor(&from.path, cx);
        let to_open = self.find_tab_editor(to.path(), cx);
        if from.path == to.path() {
            return match from_open {
                Some(ed) => {
                    let o = self.move_in_buffer(&ed, &from, &to, cx);
                    Task::ready(o)
                }
                None => self.move_closed_same(from, to, cx),
            };
        }
        match (from_open, to_open) {
            (None, None) => self.move_closed_pair(from, to, cx),
            (Some(_), None) => self.move_open_source(from, to, cx),
            (None, Some(_)) => self.move_open_target(from, to, cx),
            (Some(_), Some(_)) => self.move_both_open(from, to, cx),
        }
    }

    /// The reference to heading `idx` of the open file `path`, with the editor's current version as its basis.
    pub fn buffer_heading_ref(&self, path: &Path, idx: usize, cx: &App) -> Option<HeadingRef> {
        let ed = self.find_tab_editor(path, cx)?;
        let e = ed.read(cx);
        let d = e.document(cx);
        let h = d.outline.headlines.get(idx)?;
        let olpath = org_core::outline_path(&d.outline, &d.text, idx).into_iter().map(String::from).collect();
        Some(HeadingRef { path: path.to_path_buf(), offset: h.line_start, olpath, basis: Basis::Buffer(e.version(cx)) })
    }

    /// The reference to the indexed heading of `rel` at `offset`. An open file's basis is the editor version its
    /// entry was built from (None when unknown); a closed file's is the entry's size and mtime.
    pub fn indexed_heading_ref(&self, rel: &Path, offset: usize, cx: &App) -> Option<HeadingRef> {
        let full = self.root.join(rel);
        let f = self.index.as_ref()?.files.get(rel)?;
        let h = f.headings.iter().find(|h| h.offset == offset)?;
        let basis = if self.find_tab(&full, cx).is_some() {
            Basis::Buffer(*self.indexed_version.get(&full)?)
        } else {
            Basis::Disk { len: f.size, mtime: f.mtime }
        };
        Some(HeadingRef { path: full, offset, olpath: h.olpath.clone(), basis })
    }

    /// The motion event of a move whose target has no buffer; an open one emits from its editor.
    fn heading_moved(file: &Path, (from, to): (usize, usize), cx: &mut Context<Self>) {
        cx.emit(en_editor::MotionEvent::HeadingMoved { file: file.to_path_buf(), from, to });
    }

    /// Echoes an outcome: `ok` for a move, the outcome's own text otherwise.
    fn announce(&mut self, o: &MoveOutcome, ok: String, cx: &mut Context<Self>) {
        match o {
            MoveOutcome::Moved => self.message(ok, cx),
            MoveOutcome::Refused(m) | MoveOutcome::Duplicated(m) => self.message(m.clone(), cx),
            MoveOutcome::Unchanged => {}
        }
    }

    // ---- an open file, in its buffer ----

    fn move_in_buffer(&mut self, ed: &Entity<en_editor::OrgEditor>, from: &HeadingRef, to: &DestRef, cx: &mut Context<Self>) -> MoveOutcome {
        let name = name_of(&from.path);
        let o = if self.files.get(&from.path).is_some_and(|s| s.lossy) {
            MoveOutcome::Refused(lossy_msg(&name))
        } else {
            let (planned, title) = {
                let e = ed.read(cx);
                let fresh = |b: &Basis| *b == Basis::Buffer(e.version(cx));
                let doc = e.document(cx);
                match (resolve(doc, from), dest_in(doc, to)) {
                    (Some(idx), Some(dest)) if fresh(&from.basis) && fresh(to.basis()) => {
                        let title = title_at(doc, idx);
                        match org_core::move_to(doc, idx, dest) {
                            Err(err) => (Err(MoveOutcome::Refused(err.message().into())), title),
                            Ok(m) if m.op.splices.is_empty() => (Err(MoveOutcome::Unchanged), title),
                            Ok(_) if e.read_only(cx) => (Err(MoveOutcome::Refused("Buffer is read-only".into())), title),
                            Ok(m) => (Ok(m), title),
                        }
                    }
                    _ => (Err(MoveOutcome::Refused(STALE.into())), String::new()),
                }
            };
            // Every view's narrowing counts, not only the one the move is applied in. Asked outside that view's
            // update: it reads them all.
            let o = match planned {
                Err(o) => o,
                Ok(m) if self.outside_narrowing(&from.path, &m.op.splices, cx) => MoveOutcome::Refused(BOUNDARY.into()),
                Ok(m) => ed.update(cx, |e, cx| {
                    if e.apply_moved(m, cx) {
                        e.announce_move(cx);
                        MoveOutcome::Moved
                    } else {
                        MoveOutcome::Refused(BOUNDARY.into())
                    }
                }),
            };
            if o == MoveOutcome::Refused(STALE.into()) {
                self.refresh_from_buffer(&from.path, cx);
            }
            self.announce(&o, format!("Moved {title}"), cx);
            return o;
        };
        self.announce(&o, String::new(), cx);
        o
    }

    // ---- a closed file, same file ----

    fn move_closed_same(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let (path, defaults) = (from.path.clone(), self.defaults());
        let job = cx.background_spawn(async move { load_side(&path, &defaults) });
        cx.spawn(async move |this, cx| {
            let side = match job.await {
                Ok(s) => s,
                Err(m) => return this.update(cx, |w, cx| w.finish_refused(m, cx)).unwrap_or_else(|_| gone()),
            };
            let plan = match this.update(cx, |w, cx| w.plan_same(&from, &to, &side, cx)) {
                Ok(Plan::Go(p)) => p,
                Ok(Plan::Done(o)) => return this.update(cx, |w, cx| w.finish_plain(o, cx)).unwrap_or_else(|_| gone()),
                Err(_) => return gone(),
            };
            let SamePlan { write, title, at } = plan;
            let job = cx.background_spawn(async move {
                let r = org_store::save(&write.request());
                (r, write)
            });
            let (r, write) = job.await;
            this.update(cx, |w, cx| w.same_written(r, write, title, at, cx)).unwrap_or_else(|_| gone())
        })
    }

    fn finish_refused(&mut self, m: String, cx: &mut Context<Self>) -> MoveOutcome {
        self.finish_plain(MoveOutcome::Refused(m), cx)
    }

    fn finish_plain(&mut self, o: MoveOutcome, cx: &mut Context<Self>) -> MoveOutcome {
        self.announce(&o, String::new(), cx);
        o
    }

    /// The checks of a closed side, in the plan's order: basis, Emacs lock, lossy, guard. A basis that does not
    /// match refreshes the side's index entry from the load just made.
    fn preflight_disk(&mut self, side: &Side, bases: &[&Basis], cx: &mut Context<Self>) -> Result<(), String> {
        let name = name_of(&side.path);
        let d = &side.loaded.disk;
        for b in bases {
            match b {
                Basis::Disk { len, mtime } if d.len == *len && mtime_of(d) == *mtime => {}
                other => {
                    self.refresh_closed(side, cx);
                    return Err(if matches!(other, Basis::Disk { .. }) { changed(&name) } else { STALE.into() });
                }
            }
        }
        if side.lock.is_some() {
            return Err(locked(&name));
        }
        if side.loaded.lossy {
            return Err(lossy_msg(&name));
        }
        if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
            org_index::protect::check_not_protected(&side.path, &[])?;
        }
        Ok(())
    }

    /// A file opened since the preflight must not be written through the door.
    fn opened_since(&self, path: &Path, cx: &App) -> Option<String> {
        (self.find_tab(path, cx).is_some() || self.pending.contains(path)).then(|| format!("{} is being opened; try again", name_of(path)))
    }

    /// The last check before a closed-file door write, in the same main-thread turn as the dispatch: the file must
    /// not have opened, and no other door write to it may be in flight. On success every path is marked in flight
    /// until `door_end`; on a refusal none is.
    pub(crate) fn door_begin(&mut self, paths: &[&Path], cx: &App) -> Option<String> {
        for p in paths {
            if let Some(m) = self.opened_since(p, cx) {
                return Some(m);
            }
            if self.door_writes.contains(*p) {
                return Some(format!("{} is being saved; try again", name_of(p)));
            }
        }
        self.door_writes.extend(paths.iter().map(|p| p.to_path_buf()));
        None
    }

    /// The write's result is in (any outcome): the paths are free again.
    pub(crate) fn door_end(&mut self, paths: &[&Path]) {
        for p in paths {
            self.door_writes.remove(*p);
        }
    }

    fn plan_same(&mut self, from: &HeadingRef, to: &DestRef, side: &Side, cx: &mut Context<Self>) -> Plan<SamePlan> {
        let refuse = |m: String| Plan::Done(MoveOutcome::Refused(m));
        if let Err(m) = self.preflight_disk(side, &[&from.basis, to.basis()], cx) {
            return refuse(m);
        }
        let name = name_of(&side.path);
        let doc = &side.doc;
        let (Some(idx), Some(dest)) = (resolve(doc, from), dest_in(doc, to)) else { return refuse(changed(&name)) };
        let title = title_at(doc, idx);
        let m = match org_core::move_to(doc, idx, dest) {
            Ok(m) => m,
            Err(e) => return refuse(e.message().into()),
        };
        if m.op.splices.is_empty() {
            return Plan::Done(MoveOutcome::Unchanged);
        }
        let text = org_core::apply_splices(&doc.text, &m.op.splices);
        before_door(&side.path);
        if let Some(m) = self.door_begin(&[&side.path], cx) {
            return refuse(m);
        }
        Plan::Go(SamePlan { write: Write { path: side.path.clone(), text, expect: Expect::File(side.loaded.disk.clone()) }, title, at: (from.offset, m.op.caret) })
    }

    fn same_written(&mut self, r: Result<org_store::Disk, SaveError>, write: Write, title: String, at: (usize, usize), cx: &mut Context<Self>) -> MoveOutcome {
        self.door_end(&[&write.path]);
        let o = match r {
            Ok(disk) => {
                log_write(&write.path, Via::Door);
                self.entry_after_write(&write.path, write.text.as_str().into(), &disk, cx);
                Self::heading_moved(&write.path, at, cx);
                MoveOutcome::Moved
            }
            Err(e) => MoveOutcome::Refused(save_refusal(&name_of(&write.path), &e)),
        };
        self.announce(&o, format!("Moved {title}"), cx);
        o
    }

    // ---- two closed files ----

    fn move_closed_pair(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let (sp, tp, defaults) = (from.path.clone(), to.path().to_path_buf(), self.defaults());
        let job = cx.background_spawn(async move { (load_side(&tp, &defaults), load_side(&sp, &defaults)) });
        cx.spawn(async move |this, cx| {
            let (target, source) = match job.await {
                (Ok(t), Ok(s)) => (t, s),
                (Err(m), _) | (_, Err(m)) => return this.update(cx, |w, cx| w.finish_refused(m, cx)).unwrap_or_else(|_| gone()),
            };
            let plan = match this.update(cx, |w, cx| w.plan_pair(&from, &to, &target, &source, cx)) {
                Ok(Plan::Go(p)) => p,
                Ok(Plan::Done(o)) => return this.update(cx, |w, cx| w.finish_plain(o, cx)).unwrap_or_else(|_| gone()),
                Err(_) => return gone(),
            };
            let job = cx.background_spawn(async move {
                let r = org_store::save_pair(&plan.target.request(), &plan.source.request());
                (r, plan)
            });
            let (r, plan) = job.await;
            this.update(cx, |w, cx| w.pair_written(r, plan, cx)).unwrap_or_else(|_| gone())
        })
    }

    fn plan_pair(&mut self, from: &HeadingRef, to: &DestRef, target: &Side, source: &Side, cx: &mut Context<Self>) -> Plan<PairPlan> {
        let refuse = |m: String| Plan::Done(MoveOutcome::Refused(m));
        if let Err(m) = self.preflight_disk(target, &[to.basis()], cx) {
            return refuse(m);
        }
        if let Err(m) = self.preflight_disk(source, &[&from.basis], cx) {
            return refuse(m);
        }
        let (Some(idx), Some(dest)) = (resolve(&source.doc, from), dest_in(&target.doc, to)) else {
            return refuse(changed(&name_of(&source.path)));
        };
        let title = title_at(&source.doc, idx);
        let ex = match org_core::extract_subtree(&source.doc, from.offset) {
            Ok(e) => e,
            Err(e) => return refuse(e.message().into()),
        };
        let ins = match org_core::insert_at(&target.doc, dest, &ex.subtree, ex.level) {
            Ok(i) => i,
            Err(e) => return refuse(e.message().into()),
        };
        let t_text = org_core::apply_splices(&target.doc.text, &ins.splices);
        let s_text = org_core::apply_splices(&source.doc.text, &[ex.removal]);
        before_door(&target.path);
        before_door(&source.path);
        if let Some(m) = self.door_begin(&[&target.path, &source.path], cx) {
            return refuse(m);
        }
        Plan::Go(PairPlan {
            at: (ins.caret, ins.caret),
            target: Write { path: target.path.clone(), text: t_text, expect: Expect::File(target.loaded.disk.clone()) },
            source: Write { path: source.path.clone(), text: s_text, expect: Expect::File(source.loaded.disk.clone()) },
            title,
        })
    }

    fn pair_written(&mut self, r: org_store::PairResult, plan: PairPlan, cx: &mut Context<Self>) -> MoveOutcome {
        use org_store::{PairResult as P, Side};
        let PairPlan { target, source, title, at } = plan;
        self.door_end(&[&target.path, &source.path]);
        let (tname, sname) = (name_of(&target.path), name_of(&source.path));
        let o = match r {
            P::Both(td, sd) => {
                log_write(&target.path, Via::Door);
                log_write(&source.path, Via::Door);
                self.entry_after_write(&target.path, target.text.as_str().into(), &td, cx);
                self.entry_after_write(&source.path, source.text.as_str().into(), &sd, cx);
                Self::heading_moved(&target.path, at, cx);
                MoveOutcome::Moved
            }
            P::FirstOnly { first, error } => {
                log_write(&target.path, Via::Door);
                self.entry_after_write(&target.path, target.text.as_str().into(), &first, cx);
                MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved ({})", save_reason(&error)))
            }
            P::Neither { side, error } => {
                let name = if side == Side::First { &tname } else { &sname };
                MoveOutcome::Refused(save_refusal(name, &error))
            }
        };
        self.announce(&o, format!("Moved {title} to {tname}"), cx);
        o
    }

    // ---- one open side (Task 12a-2) ----

    /// The synchronous half of a buffer side's preflight: no pause, not saving, not lossy or read-only, the
    /// basis matches, the guard. The off-thread half (`verify`, `emacs_lock`) is `buffer_checked`.
    fn buffer_pre(&mut self, path: &Path, basis: &Basis, cx: &mut Context<Self>) -> Result<BufSide, String> {
        let name = name_of(path);
        let Some(buffer) = self.buffer_of(path, cx) else { return Err(format!("{name} is not open")) };
        let Some(st) = self.files.get(path) else { return Err(format!("{name} has no file state")) };
        match &st.pause {
            Some(Pause::Conflict(_)) => return Err(format!("{name} has unresolved changes on disk; nothing was moved")),
            Some(Pause::Locked) => return Err(locked(&name)),
            None => {}
        }
        if st.saving {
            return Err(format!("{name} is being saved; try again"));
        }
        if st.lossy {
            return Err(lossy_msg(&name));
        }
        let (version, ro, dirty) = {
            let b = buffer.read(cx);
            (b.version(), b.read_only(), b.is_dirty())
        };
        if ro {
            return Err(format!("{name} is read-only; nothing was moved"));
        }
        if *basis != Basis::Buffer(version) {
            self.refresh_from_buffer(path, cx);
            return Err(STALE.into());
        }
        if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
            org_index::protect::check_not_protected(path, &[])?;
        }
        let expect = self.files.get(path).map(|s| s.expect.clone()).unwrap_or(Expect::Absent);
        Ok(BufSide { path: path.to_path_buf(), buffer: buffer.downgrade(), version, expect, dirty })
    }

    /// The off-thread half of a buffer side's preflight, as read back on the main thread.
    fn buffer_checked(b: &BufSide, v: std::io::Result<org_store::OnDisk>, lock: Option<EmacsLock>) -> Result<(), String> {
        let name = name_of(&b.path);
        match v {
            Ok(org_store::OnDisk::Same) => {}
            Ok(_) => return Err(changed(&name)),
            Err(e) => return Err(format!("Could not read {name}: {e}; nothing was moved")),
        }
        if lock.is_some() {
            return Err(locked(&name));
        }
        Ok(())
    }

    /// Whether a buffer side is still what the preflight saw, in the turn a change is applied: the same buffer
    /// (never a closed and reopened one) at the same version. Returns the view to apply through, for this turn only.
    fn buffer_live(&self, b: &BufSide, cx: &App) -> Result<Entity<en_editor::OrgEditor>, String> {
        let st = self.files.get(&b.path).ok_or_else(|| CLOSED.to_string())?;
        let ed = self.view_of_buffer(&b.path, &b.buffer, cx).ok_or_else(|| CLOSED.to_string())?;
        if st.pause.is_some() || st.saving || ed.read(cx).buffer().read(cx).version() != b.version {
            return Err("it changed during the move".to_string());
        }
        Ok(ed)
    }

    /// `buffer_checked` and `buffer_live` before any change: a refusal, with the table's basis text.
    fn buffer_ready(
        &self,
        b: &BufSide,
        v: std::io::Result<org_store::OnDisk>,
        lock: Option<EmacsLock>,
        cx: &App,
    ) -> Result<Entity<en_editor::OrgEditor>, String> {
        Self::buffer_checked(b, v, lock)?;
        self.buffer_live(b, cx).map_err(|_| STALE.to_string())
    }

    /// Disk T, buffer S: `save(T)` through the door; then the removal in S's buffer, saved with `Why::Refile`.
    fn move_open_source(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let src = match self.buffer_pre(&from.path, &from.basis, cx) {
            Ok(b) => b,
            Err(m) => return Task::ready(self.finish_refused(m, cx)),
        };
        let (tp, sp, sexp, defaults) = (to.path().to_path_buf(), src.path.clone(), src.expect.clone(), self.defaults());
        let job = cx.background_spawn(async move { (load_side(&tp, &defaults), org_store::verify(&sp, &sexp), org_store::emacs_lock(&sp)) });
        cx.spawn(async move |this, cx| {
            let (t, v, l) = job.await;
            let target = match t {
                Ok(t) => t,
                Err(m) => return this.update(cx, |w, cx| w.finish_refused(m, cx)).unwrap_or_else(|_| gone()),
            };
            before_door(&target.path);
            let plan = match this.update(cx, |w, cx| w.plan_open_source(&from, &to, &target, &src, v, l, cx)) {
                Ok(Plan::Go(p)) => p,
                Ok(Plan::Done(o)) => return this.update(cx, |w, cx| w.finish_plain(o, cx)).unwrap_or_else(|_| gone()),
                Err(_) => return gone(),
            };
            let SamePlan { write, title, at } = plan;
            let job = cx.background_spawn(async move {
                let r = org_store::save(&write.request());
                (r, write)
            });
            let (r, write) = job.await;
            let step = this.update(cx, |w, cx| w.open_source_removal(r, &write, &src, &from, &title, at, cx));
            let task = match step {
                Ok(Ok(t)) => t,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let saved = task.await;
            this.update(cx, |w, cx| w.open_source_done(saved, &write, &src, title, cx)).unwrap_or_else(|_| gone())
        })
    }

    fn plan_open_source(
        &mut self,
        from: &HeadingRef,
        to: &DestRef,
        target: &Side,
        src: &BufSide,
        v: std::io::Result<org_store::OnDisk>,
        lock: Option<EmacsLock>,
        cx: &mut Context<Self>,
    ) -> Plan<SamePlan> {
        let refuse = |m: String| Plan::Done(MoveOutcome::Refused(m));
        if let Err(m) = self.preflight_disk(target, &[to.basis()], cx) {
            return refuse(m);
        }
        let ed = match self.buffer_ready(src, v, lock, cx) {
            Ok(ed) => ed,
            Err(m) => return refuse(m),
        };
        let ex = {
            let e = ed.read(cx);
            let doc = e.document(cx);
            let Some(idx) = resolve(doc, from) else { return refuse(STALE.into()) };
            let title = title_at(doc, idx);
            match org_core::extract_subtree(doc, from.offset) {
                Ok(x) => (x, title),
                Err(err) => return refuse(err.message().into()),
            }
        };
        let (ex, title) = ex;
        if self.outside_narrowing(&src.path, std::slice::from_ref(&ex.removal), cx) {
            return refuse(BOUNDARY.into());
        }
        let Some(dest) = dest_in(&target.doc, to) else { return refuse(changed(&name_of(&target.path))) };
        let ins = match org_core::insert_at(&target.doc, dest, &ex.subtree, ex.level) {
            Ok(i) => i,
            Err(e) => return refuse(e.message().into()),
        };
        let text = org_core::apply_splices(&target.doc.text, &ins.splices);
        if let Some(m) = self.door_begin(&[&target.path], cx) {
            return refuse(m);
        }
        Plan::Go(SamePlan { write: Write { path: target.path.clone(), text, expect: Expect::File(target.loaded.disk.clone()) }, title, at: (ins.caret, ins.caret) })
    }

    /// The target is (or is not) on disk. On success: the removal in S's live buffer, then its save.
    fn open_source_removal(
        &mut self,
        r: Result<org_store::Disk, SaveError>,
        write: &Write,
        src: &BufSide,
        from: &HeadingRef,
        title: &str,
        at: (usize, usize),
        cx: &mut Context<Self>,
    ) -> Result<Task<SaveResult>, MoveOutcome> {
        self.door_end(&[&write.path]);
        let (tname, sname) = (name_of(&write.path), name_of(&src.path));
        let disk = match r {
            Ok(d) => d,
            Err(e) => {
                let o = MoveOutcome::Refused(save_refusal(&tname, &e));
                self.announce(&o, String::new(), cx);
                return Err(o);
            }
        };
        log_write(&write.path, Via::Door);
        self.entry_after_write(&write.path, write.text.as_str().into(), &disk, cx);
        // Now, not after the source's save: the target's rows are about to be rebuilt.
        Self::heading_moved(&write.path, at, cx);
        let dup = |w: &mut Self, why: String, cx: &mut Context<Self>| {
            let o = MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved ({why})"));
            w.announce(&o, String::new(), cx);
            o
        };
        if let Err(m) = self.buffer_live(src, cx).and_then(|ed| self.remove_in_buffer(&ed, &src.path, from, cx)) {
            return Err(dup(self, m, cx));
        }
        Ok(self.save_file(&src.path, Why::Refile, cx))
    }

    /// The removal of the moved subtree from S's live buffer, computed now, as one `Op` step.
    fn remove_in_buffer(&self, ed: &Entity<en_editor::OrgEditor>, path: &Path, from: &HeadingRef, cx: &mut Context<Self>) -> Result<(), String> {
        let removal = match org_core::extract_subtree(ed.read(cx).document(cx), from.offset) {
            Ok(x) => x.removal,
            Err(err) => return Err(err.message().to_string()),
        };
        if self.outside_narrowing(path, std::slice::from_ref(&removal), cx) {
            return Err(BOUNDARY.to_string());
        }
        ed.update(cx, |e, cx| {
            let caret = org_core::map_offset(std::slice::from_ref(&removal), e.point());
            if !e.apply(vec![removal], caret, en_editor::EditKind::Op, cx) {
                return Err("Buffer is read-only".to_string());
            }
            cx.emit(en_editor::EditorEvent::OutlineChanged);
            Ok(())
        })
    }

    /// The echo for undoing an arrival (Messages: "undo arrival").
    fn arrival_note(&self, title: &str, source: &str) -> String {
        let key = en_ext::key_label(self.preset(), "editor::paste").unwrap_or_else(|| "no key".to_string());
        format!("Undo removed {title}, which was moved here from {source}; it is on the kill ring ({key})")
    }

    /// Inserts the subtree into T's live buffer as an `Arrival` step, folded, in this turn.
    fn arrive_in_buffer(&self, tgt: &BufSide, to: &DestRef, subtree: &str, level: usize, note: String, cx: &mut Context<Self>) -> Result<(), String> {
        let ed = self.buffer_live(tgt, cx)?;
        let doc = ed.read(cx).document(cx);
        let Some(dest) = dest_in(doc, to) else { return Err(STALE.into()) };
        let ins = org_core::insert_at(doc, dest, subtree, level).map_err(|e| e.message().to_string())?;
        if self.outside_narrowing(&tgt.path, &ins.splices, cx) {
            return Err(BOUNDARY.into());
        }
        ed.update(cx, |e, cx| -> Result<(), String> {
            let doc = e.document(cx);
            let at = ins.splices.first().map_or(0, |s| s.from);
            let (before, k) = (doc.outline.headlines.len(), doc.outline.headlines.iter().filter(|h| h.line_start < at).count());
            if !e.apply_arrival(ins, note, cx) {
                return Err("Buffer is read-only".into());
            }
            let n = e.document(cx).outline.headlines.len().saturating_sub(before);
            e.fold_arrived(k..k + n, cx);
            cx.emit(en_editor::EditorEvent::OutlineChanged);
            Ok(())
        })
    }

    fn open_source_done(&mut self, saved: SaveResult, write: &Write, src: &BufSide, title: String, cx: &mut Context<Self>) -> MoveOutcome {
        let (tname, sname) = (name_of(&write.path), name_of(&src.path));
        let o = if saved == SaveResult::Saved {
            log_write(&src.path, Via::Buffer);
            MoveOutcome::Moved
        } else {
            MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved ({})", result_reason(&saved)))
        };
        self.announce(&o, format!("Moved {title} to {tname}{}", also_saved(&[src])), cx);
        o
    }

    /// Buffer T, disk S: the insert in T's buffer (arriving folded), saved; only then `save(S)` through the door.
    fn move_open_target(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let tgt = match self.buffer_pre(to.path(), to.basis(), cx) {
            Ok(b) => b,
            Err(m) => return Task::ready(self.finish_refused(m, cx)),
        };
        let (sp, tp, texp, defaults) = (from.path.clone(), tgt.path.clone(), tgt.expect.clone(), self.defaults());
        let job = cx.background_spawn(async move { (load_side(&sp, &defaults), org_store::verify(&tp, &texp), org_store::emacs_lock(&tp)) });
        cx.spawn(async move |this, cx| {
            let (s, v, l) = job.await;
            let source = match s {
                Ok(s) => s,
                Err(m) => return this.update(cx, |w, cx| w.finish_refused(m, cx)).unwrap_or_else(|_| gone()),
            };
            before_door(&source.path);
            let step = this.update(cx, |w, cx| w.apply_open_target(&from, &to, &source, &tgt, v, l, cx));
            let (task, swrite, title) = match step {
                Ok(Ok(x)) => x,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let saved = task.await;
            let plan = match this.update(cx, |w, cx| w.open_target_saved(saved, swrite, &tgt, &title, cx)) {
                Ok(Ok(wr)) => wr,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let job = cx.background_spawn(async move {
                let r = org_store::save(&plan.request());
                (r, plan)
            });
            let (r, plan) = job.await;
            this.update(cx, |w, cx| w.open_target_source_written(r, plan, &tgt, title, cx)).unwrap_or_else(|_| gone())
        })
    }

    fn apply_open_target(
        &mut self,
        from: &HeadingRef,
        to: &DestRef,
        source: &Side,
        tgt: &BufSide,
        v: std::io::Result<org_store::OnDisk>,
        lock: Option<EmacsLock>,
        cx: &mut Context<Self>,
    ) -> Result<(Task<SaveResult>, Write, String), MoveOutcome> {
        let refuse = |w: &mut Self, m: String, cx: &mut Context<Self>| {
            let o = MoveOutcome::Refused(m);
            w.announce(&o, String::new(), cx);
            o
        };
        if let Err(m) = self.preflight_disk(source, &[&from.basis], cx) {
            return Err(refuse(self, m, cx));
        }
        if let Err(m) = self.buffer_ready(tgt, v, lock, cx) {
            return Err(refuse(self, m, cx));
        }
        let Some(idx) = resolve(&source.doc, from) else { return Err(refuse(self, changed(&name_of(&source.path)), cx)) };
        let title = title_at(&source.doc, idx);
        let ex = match org_core::extract_subtree(&source.doc, from.offset) {
            Ok(x) => x,
            Err(e) => return Err(refuse(self, e.message().into(), cx)),
        };
        let s_text = org_core::apply_splices(&source.doc.text, std::slice::from_ref(&ex.removal));
        let swrite = Write { path: source.path.clone(), text: s_text, expect: Expect::File(source.loaded.disk.clone()) };
        let note = self.arrival_note(&title, &name_of(&source.path));
        if let Err(m) = self.arrive_in_buffer(tgt, to, &ex.subtree, ex.level, note, cx) {
            return Err(refuse(self, m, cx));
        }
        Ok((self.save_file(&tgt.path, Why::Refile, cx), swrite, title))
    }

    /// T's save landed (or not). Only `Saved` goes on to the source's door write.
    fn open_target_saved(&mut self, saved: SaveResult, swrite: Write, tgt: &BufSide, title: &str, cx: &mut Context<Self>) -> Result<Write, MoveOutcome> {
        let (tname, sname) = (name_of(&tgt.path), name_of(&swrite.path));
        if saved != SaveResult::Saved {
            let o = MoveOutcome::Duplicated(format!("{title} is now in {tname} (not saved: {}) and still in {sname}", result_reason(&saved)));
            self.announce(&o, String::new(), cx);
            return Err(o);
        }
        log_write(&tgt.path, Via::Buffer);
        if self.door_begin(&[&swrite.path], cx).is_some() {
            let o = MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved (it was opened during the move)"));
            self.announce(&o, String::new(), cx);
            return Err(o);
        }
        Ok(swrite)
    }

    fn open_target_source_written(&mut self, r: Result<org_store::Disk, SaveError>, w: Write, tgt: &BufSide, title: String, cx: &mut Context<Self>) -> MoveOutcome {
        self.door_end(&[&w.path]);
        let (tname, sname) = (name_of(&tgt.path), name_of(&w.path));
        let o = match r {
            Ok(disk) => {
                log_write(&w.path, Via::Door);
                self.entry_after_write(&w.path, w.text.as_str().into(), &disk, cx);
                MoveOutcome::Moved
            }
            Err(e) => MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved ({})", save_reason(&e))),
        };
        self.announce(&o, format!("Moved {title} to {tname}{}", also_saved(&[tgt])), cx);
        o
    }

    // ---- both sides open (Task 12a-3) ----

    /// Buffer T, buffer S: the insert in T's buffer (an `Arrival` step), saved; only on `Saved` the removal in
    /// S's live buffer, saved. S's buffer is not touched before T is on disk.
    fn move_both_open(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let src = match self.buffer_pre(&from.path, &from.basis, cx) {
            Ok(b) => b,
            Err(m) => return Task::ready(self.finish_refused(m, cx)),
        };
        let tgt = match self.buffer_pre(to.path(), to.basis(), cx) {
            Ok(b) => b,
            Err(m) => return Task::ready(self.finish_refused(m, cx)),
        };
        let (sp, sexp, tp, texp) = (src.path.clone(), src.expect.clone(), tgt.path.clone(), tgt.expect.clone());
        let job = cx.background_spawn(async move { (org_store::verify(&sp, &sexp), org_store::emacs_lock(&sp), org_store::verify(&tp, &texp), org_store::emacs_lock(&tp)) });
        cx.spawn(async move |this, cx| {
            let (sv, sl, tv, tl) = job.await;
            let step = this.update(cx, |w, cx| w.apply_both_target(&from, &to, &src, &tgt, (sv, sl), (tv, tl), cx));
            let (task, title) = match step {
                Ok(Ok(x)) => x,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            after_target(&tgt.path);
            let saved = task.await;
            let step = this.update(cx, |w, cx| w.apply_both_removal(saved, &src, &tgt, &from, &title, cx));
            let task = match step {
                Ok(Ok(t)) => t,
                Ok(Err(o)) => return o,
                Err(_) => return gone(),
            };
            let saved = task.await;
            this.update(cx, |w, cx| w.both_done(saved, &src, &tgt, title, cx)).unwrap_or_else(|_| gone())
        })
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn apply_both_target(
        &mut self,
        from: &HeadingRef,
        to: &DestRef,
        src: &BufSide,
        tgt: &BufSide,
        s: (std::io::Result<org_store::OnDisk>, Option<EmacsLock>),
        t: (std::io::Result<org_store::OnDisk>, Option<EmacsLock>),
        cx: &mut Context<Self>,
    ) -> Result<(Task<SaveResult>, String), MoveOutcome> {
        let refuse = |w: &mut Self, m: String, cx: &mut Context<Self>| {
            let o = MoveOutcome::Refused(m);
            w.announce(&o, String::new(), cx);
            o
        };
        let src_ed = match self.buffer_ready(src, s.0, s.1, cx) {
            Ok(ed) => ed,
            Err(m) => return Err(refuse(self, m, cx)),
        };
        if let Err(m) = self.buffer_ready(tgt, t.0, t.1, cx) {
            return Err(refuse(self, m, cx));
        }
        let (ex, title) = {
            let e = src_ed.read(cx);
            let doc = e.document(cx);
            let Some(idx) = resolve(doc, from) else { return Err(refuse(self, STALE.into(), cx)) };
            let title = title_at(doc, idx);
            match org_core::extract_subtree(doc, from.offset) {
                Ok(x) => (x, title),
                Err(err) => return Err(refuse(self, err.message().into(), cx)),
            }
        };
        if self.outside_narrowing(&src.path, std::slice::from_ref(&ex.removal), cx) {
            return Err(refuse(self, BOUNDARY.into(), cx));
        }
        let note = self.arrival_note(&title, &name_of(&src.path));
        if let Err(m) = self.arrive_in_buffer(tgt, to, &ex.subtree, ex.level, note, cx) {
            return Err(refuse(self, m, cx));
        }
        Ok((self.save_file(&tgt.path, Why::Refile, cx), title))
    }

    /// T's save landed (or not). Only `Saved` goes on to the removal in S's live buffer.
    fn apply_both_removal(
        &mut self,
        saved: SaveResult,
        src: &BufSide,
        tgt: &BufSide,
        from: &HeadingRef,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Result<Task<SaveResult>, MoveOutcome> {
        let (tname, sname) = (name_of(&tgt.path), name_of(&src.path));
        if saved != SaveResult::Saved {
            let o = MoveOutcome::Duplicated(format!("{title} is now in {tname} (not saved: {}) and still in {sname}", result_reason(&saved)));
            self.announce(&o, String::new(), cx);
            return Err(o);
        }
        log_write(&tgt.path, Via::Buffer);
        let dup = |w: &mut Self, why: String, cx: &mut Context<Self>| {
            let o = MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved ({why})"));
            w.announce(&o, String::new(), cx);
            o
        };
        if let Err(m) = self.buffer_live(src, cx).and_then(|ed| self.remove_in_buffer(&ed, &src.path, from, cx)) {
            return Err(dup(self, m, cx));
        }
        Ok(self.save_file(&src.path, Why::Refile, cx))
    }

    fn both_done(&mut self, saved: SaveResult, src: &BufSide, tgt: &BufSide, title: String, cx: &mut Context<Self>) -> MoveOutcome {
        let (tname, sname) = (name_of(&tgt.path), name_of(&src.path));
        let o = if saved == SaveResult::Saved {
            log_write(&src.path, Via::Buffer);
            MoveOutcome::Moved
        } else {
            MoveOutcome::Duplicated(format!("{title} is now in both {tname} and {sname}: {sname} was not saved ({})", result_reason(&saved)))
        };
        self.announce(&o, format!("Moved {title} to {tname}{}", also_saved(&[tgt, src])), cx);
        o
    }

    // ---- keeping the index, the corpus and the sidebar current ----

    /// A closed file's index entry is stale: rebuild it from the load just made, off the UI thread.
    fn refresh_closed(&mut self, side: &Side, cx: &mut Context<Self>) {
        let disk = side.loaded.disk.clone();
        self.entry_after_write(&side.path, side.loaded.text.as_str().into(), &disk, cx);
    }

    /// `file_entry` of `text` (just read or written, with disk state `disk`) on the background executor, then
    /// the index, the corpus and the sidebar rows on the main thread. Never `Index::update_file`.
    pub(crate) fn entry_after_write(&mut self, path: &Path, text: Arc<str>, disk: &org_store::Disk, cx: &mut Context<Self>) {
        let Ok(rel) = path.strip_prefix(&self.root) else { return };
        if self.index.is_none() || !org_index::is_indexed_path(rel) {
            return;
        }
        let (rel, ticket, defaults, len, mtime, plain) = (rel.to_path_buf(), self.index_gen, self.defaults(), disk.len, mtime_of(disk), self.plain_stamps());
        let job = cx.background_spawn({
            let text = text.clone();
            async move { crate::workspace::entry_with_source(&rel, &text, len, mtime, &defaults, plain) }
        });
        cx.spawn(async move |this, cx| {
            let entry = job.await;
            this.update(cx, |w, cx| w.closed_entry_landed(ticket, entry, text, cx)).ok();
        })
        .detach();
    }

    fn closed_entry_landed(&mut self, ticket: usize, entry: (org_index::FileEntry, Arc<org_index::SourceFile>), text: Arc<str>, cx: &mut Context<Self>) {
        let (entry, source) = entry;
        if ticket != self.index_gen || self.indexed_version.contains_key(&self.root.join(&entry.rel_path)) {
            return; // a re-index started, or the file is open now and its buffer owns the entry
        }
        let (rel, title) = (entry.rel_path.clone(), crate::workspace::file_title(&entry));
        let Some(index) = self.index.as_mut() else { return };
        index.set_entry(entry);
        self.agenda = self.agenda.with_source_file(source);
        if let Some(corpus) = self.corpus.as_mut() {
            Arc::make_mut(corpus).set_file(&rel, &title, text.to_string());
        }
        self.rebuild_rows(cx);
        cx.notify();
    }
}
