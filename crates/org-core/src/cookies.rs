//! Checkboxes and statistics cookies: tick a box, keep `[-]`, `[n/m]` and `[n%]` right.
//!
//! Follows Org 9.7 (`org-ctrl-c-ctrl-c` on an item, `org-toggle-checkbox`, `org-list-struct-fix-box`,
//! `org-update-checkbox-count`), checked by the Emacs 30.2 goldens. The states are worked out in
//! memory and counted from there; every change is a `Splice` over the original text (a box
//! character, a cookie) and nothing outside the entry holding the caret is touched.
use crate::document::Document;
use crate::drawer::line_bounds;
use crate::list::{Check, EntryScan, Item, find_cookie, item_layout, item_of_line, line_index, scan_entry};
use crate::list_ops::map_caret;
use crate::ops::{OpError, OpResult, Splice};
use crate::outline::heading_index_at;
use crate::scan::bom_len;

type Counts = (usize, usize);

fn box_char(c: Check) -> &'static str {
    match c {
        Check::Done => "X",
        Check::Partial => "-",
        _ => " ",
    }
}

/// `org-list-struct-fix-box`: every item with a box and boxed children takes its state from them,
/// deepest first. Children come after their parent in `items`, so a reverse pass is deepest first.
fn fix_boxes(items: &[Item], st: &mut [Check]) {
    for i in (0..items.len()).rev() {
        if st[i] == Check::None {
            continue;
        }
        let kids: Vec<Check> = items[i].children.iter().map(|&c| st[c]).filter(|&c| c != Check::None).collect();
        if kids.is_empty() {
            continue;
        }
        let has = |c| kids.contains(&c);
        st[i] = if has(Check::Empty) && has(Check::Done) || has(Check::Partial) {
            Check::Partial
        } else if has(Check::Done) {
            Check::Done
        } else {
            Check::Empty
        };
    }
}

fn count_children(items: &[Item], st: &[Check], i: usize) -> Counts {
    let boxed: Vec<Check> = items[i].children.iter().map(|&c| st[c]).filter(|&c| c != Check::None).collect();
    (boxed.iter().filter(|&&c| c == Check::Done).count(), boxed.len())
}

/// Top-level boxed items of every list of the entry (Org's default hierarchical statistics).
fn count_entry(scan: &EntryScan, states: &[Vec<Check>]) -> Counts {
    let (mut done, mut all) = (0, 0);
    for (list, st) in scan.lists.iter().zip(states) {
        for (it, &c) in list.iter().zip(st) {
            if it.parent.is_none() && c != Check::None {
                all += 1;
                done += usize::from(c == Check::Done);
            }
        }
    }
    (done, all)
}

fn cookie_text(old: &str, (done, total): Counts) -> String {
    if old.ends_with("%]") {
        format!("[{}%]", done * 100 / total.max(1))
    } else {
        format!("[{done}/{total}]")
    }
}

/// Rewrite every cookie in `text[from..end]` that does not already show `counts`.
fn rewrite_line(text: &str, from: usize, end: usize, counts: Counts, out: &mut Vec<Splice>) {
    let mut at = from;
    while at < end {
        let Some(r) = find_cookie(text, at, end) else { break };
        let new = cookie_text(&text[r.clone()], counts);
        if new != text[r.clone()] {
            out.push(Splice { from: r.start, to: r.end, insert: new });
        }
        at = r.end;
    }
}

fn states_of(scan: &EntryScan) -> Vec<Vec<Check>> {
    scan.lists.iter().map(|l| l.iter().map(|i| i.check).collect()).collect()
}

/// Every cookie of the entry (the owner's heading line included) against `states`. A cookie on an
/// item line or in its continuation lines counts that item's boxed children; one in the heading
/// or in body text counts the entry (`head` on the heading line, `body` elsewhere).
fn cookie_splices(doc: &Document, scan: &EntryScan, owner: Option<usize>, states: &[Vec<Check>], head: Counts) -> Vec<Splice> {
    let text = &doc.text;
    let body = count_entry(scan, states);
    let mut out = Vec::new();
    if let Some(i) = owner {
        let h = &doc.outline.headlines[i];
        let end = line_bounds(text, h.line_start).0;
        rewrite_line(text, (h.line_start + h.level).min(end), end, head, &mut out);
    }
    for (n, l) in scan.lines.iter().enumerate() {
        if l.blank || l.opaque || l.comment || l.table {
            continue;
        }
        match item_of_line(scan, n) {
            Some((li, ii)) => {
                let items = &scan.lists[li];
                let from = if items[ii].range.start == l.start {
                    item_layout(text, &items[ii]).map_or(l.start, |y| y.bullet_end)
                } else {
                    l.start
                };
                rewrite_line(text, from, l.end, count_children(items, &states[li], ii), &mut out);
            }
            None => rewrite_line(text, l.start, l.end, body, &mut out),
        }
    }
    out
}

fn on_heading_line(doc: &Document, offset: usize) -> Option<usize> {
    let text = &doc.text;
    let i = heading_index_at(&doc.outline, offset)?;
    let h = &doc.outline.headlines[i];
    (offset < h.next_line || (h.next_line == text.len() && !text.ends_with('\n'))).then_some(i)
}

/// Child headings with a TODO keyword: (done, all). `None` when there is none.
fn todo_children(doc: &Document, idx: usize) -> Option<Counts> {
    todo_children_with(doc, idx, None)
}

/// As `todo_children`, but heading `over.0` is counted as if its keyword became `over.1`.
fn todo_children_with(doc: &Document, idx: usize, over: Option<(usize, Option<&str>)>) -> Option<Counts> {
    let hs = &doc.outline.headlines;
    let level = hs[idx].level;
    let (mut done, mut all) = (0, 0);
    for h in &hs[idx + 1..] {
        if h.level <= level {
            break;
        }
        if h.level == level + 1 {
            let kw = match over {
                Some((o, new)) if std::ptr::eq(h, &hs[o]) => new,
                _ => h.keyword.as_ref().map(|k| &doc.text[k.clone()]),
            };
            if let Some(k) = kw {
                all += 1;
                done += usize::from(doc.settings.is_done(k));
            }
        }
    }
    (all > 0).then_some((done, all))
}

/// The cookie splice of heading `child`'s parent for `child`'s keyword becoming `new` (Org's
/// `org-todo` updates the parent's statistics; not the grandparent's). Counts follow the text after
/// the change. The cookie is on the parent's heading line, before everything a TODO change writes.
pub(crate) fn parent_cookie_splices(doc: &Document, child: usize, new: Option<&str>) -> Vec<Splice> {
    let Some(p) = doc.outline.headlines.get(child).and_then(|h| h.parent) else { return Vec::new() };
    let h = &doc.outline.headlines[p];
    let end = line_bounds(&doc.text, h.line_start).0;
    let counts = todo_children_with(doc, p, Some((child, new))).unwrap_or_else(|| match scan_entry(doc, h.line_start) {
        Some(scan) => count_entry(&scan, &states_of(&scan)),
        None => (0, 0),
    });
    let mut out = Vec::new();
    rewrite_line(&doc.text, (h.line_start + h.level).min(end), end, counts, &mut out);
    out
}

/// Heading `idx`'s own cookies (`[n/m]`, `[n%]`) after a TODO or box change below it: the child
/// TODO headings when it has any, else the checkboxes of its own entry (top-level boxed items).
pub fn update_heading_cookie(doc: &Document, idx: usize) -> Vec<Splice> {
    let Some(h) = doc.outline.headlines.get(idx) else { return Vec::new() };
    let counts = todo_children(doc, idx).unwrap_or_else(|| match scan_entry(doc, h.line_start) {
        Some(scan) => count_entry(&scan, &states_of(&scan)),
        None => (0, 0),
    });
    let end = line_bounds(&doc.text, h.line_start).0;
    let mut out = Vec::new();
    rewrite_line(&doc.text, (h.line_start + h.level).min(end), end, counts, &mut out);
    out
}

/// Every cookie of the entry holding `offset` against its current boxes: the items' (children's
/// boxes), the heading's and body text's (the entry's boxes). On the heading line itself the
/// heading's cookie follows `update_heading_cookie`.
pub fn update_cookies(doc: &Document, offset: usize) -> Vec<Splice> {
    let text = &doc.text;
    let offset = offset.min(text.len()).max(bom_len(text));
    let Some(scan) = scan_entry(doc, offset) else { return Vec::new() };
    let owner = heading_index_at(&doc.outline, offset);
    let states = states_of(&scan);
    let mut head = count_entry(&scan, &states);
    if let Some(i) = on_heading_line(doc, offset) {
        if let Some(c) = todo_children(doc, i) {
            head = c;
        }
    }
    cookie_splices(doc, &scan, owner, &states, head)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// `org-ctrl-c-ctrl-c`.
    CtrlCC,
    /// `org-toggle-checkbox`, with `C-u` (`add`) toggling the box's presence.
    Toggle { add: bool },
}

fn run(doc: &Document, offset: usize, mode: Mode) -> Result<OpResult, OpError> {
    let text = &doc.text;
    let offset = offset.min(text.len()).max(bom_len(text));
    let nothing = if mode == Mode::CtrlCC { OpError::NothingUseful } else { OpError::NotAtItem };
    if on_heading_line(doc, offset).is_some() {
        return Err(nothing);
    }
    let scan = scan_entry(doc, offset).ok_or(nothing)?;
    let line = line_index(doc, &scan, offset).ok_or(nothing)?;
    let l = &scan.lines[line];
    if l.blank || l.opaque || l.comment || l.table {
        return Err(nothing);
    }
    let (li, ii) = item_of_line(&scan, line).ok_or(nothing)?;
    let items = &scan.lists[li];
    if items[ii].range.start != l.start {
        return Err(nothing);
    }
    let old = items[ii].check;
    // Org's plain-list branch: the caret at the start of the first item of a (sub)list.
    let first_of_group = match items[ii].parent {
        None => ii == 0,
        Some(p) => items[p].children.first() == Some(&ii),
    };
    let lenient = mode == Mode::CtrlCC && first_of_group && offset == l.start;

    let mut states = states_of(&scan);
    let before = states[li].clone();
    let st = &mut states[li];
    match mode {
        Mode::Toggle { add: true } => st[ii] = if old == Check::None { Check::Empty } else { Check::None },
        _ if old != Check::None => st[ii] = if old == Check::Done { Check::Empty } else { Check::Done },
        _ => {}
    }
    fix_boxes(items, st);
    if mode == Mode::CtrlCC && !lenient && old != Check::None && *st == before {
        return Err(if old == Check::Done { OpError::CheckboxAllChecked } else { OpError::CheckboxUnchecked });
    }

    let mut splices = Vec::new();
    for (k, it) in items.iter().enumerate() {
        let (was, now) = (before[k], states[li][k]);
        if was == now {
            continue;
        }
        let Some(y) = item_layout(text, it) else { continue };
        match (was, now) {
            (Check::None, _) => {
                let (at, ins) = match y.counter_end {
                    Some(c) => (c, "[ ]"),
                    None if y.bullet_end < y.line_end => (y.bullet_end + 1, "[ ] "),
                    None => (y.line_end, " [ ] "),
                };
                splices.push(Splice { from: at, to: at, insert: ins.to_string() });
            }
            (_, Check::None) => {
                if let Some(b) = y.box_at {
                    let more = usize::from(matches!(text.as_bytes().get(b + 3), Some(b' ' | b'\t')) && b + 3 < y.line_end);
                    splices.push(Splice { from: b, to: b + 3 + more, insert: String::new() });
                }
            }
            (_, c) => {
                if let Some(b) = y.box_at {
                    splices.push(Splice { from: b + 1, to: b + 2, insert: box_char(c).to_string() });
                }
            }
        }
    }
    let owner = heading_index_at(&doc.outline, offset);
    let head = count_entry(&scan, &states);
    splices.extend(cookie_splices(doc, &scan, owner, &states, head));
    let caret = map_caret(offset, &splices);
    Ok(OpResult { splices, caret })
}

/// `C-c C-c` on a list item: tick or untick its box, repair every box of the list (`[-]` when the
/// children are mixed) and every cookie of the entry, in one set of splices. An item without a box
/// only gets the repair (Emacs 30.2 changes nothing else). A tick that changes nothing is an
/// error, except on the first item of a list with the caret at its line start (Org's other
/// branch, which stays silent). On a heading, text or a block line: `NothingUseful`.
pub fn toggle_checkbox(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    run(doc, offset, Mode::CtrlCC)
}

/// `org-toggle-checkbox` on the item at `offset` (its first line): toggles the box, or with
/// `add_presence` (`C-u`) adds one to an item without or removes it from an item with one; then
/// repairs boxes and cookies as `toggle_checkbox` does. Never an error for a no-op.
pub fn toggle_checkbox_item(doc: &Document, offset: usize, add_presence: bool) -> Result<OpResult, OpError> {
    run(doc, offset, Mode::Toggle { add: add_presence })
}
