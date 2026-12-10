//! Incremental find core (plan 4, Task 13a): smart-case search, match count, reveal and cancel.
use crate::editor::{EditorEvent, OrgEditor, ViewState};
use crate::select::MarkKind;
use gpui_kit::*;
use std::ops::Range;

/// Smart case: a query with an uppercase character is case sensitive.
pub fn case_sensitive(query: &str) -> bool {
    query.chars().any(char::is_uppercase)
}

/// End of a match of `q` (already lowercased chars) at `i`, comparing per-char lowercase.
fn fold_match_at(text: &str, i: usize, q: &[char]) -> Option<usize> {
    let mut it = text[i..].char_indices();
    let mut qi = 0;
    let mut end = i;
    while qi < q.len() {
        let (o, c) = it.next()?;
        for l in c.to_lowercase() {
            if q.get(qi) != Some(&l) {
                return None;
            }
            qi += 1;
        }
        end = i + o + c.len_utf8();
    }
    Some(end)
}

fn ascii_at(hay: &[u8], i: usize, q: &[u8]) -> bool {
    hay.len() >= i + q.len() && hay[i..i + q.len()].eq_ignore_ascii_case(q)
}

/// The first match at or after `from` (forward) or the last one ending at or before `from` (backward).
/// ASCII case folding by bytes for an ASCII, case-insensitive query; per-char lowercase otherwise.
pub fn find_in(text: &str, query: &str, from: usize, forward: bool) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let mut from = from.min(text.len());
    if forward {
        while !text.is_char_boundary(from) {
            from += 1;
        }
    } else {
        while !text.is_char_boundary(from) {
            from -= 1;
        }
    }
    if case_sensitive(query) {
        return if forward {
            text[from..].find(query).map(|i| from + i..from + i + query.len())
        } else {
            text[..from].rfind(query).map(|i| i..i + query.len())
        };
    }
    if query.is_ascii() {
        let (h, q) = (text.as_bytes(), query.as_bytes());
        let n = q.len();
        return if forward {
            (from..=h.len().checked_sub(n)?).find(|&i| ascii_at(h, i, q)).map(|i| i..i + n)
        } else {
            let last = from.checked_sub(n)?;
            (0..=last).rev().find(|&i| ascii_at(h, i, q)).map(|i| i..i + n)
        };
    }
    let q: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if forward {
        text[from..].char_indices().find_map(|(o, _)| fold_match_at(text, from + o, &q).map(|e| from + o..e))
    } else {
        text[..from]
            .char_indices()
            .rev()
            .find_map(|(i, _)| fold_match_at(&text[..from], i, &q).map(|e| i..e))
    }
}

/// Every match, in order, without overlap.
pub(crate) fn all_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut v = Vec::new();
    let mut at = 0;
    while let Some(r) = find_in(text, query, at, true) {
        at = r.end;
        v.push(r);
    }
    v
}

/// The 1-based index of the match starting at `at` (None when none does), and the match total.
pub fn count(text: &str, query: &str, at: usize) -> (Option<usize>, usize) {
    let m = all_matches(text, query);
    (m.iter().position(|r| r.start == at).map(|i| i + 1), m.len())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindStatus {
    /// 1-based index of the current match.
    pub current: Option<usize>,
    pub total: usize,
    pub wrapped: bool,
    pub failing: bool,
}

/// An open find: where it began and what it has found.
pub(crate) struct FindState {
    pub(crate) saved: ViewState,
    start: usize,
    forward: bool,
    query: String,
    matches: Vec<Range<usize>>,
    cur: Option<usize>,
    failing: bool,
}

impl OrgEditor {
    pub fn find_begin(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.find = Some(FindState {
            saved: self.view_state(cx),
            start: self.point(),
            forward,
            query: String::new(),
            matches: Vec::new(),
            cur: None,
            failing: false,
        });
        self.set_marks(Vec::new(), cx);
    }

    fn find_status(&self, wrapped: bool) -> FindStatus {
        let Some(f) = &self.find else { return FindStatus { current: None, total: 0, wrapped, failing: false } };
        FindStatus { current: f.cur.map(|i| i + 1), total: f.matches.len(), wrapped, failing: f.failing }
    }

    /// Land on match `i`: reveal it, point after it (forward) or at its start (backward).
    fn find_land(&mut self, i: usize, forward: bool, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else { return };
        let r = f.matches[i].clone();
        f.cur = Some(i);
        f.failing = false;
        self.reveal_point(if forward { r.end } else { r.start }, 1. / 3., cx);
        cx.notify();
    }

    pub fn find_update(&mut self, query: &str, cx: &mut Context<Self>) -> FindStatus {
        let Some(f) = &self.find else { return self.find_status(false) };
        let (start, forward) = (f.start, f.forward);
        let matches = crate::find::all_matches(&self.document(cx).text, query);
        let hit = find_in(&self.document(cx).text, query, start, forward);
        let idx = hit.and_then(|h| matches.iter().position(|m| m.start >= h.start));
        let f = self.find.as_mut().unwrap();
        f.query = query.to_string();
        f.matches = matches.clone();
        f.cur = None;
        f.failing = idx.is_none() && !query.is_empty();
        self.set_marks(matches, cx);
        if let Some(i) = idx {
            self.find_land(i, forward, cx);
        }
        self.find_status(false)
    }

    pub fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) -> FindStatus {
        let Some(f) = &self.find else { return self.find_status(false) };
        if f.matches.is_empty() {
            return self.find_status(false);
        }
        let n = f.matches.len();
        if f.failing {
            let i = if forward { 0 } else { n - 1 };
            self.find.as_mut().unwrap().forward = forward;
            self.find_land(i, forward, cx);
            return self.find_status(true);
        }
        let point = self.point();
        let f = self.find.as_mut().unwrap();
        f.forward = forward;
        let next = match (f.cur, forward) {
            (Some(i), true) => (i + 1 < n).then_some(i + 1),
            (Some(i), false) => i.checked_sub(1),
            (None, true) => f.matches.iter().position(|m| m.start >= point),
            (None, false) => f.matches.iter().rposition(|m| m.end <= point),
        };
        match next {
            Some(i) => self.find_land(i, forward, cx),
            None => {
                self.find.as_mut().unwrap().failing = true;
                cx.emit(EditorEvent::Message("Failing search".into()));
                cx.notify();
            }
        }
        self.find_status(false)
    }

    pub fn find_end(&mut self, accept: bool, cx: &mut Context<Self>) {
        let Some(f) = self.find.take() else { return };
        self.set_marks(Vec::new(), cx);
        if accept {
            // Emacs's "Mark saved where search started": set, but not active.
            self.mark = Some((f.start, MarkKind::Command));
            self.quiet_mark = self.mark;
            cx.emit(EditorEvent::Message("Mark saved where search started".into()));
        } else {
            self.restore_view_state(f.saved, cx);
        }
        cx.notify();
    }
}

impl FindState {
    pub(crate) fn current_range(&self) -> Option<Range<usize>> {
        self.cur.map(|i| self.matches[i].clone())
    }
}
