//! Text input: the platform input handler, Enter/Backspace/Delete (plan 4, Task 8b).
//! The handler's text window is the raw line holding the point; UTF-16 offsets count from its start
//! (the idea is GPUI's own `examples/input.rs`).
use crate::edit::EditKind;
use crate::editor::{EditorEvent, OrgEditor};
use gpui_kit::*;
use org_core::Splice;
use std::ops::Range;

/// Convert every line ending in `text` (`\r\n`, `\n`, lone `\r`) to `nl`.
pub fn normalize_newlines(text: &str, nl: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                out.push_str(nl);
            }
            '\n' => out.push_str(nl),
            c => out.push(c),
        }
    }
    out
}

/// UTF-16 offset of byte `b` in `s`.
pub(crate) fn utf16_of(s: &str, b: usize) -> usize {
    s[..b.min(s.len())].encode_utf16().count()
}

/// Byte offset of UTF-16 offset `u` in `s` (clamped to the end; never inside a char).
pub(crate) fn byte_of(s: &str, u: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n >= u {
            return i;
        }
        n += c.len_utf16();
    }
    s.len()
}

impl OrgEditor {
    pub(crate) fn newline(&mut self, cx: &mut Context<Self>) {
        if self.table_ret(cx) {
            return;
        }
        let nl = self.document(cx).newline();
        self.insert_at_point(nl, cx);
    }

    pub(crate) fn delete_backward(&mut self, cx: &mut Context<Self>) {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        if let Some(r) = self.selection() {
            self.apply(vec![Splice { from: r.start, to: r.end, insert: String::new() }], r.start, EditKind::DeleteBack, cx);
            return;
        }
        if self.guard_hidden(cx) {
            return;
        }
        let p = self.point();
        if p <= self.bom_len(cx) {
            return;
        }
        let t = self.document(cx).text.as_str();
        let from = if t[..p].ends_with("\r\n") { p - 2 } else { p - t[..p].chars().next_back().map_or(0, char::len_utf8) };
        self.apply(vec![Splice { from, to: p, insert: String::new() }], from, EditKind::DeleteBack, cx);
    }

    pub(crate) fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        if let Some(r) = self.selection() {
            self.apply(vec![Splice { from: r.start, to: r.end, insert: String::new() }], r.start, EditKind::DeleteForward, cx);
            return;
        }
        if self.guard_hidden(cx) {
            return;
        }
        let p = self.point();
        let t = self.document(cx).text.as_str();
        let to = if t[p..].starts_with("\r\n") { p + 2 } else { p + t[p..].chars().next().map_or(0, char::len_utf8) };
        if to == p {
            return;
        }
        self.apply(vec![Splice { from: p, to, insert: String::new() }], p, EditKind::DeleteForward, cx);
    }

    /// Replace the bytes `range` (in the whole text) with `new`: typing when it is a plain insert at the point.
    fn replace_bytes(&mut self, range: Range<usize>, new: &str, cx: &mut Context<Self>) {
        if range.is_empty() && range.start == self.point() {
            self.insert_at_point(new, cx);
            return;
        }
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        let insert = normalize_newlines(new, self.document(cx).newline());
        let caret = range.start + insert.len();
        self.apply(vec![Splice { from: range.start, to: range.end, insert }], caret, EditKind::Typing, cx);
    }
}

impl EntityInputHandler for OrgEditor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let w = self.point_line(cx);
        let line = &self.document(cx).text[w];
        let (a, b) = (byte_of(line, range.start), byte_of(line, range.end));
        let (a, b) = (a.min(b), b);
        *adjusted = Some(utf16_of(line, a)..utf16_of(line, b));
        Some(line[a..b].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let w = self.point_line(cx);
        let u = utf16_of(&self.document(cx).text[w.clone()], self.point() - w.start);
        Some(UTF16Selection { range: u..u, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_utf16(cx)
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.unmark(cx);
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        let m = window.modifiers();
        if !self.composing() && range.is_none() && ((m.control && !m.alt) || self.ctrl_key) {
            // The character of a ctrl chord (`C-t` as "t"), not typing.
            return;
        }
        if self.composing() {
            self.compose(range, new, None, cx);
            self.unmark(cx);
            return;
        }
        let w = self.point_line(cx);
        let bytes = match range {
            Some(r) => {
                let line = &self.document(cx).text[w.clone()];
                let (a, b) = (byte_of(line, r.start), byte_of(line, r.end));
                w.start + a.min(b)..w.start + b
            }
            None => self.point()..self.point(),
        };
        self.replace_bytes(bytes, new, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        sel: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compose(range, new, sel, cx);
    }

    fn bounds_for_range(&mut self, range: Range<usize>, _: Bounds<Pixels>, _: &mut Window, cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        self.range_bounds(range, cx)
    }

    fn character_index_for_point(&mut self, p: gpui_kit::Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) -> Option<usize> {
        self.index_for_point(p, cx)
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        let w = self.point_line(cx);
        let line = &self.document(cx).text[w.clone()];
        let p = w.start + byte_of(line, range.end);
        self.set_point(p, cx);
    }
}
