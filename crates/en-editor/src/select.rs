//! The mark, keyboard selection and word motion (plan 4, Task 10a). The selection is the range between
//! the mark and the point; any edit clears the mark (see `OrgEditor::apply`).
use crate::editor::{EditorEvent, OrgEditor};
use gpui_kit::*;
use std::ops::Range;

/// How the mark was set: `Command` by `set_mark` (survives unshifted motions), `Shift` by a shifted
/// motion (an unshifted motion clears it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Command,
    Shift,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

impl OrgEditor {
    /// The mark: its raw offset and kind.
    pub fn mark(&self) -> Option<(usize, MarkKind)> {
        self.mark
    }

    /// The selected raw byte range (hidden folded bytes included); None when empty.
    pub fn selection(&self) -> Option<Range<usize>> {
        let (m, _) = self.mark?;
        if self.quiet_mark == self.mark {
            return None;
        }
        let (a, b) = (m.min(self.point()), m.max(self.point()));
        (a < b).then_some(a..b)
    }

    pub(crate) fn clear_mark(&mut self, cx: &mut Context<Self>) {
        if self.mark.take().is_some() {
            cx.notify();
        }
    }

    /// An unshifted motion: a `Shift` mark ends, a `Command` mark is extended.
    pub(crate) fn plain_motion(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Context<Self>)) {
        if matches!(self.mark, Some((_, MarkKind::Shift))) {
            self.clear_mark(cx);
        }
        f(self, cx);
    }

    /// A shifted motion: with no mark, a `Shift` mark is set at the old point.
    pub(crate) fn shifted_motion(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Context<Self>)) {
        if self.mark.is_none() {
            self.mark = Some((self.point(), MarkKind::Shift));
        }
        f(self, cx);
        cx.notify();
    }

    pub(crate) fn set_mark_command(&mut self, cx: &mut Context<Self>) {
        match self.mark {
            Some((m, MarkKind::Command)) if m == self.point() => {
                self.mark = None;
                cx.emit(EditorEvent::Message("Mark deactivated".into()));
            }
            _ => {
                self.mark = Some((self.point(), MarkKind::Command));
                cx.emit(EditorEvent::Message("Mark set".into()));
            }
        }
        cx.notify();
    }

    pub(crate) fn exchange_point_and_mark(&mut self, cx: &mut Context<Self>) {
        let Some((m, kind)) = self.mark else {
            cx.emit(EditorEvent::Message("No mark set in this buffer".into()));
            return;
        };
        let old = self.point();
        self.move_to(m, cx);
        // The point may have been clamped; the mark takes the old point.
        self.mark = Some((old, kind));
    }

    pub(crate) fn keyboard_quit(&mut self, cx: &mut Context<Self>) {
        self.clear_mark(cx);
        cx.emit(EditorEvent::Message("Quit".into()));
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let n = self.document(cx).text.len();
        self.mark = Some((self.bom_len(cx), MarkKind::Shift));
        self.view_note_other(cx);
        self.move_to(n, cx);
    }

    /// Raw offset one word right of `from`: skip non-word characters, then the word.
    pub(crate) fn word_end(&self, from: usize, cx: &App) -> usize {
        let t = self.document(cx).text.as_str();
        let mut it = t[from..].char_indices().peekable();
        while it.next_if(|&(_, c)| !is_word(c)).is_some() {}
        while it.next_if(|&(_, c)| is_word(c)).is_some() {}
        it.peek().map_or(t.len(), |&(i, _)| from + i)
    }

    /// Raw offset one word left of `from`.
    pub(crate) fn word_start(&self, from: usize, cx: &App) -> usize {
        let t = self.document(cx).text.as_str();
        let mut it = t[..from].char_indices().rev().peekable();
        while it.next_if(|&(_, c)| !is_word(c)).is_some() {}
        while it.next_if(|&(_, c)| is_word(c)).is_some() {}
        it.peek().map_or(0, |&(i, c)| i + c.len_utf8()).max(self.bom_len(cx))
    }

    pub(crate) fn word_right(&mut self, cx: &mut Context<Self>) {
        self.view_note_other(cx);
        let p = self.word_end(self.point(), cx);
        self.move_to(p, cx);
    }

    pub(crate) fn word_left(&mut self, cx: &mut Context<Self>) {
        self.view_note_other(cx);
        let p = self.word_start(self.point(), cx);
        self.move_to(p, cx);
    }

    /// Select the word at `raw` (double click); nothing when `raw` is not on a word.
    pub(crate) fn select_word_at(&mut self, raw: usize, cx: &mut Context<Self>) {
        let t = self.document(cx).text.as_str();
        let start = t[..raw].char_indices().rev().take_while(|&(_, c)| is_word(c)).last().map_or(raw, |(i, _)| i);
        let end = t[raw..].char_indices().take_while(|&(_, c)| is_word(c)).last().map_or(raw, |(i, c)| raw + i + c.len_utf8());
        if start == end {
            self.clear_mark(cx);
            self.move_to(raw, cx);
            return;
        }
        self.mark = Some((start, MarkKind::Shift));
        self.move_to(end, cx);
        cx.notify();
    }
}
