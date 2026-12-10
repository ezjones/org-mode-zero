//! Undo and redo (plan 4, Task 11): every edit through `apply` records its splices and their inverse;
//! typing, deletes and compositions merge into the open entry; a `u64` id per entry tracks the saved point.
use crate::edit::EditKind;
use crate::editor::OrgEditor;
use gpui_kit::*;
use org_core::Splice;

/// Stored splice text (forward and inverse) above this drops the oldest entries.
pub const UNDO_LIMIT_BYTES: usize = 2_080_000;
/// A merged group holds at most this many characters.
const GROUP_CHARS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    splices: Vec<Splice>,
    inverse: Vec<Splice>,
    before: usize,
    after: usize,
    kind: EditKind,
    id: u64,
    /// An `Arrival`'s echo when it is undone.
    note: Option<String>,
    /// The view that made the edit; only its own next edit merges in.
    origin: u64,
}

impl Entry {
    fn bytes(&self) -> usize {
        self.splices.iter().chain(&self.inverse).map(|s| s.insert.len()).sum()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UndoStack {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// The top entry still takes merges.
    open: bool,
    next_id: u64,
    pub(crate) saved: u64,
    bytes: usize,
}

impl UndoStack {
    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn set_open(&mut self, on: bool) {
        self.open = on;
    }

    /// The entry the next undo (`back`) or redo takes; `commit` moves it once it has been applied.
    pub(crate) fn peek(&self, back: bool) -> Option<&Entry> {
        if back { self.undo.last() } else { self.redo.last() }
    }

    /// Move `e`, the applied `peek(back)` entry, to the other side.
    pub(crate) fn commit(&mut self, e: Entry, back: bool) {
        if back {
            self.undo.pop();
            self.redo.push(e);
        } else {
            self.redo.pop();
            self.undo.push(e);
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Entries on the undo side.
    pub(crate) fn len(&self) -> usize {
        self.undo.len()
    }

    /// The top entry's id, or 0.
    pub(crate) fn state_id(&self) -> u64 {
        self.undo.last().map_or(0, |e| e.id)
    }

    /// Forget all undo and redo history; the saved id is the caller's to reset.
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.bytes = 0;
        self.open = false;
    }

    /// Corrects the caret the newest entry leaves behind.
    pub(crate) fn set_after(&mut self, p: usize) {
        if let Some(top) = self.undo.last_mut() {
            top.after = p;
        }
    }

    fn fresh_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The inverse of `splices` (applied together to `text`), in the coordinates of the edited text.
    pub(crate) fn inverse_of(text: &str, splices: &[Splice]) -> Vec<Splice> {
        let mut sorted: Vec<&Splice> = splices.iter().collect();
        sorted.sort_by_key(|s| (s.from, s.to));
        let mut delta = 0isize;
        let mut out = Vec::with_capacity(sorted.len());
        for s in sorted {
            let from = (s.from as isize + delta) as usize;
            out.push(Splice { from, to: from + s.insert.len(), insert: text[s.from..s.to].to_string() });
            delta += s.insert.len() as isize - (s.to - s.from) as isize;
        }
        out
    }

    /// Record an edit already applied. `inverse` is computed against the text before it.
    pub(crate) fn record(&mut self, splices: Vec<Splice>, inverse: Vec<Splice>, before: usize, after: usize, kind: EditKind, origin: u64) {
        self.redo.clear();
        let mergeable = matches!(kind, EditKind::Typing | EditKind::DeleteBack | EditKind::DeleteForward | EditKind::Compose);
        if self.open && mergeable {
            let id = self.fresh_id();
            if let Some(top) = self.undo.last_mut() {
                if top.origin == origin && top.kind == kind && (before == top.after || kind == EditKind::Compose) {
                    if let Some((f, i)) = merge(top, &splices, &inverse, kind) {
                        let old = top.bytes();
                        top.splices = vec![f];
                        top.inverse = vec![i];
                        top.after = after;
                        top.id = id;
                        self.bytes = self.bytes - old + top.bytes();
                        self.trim();
                        return;
                    }
                }
            }
        }
        let id = self.fresh_id();
        let e = Entry { splices, inverse, before, after, kind, id, note: None, origin };
        self.bytes += e.bytes();
        self.undo.push(e);
        self.open = mergeable;
        self.trim();
    }

    /// Sets the note of the newest entry (an arrival's).
    pub(crate) fn set_note(&mut self, note: String) {
        if let Some(top) = self.undo.last_mut() {
            top.note = Some(note);
        }
    }

    fn trim(&mut self) {
        while self.bytes > UNDO_LIMIT_BYTES && self.undo.len() > 1 {
            let e = self.undo.remove(0);
            self.bytes -= e.bytes();
            // The state the dropped entry led to (or the empty start) can no longer be reached by undo.
            if self.saved == 0 || self.saved == e.id {
                self.saved = u64::MAX;
            }
        }
    }
}

/// Merge the new edit (`s`, with `inv` against the text it replaced) into `top`, when it continues it.
fn merge(top: &Entry, s: &[Splice], inv: &[Splice], kind: EditKind) -> Option<(Splice, Splice)> {
    let ([f1], [i1], [n], [ni]) = (top.splices.as_slice(), top.inverse.as_slice(), s, inv) else {
        return None;
    };
    let (a, b) = (f1.from, f1.to);
    let chars = |t: &str| t.chars().count();
    match kind {
        EditKind::Typing => {
            let pure = a == b && n.from == n.to && n.to == a + f1.insert.len();
            if !pure || n.insert.contains('\n') || chars(&f1.insert) + chars(&n.insert) > GROUP_CHARS {
                return None;
            }
            let text = format!("{}{}", f1.insert, n.insert);
            let end = a + text.len();
            Some((Splice { from: a, to: a, insert: text }, Splice { from: a, to: end, insert: String::new() }))
        }
        EditKind::DeleteBack | EditKind::DeleteForward => {
            if !f1.insert.is_empty() || !n.insert.is_empty() || chars(&i1.insert) + chars(&ni.insert) > GROUP_CHARS {
                return None;
            }
            if kind == EditKind::DeleteBack && n.to == a {
                let old = format!("{}{}", ni.insert, i1.insert);
                Some((Splice { from: n.from, to: b, insert: String::new() }, Splice { from: n.from, to: n.from, insert: old }))
            } else if kind == EditKind::DeleteForward && n.from == a {
                let old = format!("{}{}", i1.insert, ni.insert);
                Some((
                    Splice { from: a, to: b + (n.to - n.from), insert: String::new() },
                    Splice { from: a, to: a, insert: old },
                ))
            } else {
                None
            }
        }
        EditKind::Compose => {
            let end = a + f1.insert.len();
            if n.from < a || n.to > end {
                return None;
            }
            let x = &f1.insert;
            let text = format!("{}{}{}", &x[..n.from - a], n.insert, &x[n.to - a..]);
            let new_end = a + text.len();
            Some((Splice { from: a, to: b, insert: text }, Splice { from: a, to: new_end, insert: i1.insert.clone() }))
        }
        _ => None,
    }
}

impl OrgEditor {
    pub fn can_undo(&self, cx: &App) -> bool {
        self.buffer.read(cx).can_undo()
    }

    pub fn can_redo(&self, cx: &App) -> bool {
        self.buffer.read(cx).can_redo()
    }

    /// The top entry's id, or 0.
    pub fn state_id(&self, cx: &App) -> u64 {
        self.buffer.read(cx).state_id()
    }

    /// The text at state `id` is on disk; later edits start a new group.
    pub fn mark_saved(&mut self, id: u64, cx: &mut Context<Self>) {
        self.buffer.update(cx, |b, cx| {
            b.mark_saved(id);
            cx.emit(crate::buffer::BufferEvent::Saved);
        });
        cx.notify();
    }

    pub fn is_dirty(&self, cx: &App) -> bool {
        self.buffer.read(cx).is_dirty()
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        self.step(true, cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        self.step(false, cx);
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        self.close_group(cx);
        let Some(e) = self.buffer.read(cx).peek_step(back).cloned() else {
            cx.emit(crate::EditorEvent::Message(if back { "No further undo information" } else { "Nothing to redo" }.into()));
            return;
        };
        let (splices, caret, kind) = if back {
            (e.inverse.clone(), e.before, EditKind::Undo)
        } else {
            (e.splices.clone(), e.after, EditKind::Redo)
        };
        let first = splices.iter().map(|s| s.from).min().unwrap_or(caret);
        if !self.apply(splices, caret, kind, cx) {
            return;
        }
        let arrival = (back && e.kind == EditKind::Arrival).then(|| (e.splices.iter().map(|s| s.insert.as_str()).collect::<String>(), e.note.clone()));
        self.buffer.update(cx, |b, _| b.commit_step(e, back));
        self.show_point(first, 0.3, cx);
        self.set_point(caret, cx);
        if let Some((removed, note)) = arrival {
            // The only copy of an arrived subtree may be this one: keep it as a kill does.
            self.keep_killed(removed, cx);
            if let Some(n) = note {
                cx.emit(crate::EditorEvent::Message(n));
            }
        }
    }
}
