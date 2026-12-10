//! Plain lists: the item model.
use crate::document::Document;
use crate::drawer::line_bounds;
use crate::outline::heading_index_at;
use crate::scan::bom_len;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bullet {
    Dash,
    Plus,
    Star,
    Dot(u32),
    Paren(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    None,
    Empty,
    Done,
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub bullet: Bullet,
    pub indent: usize,
    pub range: Range<usize>,
    pub check: Check,
    pub counter: Option<u32>,
    pub tag: Option<Range<usize>>,
    pub cookie: Option<Range<usize>>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRef {
    pub items: Vec<Item>,
    pub index: usize,
}

/// One line of an entry, as the list scan sees it.
pub(crate) struct Line {
    pub start: usize,
    pub end: usize,
    pub next: usize,
    pub indent: usize,
    pub blank: bool,
    /// Inside a closed block or drawer (its begin and end lines included).
    pub opaque: bool,
    pub comment: bool,
    pub table: bool,
    head: Option<Head>,
}

struct Head {
    bullet: Bullet,
    check: Check,
    counter: Option<u32>,
    tag: Option<Range<usize>>,
    cookie: Option<Range<usize>>,
}

pub(crate) struct EntryScan {
    pub lines: Vec<Line>,
    pub lists: Vec<Vec<Item>>,
}

fn is_blank_byte(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

fn starts_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.is_char_boundary(prefix.len()) && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// `(columns, bytes)` of the leading blanks; a tab advances to the next multiple of 8.
fn indent_of(line: &str) -> (usize, usize) {
    let mut cols = 0;
    let mut n = 0;
    for b in line.bytes() {
        match b {
            b' ' => cols += 1,
            b'\t' => cols = (cols / 8 + 1) * 8,
            _ => break,
        }
        n += 1;
    }
    (cols, n)
}

fn after_bullet_ok(text: &str, i: usize, end: usize) -> bool {
    i == end || is_blank_byte(text.as_bytes()[i])
}

fn skip_blanks(text: &str, mut i: usize, end: usize) -> usize {
    while i < end && is_blank_byte(text.as_bytes()[i]) {
        i += 1;
    }
    i
}

/// `[n/m]`, `[n%]`, `[/]` or `[%]` in `text[from..end]`.
pub(crate) fn find_cookie(text: &str, from: usize, end: usize) -> Option<Range<usize>> {
    let b = text.as_bytes();
    let mut i = from;
    while i < end {
        if b[i] == b'[' {
            let mut j = i + 1;
            while j < end && b[j].is_ascii_digit() {
                j += 1;
            }
            if j < end && b[j] == b'%' && j + 1 < end && b[j + 1] == b']' {
                return Some(i..j + 2);
            }
            if j < end && b[j] == b'/' {
                let mut k = j + 1;
                while k < end && b[k].is_ascii_digit() {
                    k += 1;
                }
                if k < end && b[k] == b']' {
                    return Some(i..k + 1);
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_head(text: &str, p: usize, end: usize, indent: usize) -> Option<Head> {
    let b = text.as_bytes();
    if p >= end {
        return None;
    }
    let (bullet, mut q) = match b[p] {
        b'-' if after_bullet_ok(text, p + 1, end) => (Bullet::Dash, p + 1),
        b'+' if after_bullet_ok(text, p + 1, end) => (Bullet::Plus, p + 1),
        b'*' if indent > 0 && after_bullet_ok(text, p + 1, end) => (Bullet::Star, p + 1),
        b'0'..=b'9' => {
            let mut j = p;
            while j < end && b[j].is_ascii_digit() {
                j += 1;
            }
            if j - p > 9 || j >= end || !(b[j] == b'.' || b[j] == b')') || !after_bullet_ok(text, j + 1, end) {
                return None;
            }
            let n: u32 = text[p..j].parse().ok()?;
            (if b[j] == b'.' { Bullet::Dot(n) } else { Bullet::Paren(n) }, j + 1)
        }
        _ => return None,
    };
    let bullet_end = q;
    q = skip_blanks(text, q, end);
    let mut counter = None;
    if text[q..end].starts_with("[@") {
        if let Some(c) = text[q..end].find(']') {
            if let Ok(n) = text[q + 2..q + c].parse::<u32>() {
                counter = Some(n);
                q = skip_blanks(text, q + c + 1, end);
            }
        }
    }
    let mut check = Check::None;
    if q + 3 <= end && b[q] == b'[' && b[q + 2] == b']' && after_bullet_ok(text, q + 3, end) {
        let c = match b[q + 1] {
            b' ' => Some(Check::Empty),
            b'X' => Some(Check::Done),
            b'-' => Some(Check::Partial),
            _ => None,
        };
        if let Some(c) = c {
            check = c;
            q = skip_blanks(text, q + 3, end);
        }
    }
    let mut tag = None;
    let mut from = q;
    while let Some(rel) = text[from..end].find(" ::") {
        let at = from + rel;
        if after_bullet_ok(text, at + 3, end) {
            let term = text[q..at].trim_end_matches(|c| c == ' ' || c == '\t');
            if !term.is_empty() {
                tag = Some(q..q + term.len());
            }
            break;
        }
        from = at + 1;
    }
    let cookie = find_cookie(text, bullet_end, end);
    Some(Head { bullet, check, counter, tag, cookie })
}

/// Mark lines inside closed blocks and drawers (closed before `lines` ends) as opaque.
fn mark_opaque(text: &str, lines: &mut [Line]) {
    let mut i = 0;
    while i < lines.len() {
        let t = text[lines[i].start..lines[i].end].trim_matches(|c| c == ' ' || c == '\t');
        let closer: Option<String> = if starts_ci(t, "#+begin_") {
            let name = t[8..].split(|c: char| c == ' ' || c == '\t').next().unwrap_or("");
            Some(format!("#+end_{name}"))
        } else if t.len() > 2 && t.starts_with(':') && t.ends_with(':') && !t.eq_ignore_ascii_case(":end:") {
            let name = &t[1..t.len() - 1];
            name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-').then(|| ":END:".to_string())
        } else {
            None
        };
        let Some(closer) = closer else {
            i += 1;
            continue;
        };
        let found = (i + 1..lines.len()).find(|&j| {
            let u = text[lines[j].start..lines[j].end].trim_matches(|c| c == ' ' || c == '\t');
            u.eq_ignore_ascii_case(&closer)
        });
        match found {
            Some(j) => {
                let indent = lines[i].indent;
                for l in &mut lines[i..=j] {
                    l.opaque = true;
                    l.blank = false;
                    l.indent = indent;
                    l.head = None;
                    l.table = false;
                    l.comment = false;
                }
                i = j + 1;
            }
            None => i += 1,
        }
    }
}

struct Building {
    items: Vec<Item>,
    stack: Vec<usize>,
    first_indent: usize,
    last_next: usize,
}

fn close(cur: &mut Option<Building>, lists: &mut Vec<Vec<Item>>) {
    if let Some(mut b) = cur.take() {
        if let Some(last) = b.items.last_mut() {
            last.range.end = b.last_next;
        }
        lists.push(b.items);
    }
}

/// Scan the entry holding `offset` (the text between two headlines, or the preamble).
/// `None` when `offset` is on a heading line.
pub(crate) fn scan_entry(doc: &Document, offset: usize) -> Option<EntryScan> {
    let text = &doc.text;
    let hs = &doc.outline.headlines;
    let offset = offset.min(text.len()).max(bom_len(text));
    let idx = heading_index_at(&doc.outline, offset);
    let (start, end) = match idx {
        Some(i) => (hs[i].next_line, hs.get(i + 1).map_or(text.len(), |h| h.line_start)),
        None => (bom_len(text), hs.first().map_or(text.len(), |h| h.line_start)),
    };
    let mut lines = Vec::new();
    let mut pos = start;
    while pos < end {
        let (ce, nx) = line_bounds(text, pos);
        let (indent, ib) = indent_of(&text[pos..ce]);
        let p = pos + ib;
        let blank = p >= ce;
        let rest = &text[p..ce];
        let table = !blank && rest.starts_with('|');
        let comment = !blank && (rest == "#" || rest.starts_with("# ") || rest.starts_with("#+"));
        let head = if blank || table || comment { None } else { parse_head(text, p, ce, indent) };
        lines.push(Line { start: pos, end: ce, next: nx, indent, blank, opaque: false, comment, table, head });
        pos = nx;
    }
    mark_opaque(text, &mut lines);
    let mut lists = Vec::new();
    let mut cur: Option<Building> = None;
    let mut blank_run = 0;
    for l in &lines {
        if l.blank {
            blank_run += 1;
            if blank_run >= 2 {
                close(&mut cur, &mut lists);
            }
            continue;
        }
        blank_run = 0;
        let n = l.indent;
        if let Some(b) = &mut cur {
            while let Some(&top) = b.stack.last() {
                if b.items[top].indent >= n {
                    b.stack.pop();
                } else {
                    break;
                }
            }
            if b.stack.is_empty() && !(l.head.is_some() && n == b.first_indent) {
                close(&mut cur, &mut lists);
            }
        }
        if let Some(h) = &l.head {
            let b = cur.get_or_insert_with(|| Building { items: Vec::new(), stack: Vec::new(), first_indent: n, last_next: 0 });
            let me = b.items.len();
            let parent = b.stack.last().copied();
            if let Some(prev) = b.items.last_mut() {
                prev.range.end = l.start;
            }
            if let Some(p) = parent {
                b.items[p].children.push(me);
            }
            b.items.push(Item {
                bullet: h.bullet,
                indent: n,
                range: l.start..l.next,
                check: h.check,
                counter: h.counter,
                tag: h.tag.clone(),
                cookie: h.cookie.clone(),
                parent,
                children: Vec::new(),
            });
            b.stack.push(me);
            b.last_next = l.next;
        } else if let Some(b) = &mut cur {
            b.last_next = l.next;
        }
    }
    close(&mut cur, &mut lists);
    Some(EntryScan { lines, lists })
}

/// Index in `scan.lines` of the line holding `offset`, if any.
pub(crate) fn line_index(doc: &Document, scan: &EntryScan, offset: usize) -> Option<usize> {
    let text = &doc.text;
    let i = scan.lines.partition_point(|l| l.start <= offset).checked_sub(1)?;
    let l = &scan.lines[i];
    (offset < l.next || (l.next == text.len() && !text.ends_with('\n'))).then_some(i)
}

/// `(list index, item index)` of the item whose range holds line `line`.
pub(crate) fn item_of_line(scan: &EntryScan, line: usize) -> Option<(usize, usize)> {
    let s = scan.lines[line].start;
    let li = scan.lists.partition_point(|l| l[0].range.start <= s).checked_sub(1)?;
    let list = &scan.lists[li];
    if s >= list.last()?.range.end {
        return None;
    }
    let ii = list.partition_point(|it| it.range.start <= s) - 1;
    Some((li, ii))
}

/// The whole list holding the line at `offset` (an item line, a continuation line, or a blank line
/// between its items), with parents and children as indices into the returned vector.
pub fn list_of(doc: &Document, offset: usize) -> Option<Vec<Item>> {
    list_item_at(doc, offset).map(|r| r.items)
}

/// The list at `offset` and the index of the item whose range holds that line.
pub fn list_item_at(doc: &Document, offset: usize) -> Option<ListRef> {
    let mut scan = scan_entry(doc, offset)?;
    let line = line_index(doc, &scan, offset)?;
    let (li, ii) = item_of_line(&scan, line)?;
    Some(ListRef { items: scan.lists.swap_remove(li), index: ii })
}

/// Byte range of item `i` with all its descendants: up to the next item whose indent is not
/// deeper, or the list's end. (An item's own `range` stops at the next item of any depth.)
pub fn item_subtree_range(items: &[Item], i: usize) -> Range<usize> {
    let indent = items[i].indent;
    let end = items[i + 1..].iter().find(|it| it.indent <= indent).map_or(items[items.len() - 1].range.end, |it| it.range.start);
    items[i].range.start..end
}

/// Where the parts of an item's first line sit: the bullet's end, the end of a `[@n]` counter,
/// the `[` of the checkbox (when the item has one) and the line's end (without its line ending).
pub(crate) struct Layout {
    pub bullet_end: usize,
    pub counter_end: Option<usize>,
    pub box_at: Option<usize>,
    pub line_end: usize,
}

pub(crate) fn item_layout(text: &str, it: &Item) -> Option<Layout> {
    let b = text.as_bytes();
    let (end, _) = line_bounds(text, it.range.start);
    let mut p = it.range.start;
    while p < end && is_blank_byte(b[p]) {
        p += 1;
    }
    let mut q = match b.get(p)? {
        b'-' | b'+' | b'*' => p + 1,
        b'0'..=b'9' => {
            let mut j = p;
            while j < end && b[j].is_ascii_digit() {
                j += 1;
            }
            if j >= end || !(b[j] == b'.' || b[j] == b')') {
                return None;
            }
            j + 1
        }
        _ => return None,
    };
    if q > end {
        return None;
    }
    let bullet_end = q;
    q = skip_blanks(text, q, end);
    let mut counter_end = None;
    if text[q..end].starts_with("[@") {
        if let Some(c) = text[q..end].find(']') {
            if text[q + 2..q + c].parse::<u32>().is_ok() {
                counter_end = Some(q + c + 1);
                q = skip_blanks(text, q + c + 1, end);
            }
        }
    }
    let box_at = (it.check != Check::None && q + 3 <= end && b[q] == b'[' && b[q + 2] == b']').then_some(q);
    Some(Layout { bullet_end, counter_end, box_at, line_end: end })
}
