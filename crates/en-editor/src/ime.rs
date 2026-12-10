//! IME composition (plan 4, Task 9): marked text lives in the document as it is typed
//! (`EditKind::Compose`); commit and cancel close it. Offsets in the handler are UTF-16 from the start of
//! the line holding the point (as in `input.rs`).
use crate::edit::EditKind;
use crate::editor::{EditorEvent, OrgEditor};
use crate::input::{byte_of, normalize_newlines, utf16_of};
use gpui_kit::*;
use org_core::Splice;
use std::ops::Range;

impl OrgEditor {
    /// An IME composition is open (autosave waits for it).
    pub fn composing(&self) -> bool {
        self.marked.is_some()
    }

    /// The marked range in UTF-16, relative to the point's line.
    pub(crate) fn marked_utf16(&self, cx: &App) -> Option<Range<usize>> {
        let m = self.marked.clone()?;
        let w = self.point_line(cx);
        let line = &self.document(cx).text[w.clone()];
        let rel = |b: usize| utf16_of(line, b.saturating_sub(w.start));
        Some(rel(m.start)..rel(m.end))
    }

    pub(crate) fn unmark(&mut self, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.close_group(cx);
            cx.notify();
        }
    }

    /// Replace `range` (UTF-16 in the point's line; default: the marked text, else the point) with `new`
    /// as a composition edit and mark it. `sel` places the caret inside the new text (UTF-16).
    pub(crate) fn compose(&mut self, range: Option<Range<usize>>, new: &str, sel: Option<Range<usize>>, cx: &mut Context<Self>) {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        if self.marked.is_none() && self.guard_hidden(cx) {
            return;
        }
        let target = match range {
            Some(r) => {
                let w = self.point_line(cx);
                let line = &self.document(cx).text[w.clone()];
                let (a, b) = (byte_of(line, r.start), byte_of(line, r.end));
                w.start + a.min(b)..w.start + b
            }
            None => self.marked.clone().unwrap_or(self.point()..self.point()),
        };
        let insert = normalize_newlines(new, self.document(cx).newline());
        let caret = target.start + sel.map_or(insert.len(), |s| byte_of(&insert, s.end));
        let end = target.start + insert.len();
        let start = target.start;
        let empty = insert.is_empty();
        if self.apply(vec![Splice { from: target.start, to: target.end, insert }], caret, EditKind::Compose, cx) {
            self.marked = (!empty).then_some(start..end);
        }
    }

    /// Screen bounds of the UTF-16 `range` on the caret's row (None when that row is not drawn).
    pub(crate) fn range_bounds(&mut self, range: Range<usize>, cx: &App) -> Option<Bounds<Pixels>> {
        let (origin, lh, lines) = self.drawn_caret_line()?;
        let line = self.caret_row_line(cx)?;
        let w = self.point_line(cx);
        let text = &self.document(cx).text[w.clone()];
        let at = |u: usize| line.display_of(w.start + byte_of(text, u)).min(line.text.len());
        let l = lines.first()?;
        let p = l.position_for_index(at(range.start), lh)?;
        let q = l.position_for_index(at(range.end), lh)?;
        let width = if q.y == p.y && q.x > p.x { q.x - p.x } else { px(2.) };
        Some(Bounds::new(point(origin.x + p.x, origin.y + p.y), size(width, lh)))
    }

    /// UTF-16 offset (in the point's line) of the character under window point `pt`, on the caret's row.
    pub(crate) fn index_for_point(&mut self, pt: Point<Pixels>, cx: &App) -> Option<usize> {
        let (origin, lh, lines) = self.drawn_caret_line()?;
        let line = self.caret_row_line(cx)?;
        let l = lines.first()?;
        let d = match l.closest_index_for_position(pt - origin, lh) {
            Ok(i) | Err(i) => i,
        };
        let w = self.point_line(cx);
        let raw = line.raw_of(d.min(line.text.len())).clamp(w.start, w.end);
        Some(utf16_of(&self.document(cx).text[w.clone()], raw - w.start))
    }
}
