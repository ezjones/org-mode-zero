//! The kill ring and the kill/yank/copy commands (plan 4, Task 12). A kill puts the raw bytes (folded and
//! concealed text included) in the ring and on the system clipboard.
use crate::edit::EditKind;
use crate::editor::{EditorEvent, OrgEditor};
use gpui_kit::*;
use org_core::Splice;
use std::ops::Range;

pub const MAX_KILLS: usize = 120;

/// What the last kill command left behind: a following kill at the same version and point is
/// "consecutive" and extends the ring head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chain {
    version: u64,
    point: usize,
}

/// The last yank: the yanked raw range, where the point ended, and the ring index inserted.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Yanked {
    range: Range<usize>,
    version: u64,
    index: usize,
}

/// The kill ring: at most `MAX_KILLS` entries, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KillRing {
    items: Vec<String>,
    chain: Option<Chain>,
    yanked: Option<Yanked>,
}

impl KillRing {
    pub fn entries(&self) -> Vec<&str> {
        self.items.iter().map(String::as_str).collect()
    }

    fn push(&mut self, s: String) {
        self.items.insert(0, s);
        self.items.truncate(MAX_KILLS);
    }
}

impl OrgEditor {
    fn to_clipboard(&self, cx: &mut Context<Self>) {
        if let Some(head) = self.kills.items.first() {
            cx.write_to_clipboard(ClipboardItem::new_string(head.clone()));
        }
    }

    /// Puts `text` on the kill ring and the clipboard, as a kill does (an undone arrival).
    pub(crate) fn keep_killed(&mut self, text: String, cx: &mut Context<Self>) {
        self.kills.push(text);
        self.kills.chain = None;
        self.to_clipboard(cx);
    }

    /// Kill the raw bytes `range`: ring, clipboard, delete. `backward` prepends to a consecutive kill.
    fn kill_range(&mut self, range: Range<usize>, backward: bool, cx: &mut Context<Self>) {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        if range.is_empty() {
            return;
        }
        let killed = self.document(cx).text[range.clone()].to_string();
        let consecutive = self.kills.chain == Some(Chain { version: self.version(cx), point: self.point() });
        if consecutive && !self.kills.items.is_empty() {
            let head = &mut self.kills.items[0];
            if backward {
                head.insert_str(0, &killed);
            } else {
                head.push_str(&killed);
            }
        } else {
            self.kills.push(killed);
        }
        self.to_clipboard(cx);
        let caret = range.start;
        if self.apply(vec![Splice { from: range.start, to: range.end, insert: String::new() }], caret, EditKind::Kill, cx) {
            self.kills.chain = Some(Chain { version: self.version(cx), point: self.point() });
        }
    }

    /// Run the invisible-edit guard on the points a kill of `range` touches.
    fn guard_range(&mut self, range: &Range<usize>, cx: &mut Context<Self>) -> bool {
        let mut places = vec![range.start, range.end.saturating_sub(1)];
        places.dedup();
        self.guard_hidden_at(places, cx)
    }

    pub(crate) fn cut(&mut self, cx: &mut Context<Self>) {
        match self.selection() {
            Some(r) => self.kill_range(r, false, cx),
            None => cx.emit(EditorEvent::Message("The mark is not active".into())),
        }
    }

    pub(crate) fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.selection() else {
            cx.emit(EditorEvent::Message("The mark is not active".into()));
            return;
        };
        let s = self.document(cx).text[r].to_string();
        self.kills.push(s);
        self.kills.chain = None;
        self.to_clipboard(cx);
        self.clear_mark(cx);
    }

    pub(crate) fn kill_line(&mut self, cx: &mut Context<Self>) {
        let p = self.point();
        let t = self.document(cx).text.as_str();
        let to = if t[p..].starts_with("\r\n") {
            p + 2
        } else if t[p..].starts_with('\n') {
            p + 1
        } else {
            t[p..].find(['\r', '\n']).map_or(t.len(), |i| p + i)
        };
        if self.guard_range(&(p..to), cx) {
            return;
        }
        self.kill_range(p..to, false, cx);
    }

    pub(crate) fn kill_word(&mut self, cx: &mut Context<Self>) {
        let p = self.point();
        let to = self.word_end(p, cx);
        if self.guard_range(&(p..to), cx) {
            return;
        }
        self.kill_range(p..to, false, cx);
    }

    pub(crate) fn backward_kill_word(&mut self, cx: &mut Context<Self>) {
        let p = self.point();
        let from = self.word_start(p, cx);
        if self.guard_range(&(from..p), cx) {
            return;
        }
        self.kill_range(from..p, true, cx);
    }

    pub(crate) fn open_line(&mut self, cx: &mut Context<Self>) {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        if self.guard_hidden(cx) {
            return;
        }
        let p = self.point();
        let nl = self.document(cx).newline().to_string();
        self.apply(vec![Splice { from: p, to: p, insert: nl }], p, EditKind::Op, cx);
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return;
        }
        if let Some(ext) = cx.read_from_clipboard().and_then(|i| i.text()) {
            if !ext.is_empty() && self.kills.items.first() != Some(&ext) {
                self.kills.push(ext);
            }
        }
        let Some(head) = self.kills.items.first().cloned() else {
            cx.emit(EditorEvent::Message("Kill ring is empty".into()));
            return;
        };
        let sel = self.selection();
        if sel.is_none() && self.guard_hidden(cx) {
            return;
        }
        let insert = crate::input::normalize_newlines(&head, self.document(cx).newline());
        let r = sel.unwrap_or(self.point()..self.point());
        let end = r.start + insert.len();
        let start = r.start;
        if self.apply(vec![Splice { from: r.start, to: r.end, insert }], end, EditKind::Yank, cx) {
            self.kills.chain = None;
            self.kills.yanked = Some(Yanked { range: start..end, version: self.version(cx), index: 0 });
        }
    }

    pub(crate) fn yank_pop(&mut self, cx: &mut Context<Self>) {
        let y = match self.kills.yanked.clone() {
            Some(y) if y.version == self.version(cx) && self.point() == y.range.end => y,
            _ => {
                cx.emit(EditorEvent::Message("Previous command was not a yank".into()));
                return;
            }
        };
        let n = self.kills.items.len();
        let index = (y.index + 1) % n;
        let insert = crate::input::normalize_newlines(&self.kills.items[index], self.document(cx).newline());
        let end = y.range.start + insert.len();
        let start = y.range.start;
        if self.apply(vec![Splice { from: y.range.start, to: y.range.end, insert }], end, EditKind::Yank, cx) {
            self.kills.yanked = Some(Yanked { range: start..end, version: self.version(cx), index });
        }
    }
}
