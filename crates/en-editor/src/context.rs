//! The line kind under the caret, and the one door for plan 6 ops (Task 8).
use crate::edit::EditKind;
use crate::editor::{EditorEvent, OrgEditor};
use crate::motion::MotionEvent;
use gpui_kit::*;
use org_core::{context_at, LineContext, OpResult};

impl OrgEditor {
    /// The kind of the caret's line (`org_core::context_at`), cached per version and caret line.
    pub fn line_context(&self, cx: &App) -> LineContext {
        let line = self.lines(cx).line_at(self.point);
        if let Some((v, l, c)) = self.ctx_cache.get() {
            if v == self.version(cx) && l == line {
                return c;
            }
        }
        let c = context_at(self.document(cx), self.point);
        self.ctx_cache.set(Some((self.version(cx), line, c)));
        c
    }

    /// Apply an op's result as one undo step (`EditKind::Op`). Splices outside a narrowed range are dropped,
    /// with the events naming text outside it; the caret is set and folds hiding it are revealed; then
    /// `events` go out (offsets in the new text), only when the editor has a path. Refused (false) when
    /// read-only or when nothing is left to apply.
    pub fn apply_op(&mut self, r: OpResult, events: Vec<MotionEvent>, cx: &mut Context<Self>) -> bool {
        let mut caret = r.caret;
        let mut events = events;
        let total = r.splices.len();
        let splices: Vec<_> = r.splices.into_iter().filter(|s| self.splice_inside_narrowing(s, cx)).collect();
        if let Some(range) = self.view.narrowed() {
            if splices.len() != total {
                let delta: isize = splices.iter().map(|s| s.insert.len() as isize - (s.to - s.from) as isize).sum();
                let end = (range.end as isize + delta).max(range.start as isize) as usize;
                events.retain(|e| e.offset().is_none_or(|o| o >= range.start && o <= end));
                caret = caret.clamp(range.start, end);
            }
        }
        if splices.is_empty() {
            return false;
        }
        if !self.apply(splices, caret, EditKind::Op, cx) {
            return false;
        }
        // `apply` lifted the point to the row hiding it: unfold toward the op's own caret, then go there.
        if let Some(ch) = self.view.reveal(self.document(cx), self.lines(cx), caret) {
            self.list.splice(ch.old, ch.new_len);
            self.move_to(caret, cx);
            cx.emit(EditorEvent::ViewChanged);
        }
        if self.path(cx).is_some() {
            self.note_list_fx(&events, cx);
            for e in events {
                cx.emit(e);
            }
        }
        true
    }
}
