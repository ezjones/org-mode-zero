//! List item, checkbox and bullet commands (plan 6, Task 9), and the motion events of a tick or a TODO
//! change. Every op is an `OpResult` from org-core, applied by `apply_op` as one undo step.
use crate::editor::{EditorEvent, OrgEditor};
use crate::motion::MotionEvent;
use gpui_kit::*;
use org_core::{
    heading_index_at, list_item_at, list_of, map_offset, Check, Defaults, Document, Item, LineContext, OpError,
    OpResult, Splice,
};
use std::path::PathBuf;

/// Whether every box of `group` (indices into `items`) is ticked, with at least one box.
fn group_done(items: &[Item], group: &[usize]) -> bool {
    let mut boxes = group.iter().map(|&i| items[i].check).filter(|c| *c != Check::None).peekable();
    boxes.peek().is_some() && boxes.all(|c| c == Check::Done)
}

/// The `[` of an item's checkbox, when it has one: after the bullet and an optional `[@n]` counter.
fn box_offset(text: &str, it: &Item) -> Option<usize> {
    if it.check == Check::None {
        return None;
    }
    let line_end = text[it.range.start..].find('\n').map_or(text.len(), |n| it.range.start + n);
    let line = &text[it.range.start..line_end];
    let mut at = line.len() - line.trim_start().len();
    at += line[at..].find(' ')? + 1;
    while line[at..].starts_with(' ') {
        at += 1;
    }
    if line[at..].starts_with("[@") {
        at += line[at..].find(']')? + 1;
        while line[at..].starts_with(' ') {
            at += 1;
        }
    }
    line[at..].starts_with('[').then_some(it.range.start + at)
}

/// `text` with the splices that lie inside `range` applied (offsets relative to the result).
fn apply_inside(text: &str, range: std::ops::Range<usize>, splices: &[Splice]) -> String {
    let mut out = text[range.clone()].to_string();
    let mut inside: Vec<&Splice> = splices.iter().filter(|s| s.from >= range.start && s.to <= range.end).collect();
    inside.sort_by_key(|s| std::cmp::Reverse((s.from, s.to)));
    for s in inside {
        out.replace_range(s.from - range.start..s.to - range.start, &s.insert);
    }
    out
}

/// The events of a tick that `r` performs on the item holding `point`: `CheckboxToggled` for its box, then
/// `ListFinished` once for the outermost parent whose boxes are now all ticked and were not before.
fn tick_events(doc: &Document, point: usize, r: &OpResult, file: PathBuf) -> Vec<MotionEvent> {
    let Some(lr) = list_item_at(doc, point) else { return Vec::new() };
    let items = &lr.items;
    let range = items[0].range.start..items[items.len() - 1].range.end;
    let after_text = apply_inside(&doc.text, range.clone(), &r.splices);
    let after_doc = Document::parse(after_text, &Defaults::default());
    let Some(after) = list_of(&after_doc, 0).filter(|a| a.len() == items.len()) else { return Vec::new() };
    let mut out = Vec::new();
    let i = lr.index;
    if let (Some(b), true) = (box_offset(&doc.text, &items[i]), items[i].check != after[i].check) {
        out.push(MotionEvent::CheckboxToggled { file: file.clone(), offset: map_offset(&r.splices, b), checked: after[i].check == Check::Done });
    }
    // Walk up: the group of siblings of `node`, then its parent's, ... then the list's top level.
    let mut finished: Option<usize> = None;
    let mut node = Some(i);
    while let Some(n) = node {
        let parent = items[n].parent;
        let group: Vec<usize> = match parent {
            Some(p) => items[p].children.clone(),
            None => (0..items.len()).filter(|&k| items[k].parent.is_none()).collect(),
        };
        if group_done(&after, &group) && !group_done(items, &group) {
            finished = Some(match parent {
                Some(p) => items[p].range.start,
                None => {
                    let owner = heading_index_at(&doc.outline, items[0].range.start);
                    match owner.map(|h| (h, &doc.outline.headlines[h])) {
                        Some((h, hl)) if !has_todo_child(doc, h) => hl.line_start,
                        _ => items[0].range.start,
                    }
                }
            });
        }
        node = parent;
    }
    if let Some(at) = finished {
        out.push(MotionEvent::ListFinished { file, offset: map_offset(&r.splices, at), from_user: true });
    }
    out
}

fn has_todo_child(doc: &Document, h: usize) -> bool {
    let mut c = doc.outline.headlines[h].first_child;
    while let Some(i) = c {
        if doc.outline.headlines[i].keyword.is_some() {
            return true;
        }
        c = doc.outline.headlines[i].next_sibling;
    }
    false
}

/// The events of heading `heading` changing its keyword to `to` by `splices` (plan 4's TODO path):
/// `TodoChanged`, then `ListFinished` for the parent when its keyworded children are now all done and were not.
pub fn todo_events(doc: &Document, heading: usize, to: Option<&str>, splices: &[Splice], file: PathBuf) -> Vec<MotionEvent> {
    let hs = &doc.outline.headlines;
    let Some(h) = hs.get(heading) else { return Vec::new() };
    let from = h.keyword.clone().and_then(|r| doc.text.get(r)).map(str::to_string);
    if from.as_deref() == to {
        return Vec::new();
    }
    let mut out = vec![MotionEvent::TodoChanged {
        file: file.clone(),
        offset: map_offset(splices, h.line_start),
        from: from.clone(),
        to: to.map(str::to_string),
    }];
    if let Some(p) = h.parent {
        let mut kids = Vec::new();
        let mut c = hs[p].first_child;
        while let Some(i) = c {
            kids.push(i);
            c = hs[i].next_sibling;
        }
        let state = |i: usize, new: bool| -> Option<bool> {
            let kw = if new && i == heading { to.map(str::to_string) } else { hs[i].keyword.clone().and_then(|r| doc.text.get(r)).map(str::to_string) };
            kw.map(|k| doc.settings.is_done(&k))
        };
        let done = |new: bool| {
            let s: Vec<bool> = kids.iter().filter_map(|&i| state(i, new)).collect();
            !s.is_empty() && s.iter().all(|d| *d)
        };
        if done(true) && !done(false) {
            out.push(MotionEvent::ListFinished { file, offset: map_offset(splices, hs[p].line_start), from_user: true });
        }
    }
    out
}

impl OrgEditor {
    fn on_item(&self, cx: &App) -> bool {
        matches!(self.line_context(cx), LineContext::ListItem(_))
    }

    fn run_op(&mut self, r: Result<OpResult, OpError>, with_ticks: bool, cx: &mut Context<Self>) {
        match r {
            Ok(op) => {
                let events = match (with_ticks, self.path(cx)) {
                    (true, Some(file)) => tick_events(self.document(cx), self.point, &op, file.clone()),
                    _ => Vec::new(),
                };
                self.apply_op(op, events, cx);
            }
            Err(e) => self.refuse(e, cx),
        }
    }

    /// `C-RET` (`with_box` false) and `C-S-RET` on an item: the next item, with a `[ ]` for the second.
    pub(crate) fn insert_list_item(&mut self, with_box: bool, cx: &mut Context<Self>) {
        let r = org_core::insert_item(self.document(cx), self.point, with_box);
        self.run_op(r, false, cx);
    }

    /// `M-←/→` (alone) and `M-S-←/→` (with its children) on an item.
    pub(crate) fn indent_list_item(&mut self, subtree: bool, out: bool, cx: &mut Context<Self>) {
        let r = org_core::indent_item(self.document(cx), self.point, subtree, out);
        self.run_op(r, false, cx);
    }

    /// `M-↑/↓` on an item: swap it, with its children, with the sibling above or below.
    pub(crate) fn move_list_item(&mut self, down: bool, cx: &mut Context<Self>) {
        let r = org_core::move_item(self.document(cx), self.point, down);
        self.run_op(r, false, cx);
    }

    /// `C-c C-c`: tick the box of an item, repairing boxes and cookies; in a table, realign it.
    pub(crate) fn ctrl_c_ctrl_c(&mut self, cx: &mut Context<Self>) {
        if self.role() == crate::role::Role::Capture {
            return cx.emit(EditorEvent::CaptureFinalize);
        }
        if !self.outline_writable(cx) {
            return;
        }
        if matches!(self.line_context(cx), LineContext::TableRow) {
            return self.table_realign(cx);
        }
        let r = org_core::toggle_checkbox(self.document(cx), self.point);
        self.run_op(r, true, cx);
    }

    /// `C-c C-x C-b` (`org-toggle-checkbox`): toggle the box of the item at point.
    pub(crate) fn toggle_checkbox_cmd(&mut self, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        if !self.on_item(cx) {
            return self.refuse(OpError::NotInList, cx);
        }
        let r = org_core::toggle_checkbox_item(self.document(cx), self.point, false);
        self.run_op(r, true, cx);
    }

    /// `C-c -`: cycle the list's bullet, or make a text line an item. On a table row it is the rule.
    pub(crate) fn ctrl_c_minus(&mut self, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        if matches!(self.line_context(cx), LineContext::TableRow) {
            return self.table_hline(cx);
        }
        let r = org_core::cycle_bullet(self.document(cx), self.point);
        self.run_op(r, false, cx);
    }

}
