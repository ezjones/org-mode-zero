use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;
use crate::outline::{heading_index_at, subtree_range};

pub fn insert_heading(doc: &Document, caret: usize) -> OpResult {
    insert_heading_with(doc, caret, "")
}

/// Insert an empty heading as `insert_heading` does, with `word` (and a space) after the stars.
///
/// This follows Org 9.7's `org-insert-heading` with `org-insert-heading-respect-content` and
/// `org-blank-before-new-entry` `auto`, step by step, on a scratch copy of the text; the splice is
/// the difference between the copy and the source. Newlines are the file's newline; Emacs sees
/// `\r\n` as one character.
fn insert_heading_with(doc: &Document, caret: usize, word: &str) -> OpResult {
    let o = &doc.outline;
    let start = if o.bom { 3 } else { 0 };
    let nl = doc.newline();
    let src = doc.text.as_str();
    let hidx = heading_index_at(o, caret);
    let stars = format!("{} ", "*".repeat(hidx.map_or(1, |i| o.headlines[i].level)));
    let blank = blank_before(doc, hidx);
    let mut buf = Buf { s: src.to_string(), pt: 0, start, nl };
    buf.pt = match hidx {
        Some(i) => o.headlines[i].subtree_end,
        None => o.preamble_end,
    };
    // At the end of a file without a final newline, make one.
    if !buf.bolp() {
        buf.insert(nl);
    }
    if hidx.is_none() {
        if blank && buf.pt > start {
            buf.insert(nl);
            buf.back();
        }
        if buf.pt < buf.s.len() && buf.pt > start {
            if buf.heading_at(buf.pt) {
                buf.insert(nl);
            }
            buf.back();
        }
    }
    if !(blank && buf.prev_line_empty()) {
        buf.empty_lines_before(usize::from(blank));
    }
    buf.insert(&stars);
    if !word.is_empty() {
        buf.insert(word);
        buf.insert(" ");
    }
    let caret_after = buf.pt;
    buf.insert(nl);
    buf.pt = caret_after;
    // Retain a blank line before the next heading.
    if blank {
        let eol = buf.line_end(buf.pt);
        if eol < buf.s.len() {
            let next = buf.after_newline(eol);
            if next < buf.s.len() && buf.heading_at(next) {
                buf.s.insert_str(next, nl);
            }
        }
    }
    OpResult { splices: vec![diff_splice(src, &buf.s)], caret: caret_after }
}

/// `org--blank-before-heading-p` for `auto`: whether an empty line should precede a new heading.
fn blank_before(doc: &Document, hidx: Option<usize>) -> bool {
    let o = &doc.outline;
    let start = if o.bom { 3 } else { 0 };
    let t = doc.text.as_str();
    let (hs, next) = match hidx {
        Some(i) => (o.headlines[i].line_start, o.headlines.get(i + 1).map(|h| h.line_start)),
        None => match o.headlines.first() {
            Some(h) => (h.line_start, o.headlines.get(1).map(|h| h.line_start)),
            None => return false,
        },
    };
    let b = Buf { s: String::new(), pt: 0, start, nl: "" };
    if hs > start {
        return b.line_before_empty(t, hs);
    }
    match next {
        Some(n) => b.line_before_empty(t, n),
        None => {
            // Point-max, after skipping spaces and tabs backward: only a bol counts.
            let trimmed = t.trim_end_matches([' ', '\t']);
            trimmed.ends_with('\n') && b.line_before_empty(t, trimmed.len())
        }
    }
}

/// A scratch text with a point, enough of an Emacs buffer for `org-insert-heading`.
struct Buf<'a> {
    s: String,
    pt: usize,
    start: usize,
    nl: &'a str,
}

impl Buf<'_> {
    fn bolp(&self) -> bool {
        self.pt == self.start || self.s.as_bytes()[self.pt - 1] == b'\n'
    }
    fn insert(&mut self, text: &str) {
        self.s.insert_str(self.pt, text);
        self.pt += text.len();
    }
    /// `backward-char`: one character, `\r\n` counts as one.
    fn back(&mut self) {
        let b = self.s.as_bytes();
        if self.pt >= 2 && b[self.pt - 1] == b'\n' && b[self.pt - 2] == b'\r' {
            self.pt -= 2;
        } else {
            self.pt -= 1;
            while !self.s.is_char_boundary(self.pt) {
                self.pt -= 1;
            }
        }
    }
    fn heading_at(&self, pos: usize) -> bool {
        let b = &self.s.as_bytes()[pos..];
        let n = b.iter().take_while(|c| **c == b'*').count();
        n > 0 && b.get(n) == Some(&b' ')
    }
    /// End of the line holding `pos`, before its `\r\n` or `\n`.
    fn line_end(&self, pos: usize) -> usize {
        let b = self.s.as_bytes();
        let mut e = b[pos..].iter().position(|c| *c == b'\n').map_or(b.len(), |i| pos + i);
        if e > pos && e < b.len() && b[e - 1] == b'\r' {
            e -= 1;
        }
        e
    }
    fn after_newline(&self, eol: usize) -> usize {
        let b = self.s.as_bytes();
        if b[eol] == b'\r' { eol + 2 } else { eol + 1 }
    }
    /// `org-previous-line-empty-p` at the point.
    fn prev_line_empty(&self) -> bool {
        let ls = self.s[..self.pt].rfind('\n').map_or(0, |i| i + 1);
        self.line_before_empty(&self.s, ls)
    }
    /// Whether the line before the line holding `pos` is blank (and `pos` is not at the buffer start).
    fn line_before_empty(&self, t: &str, pos: usize) -> bool {
        let ls = t[..pos].rfind('\n').map_or(0, |i| i + 1);
        if ls <= self.start {
            return false;
        }
        let prev_start = t[..ls - 1].rfind('\n').map_or(self.start, |i| (i + 1).max(self.start));
        t[prev_start..ls - 1].bytes().all(|c| matches!(c, b' ' | b'\t' | b'\r'))
    }
    /// `org-N-empty-lines-before-current`: exactly `n` empty lines before the point's line.
    fn empty_lines_before(&mut self, n: usize) {
        self.pt = self.s[..self.pt].rfind('\n').map_or(0, |i| i + 1).max(self.start);
        if self.pt > self.start {
            let b = self.s.as_bytes();
            let mut c = self.pt;
            while c > self.start && matches!(b[c - 1], b' ' | b'\r' | b'\t' | b'\n') {
                c -= 1;
            }
            let from = self.line_end(c);
            let to = self.pt - 1 - usize::from(self.pt >= 2 && b[self.pt - 2] == b'\r');
            if from < to {
                self.s.replace_range(from..to, "");
                self.pt -= to - from;
            }
        }
        let nl = self.nl;
        for _ in 0..n {
            self.insert(nl);
        }
    }
}

/// The one splice that turns `old` into `new`: the bytes between their common prefix and suffix,
/// never splitting a character or a `\r\n`.
fn diff_splice(old: &str, new: &str) -> Splice {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut p = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(p) || !new.is_char_boundary(p) || (p > 0 && a[p - 1] == b'\r') {
        p -= 1;
    }
    let max = a.len().min(b.len()) - p;
    let mut s = a.iter().rev().zip(b.iter().rev()).take(max).take_while(|(x, y)| x == y).count();
    while s > 0
        && (!old.is_char_boundary(a.len() - s) || !new.is_char_boundary(b.len() - s) || (a[a.len() - s] == b'\n' && a.len() - s > 0 && a[a.len() - s - 1] == b'\r'))
    {
        s -= 1;
    }
    Splice { from: p, to: a.len() - s, insert: new[p..b.len() - s].to_string() }
}

/// `insert_heading` with the TODO keyword that starts the sequence of the current heading's
/// keyword (else the first sequence's first active keyword).
pub fn insert_todo_heading(doc: &Document, caret: usize) -> Result<OpResult, OpError> {
    let current = heading_index_at(&doc.outline, caret)
        .and_then(|i| doc.outline.headlines[i].keyword.clone())
        .and_then(|r| doc.settings.seq_of(&doc.text[r]));
    let kw = current
        .and_then(|s| s.active.first())
        .or_else(|| doc.settings.todo.iter().find_map(|s| s.active.first()))
        .ok_or(OpError::NoTodoKeywords)?;
    Ok(insert_heading_with(doc, caret, kw))
}

pub fn delete_subtree(doc: &Document, caret: usize) -> Result<OpResult, OpError> {
    let idx = heading_index_at(&doc.outline, caret).ok_or(OpError::NotOnHeading)?;
    let r = subtree_range(&doc.outline, idx);
    let caret = r.start;
    Ok(OpResult { splices: vec![Splice { from: r.start, to: r.end, insert: String::new() }], caret })
}
