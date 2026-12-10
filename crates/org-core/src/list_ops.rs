//! Plain-list edits: insert an item, cycle the bullet, renumber.
//!
//! Every op returns `Splice`s over the source text and a caret in the text after them. Like Org
//! (`org-list-write-struct`), a write normalises the whole list it touches: siblings take the
//! first sibling's bullet type, numbers count up from 1 (a `[@n]` counter restarts the count),
//! and when a bullet changes width the lines under it move with it. Bytes outside the list's
//! lines are never touched.
use crate::document::Document;
use crate::drawer::line_bounds;
use crate::list::{Bullet, Check, Item, item_of_line, line_index, scan_entry};
use crate::ops::{OpError, OpResult, Splice, apply_splices};
use std::collections::HashMap;

fn is_blank_line(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

/// Bytes of leading spaces and tabs at `pos`.
fn indent_bytes(text: &str, pos: usize) -> usize {
    text[pos..]
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count()
}

fn token(b: Bullet) -> String {
    match b {
        Bullet::Dash => "-".into(),
        Bullet::Plus => "+".into(),
        Bullet::Star => "*".into(),
        Bullet::Dot(n) => format!("{n}."),
        Bullet::Paren(n) => format!("{n})"),
    }
}

/// Bytes the bullet token takes in the text at `pos` (the bullet's first byte).
fn token_len(text: &str, pos: usize) -> usize {
    let d = text[pos..].bytes().take_while(u8::is_ascii_digit).count();
    if d > 0 { d + 1 } else { 1 }
}

fn inc(b: Bullet) -> Bullet {
    match b {
        Bullet::Dot(n) => Bullet::Dot(n + 1),
        Bullet::Paren(n) => Bullet::Paren(n + 1),
        other => other,
    }
}

fn start_number(b: Bullet, counter: Option<u32>) -> Bullet {
    match b {
        Bullet::Dot(_) => Bullet::Dot(counter.unwrap_or(1)),
        Bullet::Paren(_) => Bullet::Paren(counter.unwrap_or(1)),
        other => other,
    }
}

fn with_number(b: Bullet, n: u32) -> Bullet {
    match b {
        Bullet::Dot(_) => Bullet::Dot(n),
        Bullet::Paren(_) => Bullet::Paren(n),
        other => other,
    }
}

/// One item of the list as it will be after the edit (a new item has `orig: None`).
#[derive(Clone)]
struct Plan {
    bullet: Bullet,
    counter: Option<u32>,
    /// Index in the plan of the parent.
    parent: Option<usize>,
    /// Index in the original items.
    orig: Option<usize>,
}

fn plan_of(items: &[Item]) -> Vec<Plan> {
    items
        .iter()
        .enumerate()
        .map(|(i, it)| Plan {
            bullet: it.bullet,
            counter: it.counter,
            parent: it.parent,
            orig: Some(i),
        })
        .collect()
}

/// Final bullets: within each group of siblings the first keeps its type and starts counting at
/// its counter or 1, every next one is the previous one's bullet incremented (a counter sets the
/// number).
fn targets(plan: &[Plan]) -> Vec<Bullet> {
    let mut last: HashMap<Option<usize>, Bullet> = HashMap::new();
    let mut out = Vec::with_capacity(plan.len());
    for p in plan {
        let b = match last.get(&p.parent) {
            None => start_number(p.bullet, p.counter),
            Some(&prev) => {
                let b = inc(prev);
                match (p.counter, b) {
                    (Some(c), Bullet::Dot(_) | Bullet::Paren(_)) => with_number(b, c),
                    _ => b,
                }
            }
        };
        last.insert(p.parent, b);
        out.push(b);
    }
    out
}

/// Move the line starting at `ls` by `by` columns: spaces are added, or removed from its indent.
fn shift_line(text: &str, ls: usize, by: isize, out: &mut Vec<Splice>) {
    if by > 0 {
        out.push(Splice {
            from: ls,
            to: ls,
            insert: " ".repeat(by as usize),
        });
    } else if by < 0 {
        let k = text[ls..]
            .bytes()
            .take_while(|&b| b == b' ')
            .count()
            .min((-by) as usize);
        if k > 0 {
            out.push(Splice {
                from: ls,
                to: ls + k,
                insert: String::new(),
            });
        }
    }
}

/// Splices that bring the original items to the planned bullets, moving the lines under an item
/// whose bullet changed width. `plan` may hold new items (no splices for those).
fn fix_splices(text: &str, items: &[Item], plan: &[Plan], tg: &[Bullet]) -> Fixed {
    let mut out = Vec::new();
    let mut acc = vec![0isize; plan.len()];
    // new indent column and new bullet width of each planned item (new items: not tracked)
    let mut floor = vec![0usize; plan.len()];
    for (v, p) in plan.iter().enumerate() {
        let Some(i) = p.orig else {
            acc[v] = p.parent.map_or(0, |q| acc[q]);
            floor[v] = p.parent.map_or(0, |q| floor[q]);
            continue;
        };
        let it = &items[i];
        let ls = it.range.start;
        let ind = indent_bytes(text, ls);
        let at = ls + ind;
        let old_len = token_len(text, at);
        let new_tok = token(tg[v]);
        let first = clamped_shift(p.parent, &acc, &floor, ind);
        floor[v] = (ind as isize + first) as usize + new_tok.len() + 1;
        acc[v] = first + new_tok.len() as isize - old_len as isize;
        if first != 0 {
            shift_line(text, ls, first, &mut out);
        }
        if text[at..at + old_len] != new_tok {
            out.push(Splice {
                from: at,
                to: at + old_len,
                insert: new_tok,
            });
        }
        if acc[v] != 0 {
            let mut pos = line_bounds(text, ls).1;
            while pos < it.range.end {
                let (e, nx) = line_bounds(text, pos);
                if !is_blank_line(&text[pos..e]) {
                    shift_line(text, pos, acc[v], &mut out);
                }
                pos = nx;
            }
        }
    }
    Fixed {
        splices: out,
        acc,
        floor,
    }
}

/// Result of `fix_splices`: the splices, plus per planned item the shift of its lines and the
/// column its children must stay right of.
struct Fixed {
    splices: Vec<Splice>,
    acc: Vec<isize>,
    floor: Vec<usize>,
}

/// The shift of an item whose indent is `ind` bytes under `parent`: the parent's shift, but a child
/// never sits at or left of its parent's new content column.
fn clamped_shift(parent: Option<usize>, acc: &[isize], floor: &[usize], ind: usize) -> isize {
    let Some(q) = parent else { return 0 };
    let first = acc[q];
    if first < 0 {
        first.max(floor[q] as isize - ind as isize)
    } else {
        first
    }
}

/// Renumber and normalise a whole list (Org's `org-list-repair`): the splices that make every
/// sibling group's bullets consistent. Empty when the list already is.
pub fn renumber(text: &str, items: &[Item]) -> Vec<Splice> {
    let plan = plan_of(items);
    let tg = targets(&plan);
    fix_splices(text, items, &plan, &tg).splices
}

/// Where `offset` lands after `splices` (which are over the text it is an offset into).
pub(crate) fn map_caret(offset: usize, splices: &[Splice]) -> usize {
    let mut pos = offset as isize;
    for s in splices {
        if s.to <= offset && s.from < offset {
            pos += s.insert.len() as isize - (s.to - s.from) as isize;
        } else if s.from < offset && offset < s.to {
            pos += (s.from as isize + s.insert.len() as isize) - offset as isize;
        }
    }
    pos as usize
}

/// End of the item's subtree with trailing blank lines left out, and how many were left out.
fn content_end(text: &str, items: &[Item], i: usize) -> (usize, usize) {
    let mut end = crate::list::item_subtree_range(items, i).end;
    let floor = items[i].range.start;
    let mut blanks = 0;
    while end > floor && text[..end].ends_with('\n') {
        let ps = text[..end - 1].rfind('\n').map_or(0, |p| p + 1);
        if ps > floor && is_blank_line(&text[ps..end]) {
            end = ps;
            blanks += 1;
        } else {
            break;
        }
    }
    (end, blanks)
}

/// Blank lines Org puts between this item and a new sibling.
fn separating_blanks(text: &str, items: &[Item], i: usize) -> usize {
    let parent = items[i].parent;
    let sub_end = crate::list::item_subtree_range(items, i).end;
    let next = (i + 1..items.len())
        .find(|&k| items[k].parent == parent && items[k].range.start >= sub_end);
    if next.is_some() {
        return content_end(text, items, i).1;
    }
    match (0..i).rev().find(|&k| items[k].parent == parent) {
        Some(p) => content_end(text, items, p).1,
        None => 0,
    }
}

/// End of the part of the first line the caret may sit in for "insert before".
fn before_boundary(text: &str, it: &Item) -> usize {
    let ls = it.range.start;
    let at = ls + indent_bytes(text, ls);
    let (line_end, _) = line_bounds(text, ls);
    let skip = |mut p: usize| {
        while p < line_end && matches!(text.as_bytes()[p], b' ' | b'\t') {
            p += 1;
        }
        p
    };
    if let Some(t) = &it.tag {
        return t.end;
    }
    let mut p = skip(at + token_len(text, at));
    if it.counter.is_some() && text[p..line_end].starts_with("[@") {
        if let Some(c) = text[p..line_end].find(']') {
            p = skip(p + c + 1);
        }
    }
    if it.check != Check::None && p + 3 <= line_end {
        p = skip(p + 3);
    }
    p
}

fn on_heading_line(doc: &Document, offset: usize) -> bool {
    crate::outline::heading_index_at(&doc.outline, offset)
        .is_some_and(|i| offset < doc.outline.headlines[i].next_line)
}

fn cycle_next(b: Bullet, indented: bool) -> Bullet {
    match b {
        Bullet::Dash => Bullet::Plus,
        Bullet::Plus if indented => Bullet::Star,
        Bullet::Plus | Bullet::Star => Bullet::Dot(1),
        Bullet::Dot(_) => Bullet::Paren(1),
        Bullet::Paren(_) => Bullet::Dash,
    }
}

/// `C-RET` / `C-S-RET` (`org-insert-item`, without splitting the line): a new item after the
/// item holding `offset`, below its children and continuation lines, with the same indentation
/// and bullet; before it when the caret is in the bullet part. Numbers are renumbered.
/// Off an item it does nothing (`Ok` with no splices); on a heading it is `NotInList`.
pub fn insert_item(
    doc: &Document,
    offset: usize,
    with_checkbox: bool,
) -> Result<OpResult, OpError> {
    let text = &doc.text;
    let scan = scan_entry(doc, offset).ok_or(OpError::NotInList)?;
    let nothing = || {
        Ok(OpResult {
            splices: Vec::new(),
            caret: offset,
        })
    };
    let Some(line) = line_index(doc, &scan, offset) else {
        return if on_heading_line(doc, offset) {
            Err(OpError::NotInList)
        } else {
            nothing()
        };
    };
    let Some((li, ii)) = item_of_line(&scan, line) else {
        return nothing();
    };
    let items = &scan.lists[li];
    let r = &items[ii];
    let on_first = scan.lines[line].start == r.range.start;
    let before = on_first && offset <= before_boundary(text, r);

    let ls = r.range.start;
    let ib = indent_bytes(text, ls);
    let tok_at = ls + ib;
    let tl = token_len(text, tok_at);
    let (line_end, _) = line_bounds(text, ls);
    let sep_end = {
        let mut p = tok_at + tl;
        while p < line_end && matches!(text.as_bytes()[p], b' ' | b'\t') {
            p += 1;
        }
        p
    };
    let sep = if sep_end > tok_at + tl {
        &text[tok_at + tl..sep_end]
    } else {
        " "
    };

    // The plan: the new item goes before `ii` or after its subtree.
    let pos = if before {
        ii
    } else {
        (ii + 1..items.len())
            .find(|&k| items[k].indent <= r.indent)
            .unwrap_or(items.len())
    };
    let mut plan = plan_of(items);
    for p in &mut plan {
        if let Some(q) = p.parent {
            if q >= pos {
                p.parent = Some(q + 1);
            }
        }
    }
    plan.insert(
        pos,
        Plan {
            bullet: r.bullet,
            counter: None,
            parent: r.parent,
            orig: None,
        },
    );
    let tg = targets(&plan);
    let Fixed {
        mut splices,
        acc,
        floor,
    } = fix_splices(text, items, &plan, &tg);

    // The new line.
    let first_shift = clamped_shift(plan[pos].parent, &acc, &floor, ib);
    let mut indent = text[ls..ls + ib].to_string();
    if first_shift > 0 {
        indent.push_str(&" ".repeat(first_shift as usize));
    } else if first_shift < 0 {
        let k = indent
            .bytes()
            .take_while(|&b| b == b' ')
            .count()
            .min((-first_shift) as usize);
        indent.replace_range(..k, "");
    }
    let mut head = format!("{indent}{}{sep}", token(tg[pos]));
    if with_checkbox {
        head.push_str("[ ] ");
    }
    let tail = if r.tag.is_some() { " :: " } else { "" };
    let nl = doc.newline();
    let blanks = separating_blanks(text, items, ii);
    let (at, ins, caret_in) = if before {
        let ins = format!("{head}{tail}{nl}{}", nl.repeat(blanks));
        (ls, ins, head.len())
    } else {
        let (end, _) = content_end(text, items, ii);
        let need_nl = end > 0 && !text[..end].ends_with('\n');
        let prefix = format!("{}{}", if need_nl { nl } else { "" }, nl.repeat(blanks));
        let ins = format!("{prefix}{head}{tail}{}", if need_nl { "" } else { nl });
        (end, ins, prefix.len() + head.len())
    };
    let moved: isize = splices
        .iter()
        .filter(|s| s.from < at)
        .map(|s| s.insert.len() as isize - (s.to - s.from) as isize)
        .sum();
    let caret = (at as isize + caret_in as isize + moved) as usize;
    splices.insert(
        0,
        Splice {
            from: at,
            to: at,
            insert: ins,
        },
    );
    Ok(OpResult { splices, caret })
}

/// `C-c -` (`org-cycle-list-bullet`): the next bullet type (`-`, `+`, `*` when indented, `1.`,
/// `1)`) for the item's whole sibling group; nested lists keep their own, moved when the bullet
/// width changes. On a plain text line it makes the line an item.
pub fn cycle_bullet(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    let text = &doc.text;
    let scan = scan_entry(doc, offset).ok_or(OpError::NotInList)?;
    let line = line_index(doc, &scan, offset).ok_or(OpError::NotInList)?;
    let Some((li, ii)) = item_of_line(&scan, line) else {
        let l = &scan.lines[line];
        if l.table {
            return Err(OpError::NotInList);
        }
        let at = l.start + indent_bytes(text, l.start);
        let at = at.min(l.end);
        let splices = vec![Splice {
            from: at,
            to: at,
            insert: "- ".into(),
        }];
        let caret = if offset >= at { offset + 2 } else { offset };
        return Ok(OpResult { splices, caret });
    };
    let items = &scan.lists[li];
    let new = cycle_next(items[ii].bullet, items[ii].indent > 0);
    let mut plan = plan_of(items);
    let parent = items[ii].parent;
    for p in plan.iter_mut().filter(|p| p.parent == parent) {
        p.bullet = new;
    }
    let tg = targets(&plan);
    let splices = fix_splices(text, items, &plan, &tg).splices;
    let caret = map_caret(offset, &splices);
    Ok(OpResult { splices, caret })
}

/// The item whose first line holds `offset`, with its list. Org's `org-at-item-p`: a caret on a
/// continuation line, a text line or a heading is `NotAtItem`.
fn item_at_first_line(doc: &Document, offset: usize) -> Result<(Vec<Item>, usize), OpError> {
    let mut scan = scan_entry(doc, offset).ok_or(OpError::NotAtItem)?;
    let line = line_index(doc, &scan, offset).ok_or(OpError::NotAtItem)?;
    let (li, ii) = item_of_line(&scan, line).ok_or(OpError::NotAtItem)?;
    if scan.lines[line].start != scan.lists[li][ii].range.start {
        return Err(OpError::NotAtItem);
    }
    Ok((scan.lists.swap_remove(li), ii))
}

/// The item just before `i` in the same sibling group (same parent and same indent).
fn prev_sibling(items: &[Item], i: usize) -> Option<usize> {
    let k = (0..i).rev().find(|&k| items[k].indent <= items[i].indent)?;
    (items[k].parent == items[i].parent && items[k].indent == items[i].indent).then_some(k)
}

/// The item just after `i`'s subtree in the same sibling group.
fn next_sibling(items: &[Item], i: usize) -> Option<usize> {
    let end = crate::list::item_subtree_range(items, i).end;
    let k = items.iter().position(|it| it.range.start == end)?;
    (items[k].parent == items[i].parent && items[k].indent == items[i].indent).then_some(k)
}

/// Shift every non-blank line of `from..to` by `by` columns.
fn shift_lines(text: &str, from: usize, to: usize, by: isize, out: &mut Vec<Splice>) {
    let mut pos = from;
    while pos < to {
        let (e, nx) = line_bounds(text, pos);
        if !is_blank_line(&text[pos..e]) {
            shift_line(text, pos, by, out);
        }
        pos = nx;
    }
}

/// One splice from `old` to `new`, cut down to the whole lines that differ (never into a BOM).
fn diff_splice(old: &str, new: &str) -> Vec<Splice> {
    if old == new {
        return Vec::new();
    }
    let (o, n) = (old.as_bytes(), new.as_bytes());
    let mut p = o.iter().zip(n).take_while(|(a, b)| a == b).count();
    p = o[..p].iter().rposition(|&b| b == b'\n').map_or(0, |q| q + 1);
    if p == 0 && old.starts_with('\u{feff}') && new.starts_with('\u{feff}') {
        p = '\u{feff}'.len_utf8();
    }
    let cap = o.len().min(n.len()) - p;
    let mut s = o
        .iter()
        .rev()
        .zip(n.iter().rev())
        .take(cap)
        .take_while(|(a, b)| a == b)
        .count();
    while s > 0 && s < o.len() && o[o.len() - s - 1] != b'\n' {
        s -= 1;
    }
    vec![Splice {
        from: p,
        to: o.len() - s,
        insert: new[p..n.len() - s].to_string(),
    }]
}

/// After a structural edit (`text1` is the text with it applied, `at` a line start of the list):
/// the splices over `text1` that renumber the list, as Org's `org-list-write-struct` does.
fn restage(text1: &str, at: usize) -> Vec<Splice> {
    let doc1 = Document::parse(text1.to_string(), &crate::Defaults::default());
    match crate::list::list_of(&doc1, at) {
        Some(items) => renumber(text1, &items),
        None => Vec::new(),
    }
}

/// `M-<left/right>` (`subtree` false) and `M-S-<left/right>` (`subtree` true), `org-indent-item`,
/// `org-outdent-item` and their `-tree` forms: indent or outdent (`out`) the item whose line holds
/// `offset`. An item alone leaves its children where they are (they become its siblings when it
/// moves right, its children when it moves left); with its subtree they move along. The first
/// item of a list cannot move alone; with its subtree it moves the whole list one column.
/// Numbers are renumbered. The caret keeps its place in the text; a caret in the indentation or
/// on the bullet of an item whose number changed lands after the bullet (Emacs 30.2).
pub fn indent_item(
    doc: &Document,
    offset: usize,
    subtree: bool,
    out: bool,
) -> Result<OpResult, OpError> {
    let text = &doc.text;
    let (items, i) = item_at_first_line(doc, offset)?;
    let r = &items[i];
    let ls = r.range.start;
    let prev = prev_sibling(&items, i);
    let list_range = items[0].range.start..items[items.len() - 1].range.end;
    let own_end = if subtree {
        crate::list::item_subtree_range(&items, i).end
    } else {
        r.range.end
    };
    let mut s1 = Vec::new();
    if out {
        match r.parent {
            None if prev.is_some() => return Err(OpError::OutdentTop),
            None if !subtree => return Err(OpError::IndentFirstItem),
            None if r.indent == 0 => return Err(OpError::OutdentMargin),
            None => shift_lines(text, list_range.start, list_range.end, -1, &mut s1),
            Some(_) if !subtree && !r.children.is_empty() => {
                return Err(OpError::OutdentNeedsChildren);
            }
            Some(q) => {
                let by = items[q].indent as isize - r.indent as isize;
                shift_lines(text, ls, own_end, by, &mut s1);
            }
        }
    } else {
        match prev {
            None if !subtree => return Err(OpError::IndentFirstItem),
            None if r.parent.is_some() => return Err(OpError::IndentFirstOfList),
            None => shift_lines(text, list_range.start, list_range.end, 1, &mut s1),
            Some(p) => {
                let col = match items[p].children.last() {
                    Some(&c) => items[c].indent,
                    None => {
                        let at = items[p].range.start + indent_bytes(text, items[p].range.start);
                        let after = at + token_len(text, at);
                        items[p].indent + token_len(text, at) + indent_bytes(text, after).max(1)
                    }
                };
                shift_lines(text, ls, own_end, col as isize - r.indent as isize, &mut s1);
            }
        }
    }
    let text1 = apply_splices(text, &s1);
    let s2 = restage(&text1, ls);
    let fin = apply_splices(&text1, &s2);

    let map = |o: usize| map_caret(map_caret(o, &s1), &s2);
    let at = ls + indent_bytes(text, ls);
    let tl = token_len(text, at);
    let new_ls = map(ls);
    let new_at = new_ls + indent_bytes(&fin, new_ls);
    let new_tl = token_len(&fin, new_at);
    let caret = if offset <= at && fin[new_at..new_at + new_tl] != text[at..at + tl] {
        let p = new_at + new_tl;
        p + indent_bytes(&fin, p).max(1).min(fin[p..].len())
    } else {
        map(offset)
    };
    Ok(OpResult {
        splices: diff_splice(text, &fin),
        caret,
    })
}

/// `M-<up/down>` (`org-move-item-up`, `org-move-item-down`): swap the item whose line holds
/// `offset` with its previous or next sibling, children and continuation lines with each. Blank
/// lines between and after items stay where they are. Numbers are renumbered and the caret
/// follows the item.
pub fn move_item(doc: &Document, offset: usize, down: bool) -> Result<OpResult, OpError> {
    let text = &doc.text;
    let (items, i) = item_at_first_line(doc, offset)?;
    let (a, b) = if down {
        (i, next_sibling(&items, i).ok_or(OpError::CannotMoveDown)?)
    } else {
        (prev_sibling(&items, i).ok_or(OpError::CannotMoveUp)?, i)
    };
    let a_start = items[a].range.start;
    let b_start = items[b].range.start;
    let (a_end, _) = content_end(text, &items, a);
    let (b_end, _) = content_end(text, &items, b);
    let region_end = crate::list::item_subtree_range(&items, b).end;
    let nl = doc.newline();
    let (a_c, ga, b_c, gb) = (
        &text[a_start..a_end],
        &text[a_end..b_start],
        &text[b_start..b_end],
        &text[b_end..region_end],
    );
    // The last item of a file without a final newline gives its line end to the one moved after it.
    let (first, a_c) = if b_c.ends_with('\n') || b_c.is_empty() {
        (b_c.to_string(), a_c)
    } else {
        let a_c = a_c.strip_suffix('\n').unwrap_or(a_c);
        (format!("{b_c}{nl}"), a_c.strip_suffix('\r').unwrap_or(a_c))
    };
    let swapped = format!("{first}{ga}{a_c}{gb}");
    let mut text1 = String::with_capacity(text.len() + nl.len());
    text1.push_str(&text[..a_start]);
    text1.push_str(&swapped);
    text1.push_str(&text[region_end..]);

    let new_start = if down {
        a_start + first.len() + ga.len()
    } else {
        a_start
    };
    let c1 = new_start + (offset - items[i].range.start);
    let s2 = restage(&text1, a_start);
    let fin = apply_splices(&text1, &s2);
    Ok(OpResult {
        splices: diff_splice(text, &fin),
        caret: map_caret(c1, &s2),
    })
}
