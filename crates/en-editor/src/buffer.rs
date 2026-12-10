//! The state of one open file, apart from any view of it (plan 10, Task 1): text, line table,
//! defaults, version, undo history, saved point, read-only and path.
use crate::edit::EditKind;
use crate::editor::OrgEditor;
use crate::undo::{Entry, UndoStack};
use gpui_kit::{App, EventEmitter, WeakEntity};
use org_core::{Defaults, Document, Splice};
use org_view::Lines;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buffer {
    doc: Document,
    lines: Lines,
    defaults: Defaults,
    version: u64,
    undo: UndoStack,
    read_only: bool,
    path: Option<PathBuf>,
    last_change: Option<Change>,
    /// The last `edit` put its caret on top of the undo stack (`set_last_after` may correct it).
    recorded: bool,
    /// Every view of this buffer; dropped ones are pruned on the next edit.
    views: Vec<WeakEntity<OrgEditor>>,
}

/// What one edit did, for every view of the buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The buffer's version after the edit.
    pub version: u64,
    /// Sorted by `(from, to)`, as applied.
    pub splices: Vec<Splice>,
    pub reparse: org_core::Reparse,
    pub lines: org_view::LinesChange,
    /// The view's entity id (`as_u64`).
    pub origin: u64,
    /// `apply_moved`'s `MoveOp.moved`; empty for any other edit.
    pub moved: Vec<org_core::Moved>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BufferEvent {
    /// Tabs re-render their titles.
    Saved,
    PathChanged,
    /// Emitted once per edit; `heads_changed` when headings or their levels changed.
    Edited { heads_changed: bool },
}

impl EventEmitter<BufferEvent> for Buffer {}

impl Buffer {
    pub fn new(doc: Document, path: Option<PathBuf>, defaults: Defaults) -> Buffer {
        let lines = org_view::classify(&doc);
        Buffer {
            doc,
            lines,
            defaults,
            version: 0,
            undo: Default::default(),
            read_only: false,
            path,
            last_change: None,
            recorded: false,
            views: Vec::new(),
        }
    }

    /// Live views of this buffer.
    pub fn view_count(&self) -> usize {
        self.views.iter().filter(|v| v.upgrade().is_some()).count()
    }

    /// Any live view has marked text. Reads the views, so never call it from inside a view's update.
    pub fn composing(&self, cx: &App) -> bool {
        self.views.iter().filter_map(|v| v.upgrade()).any(|v| v.read(cx).composing())
    }

    pub(crate) fn add_view(&mut self, view: WeakEntity<OrgEditor>) {
        self.views.push(view);
    }

    /// Every registered view, as a copy and without pruning: one still being built in `cx.new` stays listed.
    pub(crate) fn views(&self) -> Vec<WeakEntity<OrgEditor>> {
        self.views.clone()
    }

    /// The live views, as a copy: the caller updates them without holding the buffer.
    pub(crate) fn live_views(&mut self) -> Vec<WeakEntity<OrgEditor>> {
        self.views.retain(|v| v.upgrade().is_some());
        self.views.clone()
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn text(&self) -> &str {
        &self.doc.text
    }

    pub fn lines(&self) -> &Lines {
        &self.lines
    }

    pub fn defaults(&self) -> &Defaults {
        &self.defaults
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// The top undo entry's id, or 0.
    pub fn state_id(&self) -> u64 {
        self.undo.state_id()
    }

    pub fn is_dirty(&self) -> bool {
        self.state_id() != self.undo.saved
    }

    pub fn can_undo(&self) -> bool {
        self.undo.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.undo.can_redo()
    }

    /// Entries on the undo stack (test accessor).
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Apply `splices` and record them for undo (Undo/Redo kinds record nothing). `before` and
    /// `after` are carets; `after` is recorded as given.
    pub fn edit(&mut self, mut splices: Vec<Splice>, kind: EditKind, origin: u64, before: usize, after: usize) -> Change {
        splices.sort_by_key(|s| (s.from, s.to));
        self.recorded = !matches!(kind, EditKind::Undo | EditKind::Redo);
        let inverse = self.recorded.then(|| UndoStack::inverse_of(&self.doc.text, &splices));
        let reparse = self.doc.edit(&splices, &self.defaults);
        let lines = self.lines.apply(&self.doc, &reparse);
        self.version += 1;
        if let Some(inverse) = inverse {
            self.undo.record(splices.clone(), inverse, before, after, kind, origin);
        }
        let change = Change { version: self.version, splices, reparse, lines, origin, moved: Vec::new() };
        self.last_change = Some(change.clone());
        change
    }

    /// Records on the last `Change` the headings the edit moved.
    pub(crate) fn set_last_moved(&mut self, moved: Vec<org_core::Moved>) {
        if let Some(ch) = &mut self.last_change {
            ch.moved = moved;
        }
    }

    /// Whether the top undo entry still takes merges.
    pub(crate) fn group_open(&self) -> bool {
        self.undo.is_open()
    }

    pub(crate) fn set_group_open(&mut self, on: bool) {
        self.undo.set_open(on);
    }

    pub(crate) fn close_group(&mut self) {
        self.undo.close();
    }

    pub(crate) fn peek_step(&self, back: bool) -> Option<&Entry> {
        self.undo.peek(back)
    }

    pub(crate) fn commit_step(&mut self, e: Entry, back: bool) {
        self.undo.commit(e, back);
    }

    pub(crate) fn set_note(&mut self, note: String) {
        self.undo.set_note(note);
    }

    /// New defaults: re-parse the current text with them. Returns the old document, as `swap` does.
    pub(crate) fn set_defaults(&mut self, d: Defaults) -> Document {
        let doc = Document::parse(self.doc.text.clone(), &d);
        self.defaults = d;
        self.swap(doc, false)
    }

    /// The origin view calls this after its own clamp, so the recorded `after` stays the clamped
    /// caret. Does nothing when the last edit recorded nothing.
    pub fn set_last_after(&mut self, p: usize) {
        if self.recorded {
            self.undo.set_after(p);
        }
    }

    /// The last edit's `Change`; `None` before any edit and after a `swap`.
    pub fn last_change(&self) -> Option<&Change> {
        self.last_change.as_ref()
    }

    /// Replace the document. `clear_undo`: a reload (history cleared, saved id 0); false: a re-parse
    /// with new defaults. Returns the old document for the views to carry their folds from.
    pub fn swap(&mut self, doc: Document, clear_undo: bool) -> Document {
        if !clear_undo {
            debug_assert_eq!(doc.text, self.doc.text, "a re-parse keeps the text");
        }
        if clear_undo {
            self.undo.clear();
            self.undo.saved = 0;
        } else {
            self.undo.close();
        }
        let old = std::mem::replace(&mut self.doc, doc);
        self.lines = org_view::classify(&self.doc);
        self.version += 1;
        self.last_change = None;
        self.recorded = false;
        old
    }

    /// The text at state `id` is on disk; later edits start a new group.
    pub fn mark_saved(&mut self, id: u64) {
        self.undo.saved = id;
        self.undo.close();
    }

    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
    }

    pub fn set_path(&mut self, p: PathBuf) {
        self.path = Some(p);
    }
}

/// Where a view's offset `p` lands after `splices`: like `org_core::map_offset`, except that an
/// insert exactly at `p` leaves `p` before it (an Emacs window-point).
pub fn map_view_point(splices: &[Splice], p: usize) -> usize {
    let others: Vec<Splice> = splices.iter().filter(|s| !(s.from == p && s.to == p)).cloned().collect();
    org_core::map_offset(&others, p)
}
