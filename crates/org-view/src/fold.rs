//! Fold state, org cycling, narrowing, and the visible row list.
use crate::lines::{LineKind, Lines, LinesChange};
use crate::rows::{build, Ctx, Row, RowsChange};
use org_core::{heading_index_at, map_offset, subtree_range, Document, Reparse, Splice, Startup};
use std::collections::BTreeSet;
use std::ops::Range;

/// What shows below a headline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Local {
    Folded,
    Children,
    Subtree,
    /// Child headings shown, body hidden.
    HeadingsOnly,
}

/// What Tab does on a heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabFold {
    /// Flip only that heading: folded to open (body and direct children), open to folded.
    #[default]
    Toggle,
    /// Org's three-state cycle: folded, children, subtree.
    Org,
}

impl TabFold {
    pub fn id(self) -> &'static str {
        match self {
            TabFold::Toggle => "toggle",
            TabFold::Org => "org",
        }
    }

    pub fn from_id(s: &str) -> Option<TabFold> {
        match s {
            "toggle" => Some(TabFold::Toggle),
            "org" => Some(TabFold::Org),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    Overview,
    Contents,
    ShowAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitialFold {
    Startup(org_core::Startup),
    Remembered(Remembered),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Remembered {
    pub locals: Vec<Local>,
    /// Line indices of open drawers.
    pub open_drawers: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prev {
    /// Tab on a heading, and what it left.
    Local(usize, Local),
    Global(Global),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Narrow {
    root: usize,
    /// The root's headline, newline included.
    head: Range<usize>,
    bytes: Range<usize>,
    lines: Range<usize>,
}

impl Narrow {
    fn of(doc: &Document, lines: &Lines, root: usize) -> Narrow {
        let bytes = subtree_range(&doc.outline, root);
        let lo = lines.line_at(bytes.start);
        let head = bytes.start..lines.lines[lo].next;
        let hi = line_end_of(doc, lines, bytes.end);
        Narrow { root, head, bytes, lines: lo..hi }
    }
}

/// The heading that is still the one whose headline was at `head` before `splices`; `None` when the
/// edit removed that headline or joined it to the line above.
fn root_after(doc: &Document, head: &Range<usize>, splices: &[Splice]) -> Option<usize> {
    // A replacement that starts with a heading right there (a re-level) keeps it.
    let removed = splices
        .iter()
        .any(|s| s.from <= head.start && s.to >= head.end && !(s.from == head.start && s.insert.starts_with('*')));
    if removed {
        return None;
    }
    let at = map_offset(splices, head.start);
    let i = heading_index_at(&doc.outline, at)?;
    let h = &doc.outline.headlines[i];
    let newline_before_removed = splices.iter().any(|s| s.from < head.start && s.to >= head.start);
    (at <= h.line_end && (!newline_before_removed || at == h.line_start)).then_some(i)
}

#[derive(Debug, Clone, Copy)]
enum Mode {
    Overview,
    Contents,
    ShowAll,
    Levels(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    locals: Vec<Local>,
    /// Headline levels, to tell whether an edit changed the tree shape.
    levels: Vec<usize>,
    open: BTreeSet<usize>,
    narrow: Option<Narrow>,
    prev: Option<Prev>,
    tab_fold: TabFold,
    rows: Vec<Row>,
}

/// The per-heading fold state of one headline, carried across a subtree move.
/// Open drawers are kept by line, not by heading, and are not carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadFold {
    pub local: Local,
}

/// First line index at or after the end of `bytes` (`lines.len()` at the end of the text).
fn line_end_of(doc: &Document, lines: &Lines, end: usize) -> usize {
    if end >= doc.text.len() {
        lines.lines.len()
    } else {
        lines.line_at(end)
    }
}

impl View {
    pub fn new(doc: &Document, lines: &Lines, initial: InitialFold) -> View {
        let n = doc.outline.headlines.len();
        let mut v = View {
            locals: vec![Local::Folded; n],
            levels: doc.outline.headlines.iter().map(|h| h.level).collect(),
            open: BTreeSet::new(),
            narrow: None,
            prev: None,
            // The app sets the user's choice; a bare view keeps Org's cycle.
            tab_fold: TabFold::Org,
            rows: Vec::new(),
        };
        match initial {
            InitialFold::Startup(s) => match s {
                Startup::Overview => v.set_mode(doc, lines, Mode::Overview),
                Startup::Content => v.set_mode(doc, lines, Mode::Contents),
                Startup::ShowAll => v.set_mode(doc, lines, Mode::ShowAll),
                Startup::ShowEverything => {
                    v.set_mode(doc, lines, Mode::ShowAll);
                    for (i, l) in lines.lines.iter().enumerate() {
                        if matches!(l.kind, LineKind::PropertiesBegin(_) | LineKind::DrawerBegin) {
                            v.open.insert(i);
                        }
                    }
                }
                Startup::ShowLevels(k) => v.set_mode(doc, lines, Mode::Levels(k as usize)),
            },
            InitialFold::Remembered(r) => {
                for (dst, src) in v.locals.iter_mut().zip(r.locals) {
                    *dst = src;
                }
                v.open = r.open_drawers.into_iter().filter(|&i| i < lines.lines.len()).collect();
            }
        }
        v.rows = build(&v.ctx(doc, lines), 0, lines.lines.len());
        v
    }

    /// How Tab acts on a heading from now on.
    pub fn set_tab_fold(&mut self, t: TabFold) {
        self.tab_fold = t;
        self.prev = None;
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    fn ctx<'a>(&'a self, doc: &'a Document, lines: &'a Lines) -> Ctx<'a> {
        Ctx {
            doc,
            lines,
            locals: &self.locals,
            open: &self.open,
            root: self.narrow.as_ref().map(|n| n.root),
            acc_hi: self.acc_lines(lines).end,
        }
    }

    /// The accessible line range.
    fn acc_lines(&self, lines: &Lines) -> Range<usize> {
        self.narrow.as_ref().map_or(0..lines.lines.len(), |n| n.lines.clone())
    }

    /// Replace the rows of lines `lo..hi`.
    fn splice(&mut self, doc: &Document, lines: &Lines, lo: usize, hi: usize) -> RowsChange {
        let a = self.rows.partition_point(|r| r.line < lo);
        let b = self.rows.partition_point(|r| r.line < hi);
        let new = build(&self.ctx(doc, lines), lo, hi);
        let ch = RowsChange { old: a..b, new_len: new.len() };
        self.rows.splice(a..b, new);
        ch
    }

    fn rebuild(&mut self, doc: &Document, lines: &Lines) -> RowsChange {
        let r = self.acc_lines(lines);
        let old_len = self.rows.len();
        self.rows = build(&self.ctx(doc, lines), r.start, r.end);
        RowsChange { old: 0..old_len, new_len: self.rows.len() }
    }

    /// Headline indices in the accessible range.
    fn heading_range(&self, doc: &Document) -> Range<usize> {
        match &self.narrow {
            Some(n) => n.root..doc.outline.headlines[n.root].subtree_end_idx,
            None => 0..doc.outline.headlines.len(),
        }
    }

    fn set_mode(&mut self, doc: &Document, lines: &Lines, mode: Mode) {
        let hr = self.heading_range(doc);
        if let Some(first) = doc.outline.headlines.get(hr.start).filter(|_| !hr.is_empty()) {
            let l0 = first.level;
            for h in hr {
                let level = doc.outline.headlines[h].level;
                self.locals[h] = match mode {
                    Mode::Overview => Local::Folded,
                    Mode::Contents => Local::HeadingsOnly,
                    Mode::ShowAll => Local::Subtree,
                    Mode::Levels(k) => {
                        if level < l0 + k.max(1) - 1 {
                            Local::HeadingsOnly
                        } else {
                            Local::Folded
                        }
                    }
                };
            }
        }
        let r = self.acc_lines(lines);
        let closed: Vec<usize> = self.open.range(r).copied().collect();
        for i in closed {
            self.open.remove(&i);
        }
    }

    pub fn cycle_local(&mut self, doc: &Document, lines: &Lines, point: usize) -> Option<RowsChange> {
        if lines.lines.is_empty() {
            return None;
        }
        let i = lines.line_at(point);
        if !self.acc_lines(lines).contains(&i) {
            return None;
        }
        match lines.lines[i].kind {
            LineKind::Heading(h) => self.cycle_heading(doc, lines, i, h),
            LineKind::PropertiesBegin(_) | LineKind::DrawerBegin => {
                if !self.open.remove(&i) {
                    self.open.insert(i);
                }
                self.prev = None;
                let end = (i..self.acc_lines(lines).end)
                    .find(|&j| lines.lines[j].kind == LineKind::DrawerEnd)
                    .unwrap_or(i);
                Some(self.splice(doc, lines, i, end + 1))
            }
            _ => None,
        }
    }

    fn cycle_heading(&mut self, doc: &Document, lines: &Lines, i: usize, h: usize) -> Option<RowsChange> {
        let o = &doc.outline;
        let sub_end = line_end_of(doc, lines, subtree_range(o, h).end);
        if sub_end <= i + 1 {
            return None; // empty entry
        }
        let first_below = self.rows.partition_point(|r| r.line <= i);
        let below_visible = self.rows.get(first_below).is_some_and(|r| r.line < sub_end);
        let target = if self.tab_fold == TabFold::Toggle {
            // Only this heading flips; descendants keep their own state for the next open.
            if below_visible {
                Local::Folded
            } else {
                Local::Children
            }
        } else if !below_visible {
            if o.headlines[h].first_child.is_some() {
                Local::Children
            } else {
                Local::Subtree
            }
        } else if self.prev == Some(Prev::Local(h, Local::Children)) {
            Local::Subtree
        } else {
            Local::Folded
        };
        match target {
            Local::Subtree => {
                for x in h..o.headlines[h].subtree_end_idx {
                    self.locals[x] = Local::Subtree;
                }
            }
            Local::Children if self.tab_fold == TabFold::Org => {
                self.locals[h] = Local::Children;
                let mut c = o.headlines[h].first_child;
                while let Some(x) = c {
                    self.locals[x] = Local::Folded;
                    c = o.headlines[x].next_sibling;
                }
            }
            t => self.locals[h] = t,
        }
        self.prev = Some(Prev::Local(h, target));
        Some(self.splice(doc, lines, i, sub_end))
    }

    pub fn cycle_global(&mut self, doc: &Document, lines: &Lines) -> RowsChange {
        let next = match self.prev {
            Some(Prev::Global(Global::Overview)) => Global::Contents,
            Some(Prev::Global(Global::Contents)) => Global::ShowAll,
            _ => Global::Overview,
        };
        let mode = match next {
            Global::Overview => Mode::Overview,
            Global::Contents => Mode::Contents,
            Global::ShowAll => Mode::ShowAll,
        };
        self.set_mode(doc, lines, mode);
        self.prev = Some(Prev::Global(next));
        self.rebuild(doc, lines)
    }

    pub fn note_other_command(&mut self) {
        self.prev = None;
    }

    pub fn narrow_to_subtree(&mut self, doc: &Document, lines: &Lines, point: usize) -> Option<RowsChange> {
        let o = &doc.outline;
        let root = heading_index_at(o, point)?;
        if !self.heading_range(doc).contains(&root) {
            return None;
        }
        self.narrow = Some(Narrow::of(doc, lines, root));
        self.prev = None;
        Some(self.rebuild(doc, lines))
    }

    pub fn widen(&mut self, doc: &Document, lines: &Lines) -> Option<RowsChange> {
        self.narrow.take()?;
        self.prev = None;
        Some(self.rebuild(doc, lines))
    }

    pub fn narrowed(&self) -> Option<Range<usize>> {
        self.narrow.as_ref().map(|n| n.bytes.clone())
    }

    /// The row at or before the line holding `point`: for a hidden point, the row that hides it.
    pub fn row_of_point(&self, lines: &Lines, point: usize) -> usize {
        if lines.lines.is_empty() {
            return 0;
        }
        let i = lines.line_at(point);
        self.rows.partition_point(|r| r.line <= i).saturating_sub(1)
    }

    pub fn visible_point(&self, lines: &Lines, point: usize) -> usize {
        if lines.lines.is_empty() || self.rows.is_empty() {
            return point;
        }
        let row = self.rows[self.row_of_point(lines, point)];
        if row.line == lines.line_at(point) {
            point
        } else {
            lines.lines[row.line].start
        }
    }

    pub fn reveal(&mut self, doc: &Document, lines: &Lines, point: usize) -> Option<RowsChange> {
        if lines.lines.is_empty() {
            return None;
        }
        let i = lines.line_at(point);
        if !self.acc_lines(lines).contains(&i) {
            return None;
        }
        let o = &doc.outline;
        let li = &lines.lines[i];
        let root = self.narrow.as_ref().map(|n| n.root);
        // Headlines whose Local must allow the line: ancestors need "not Folded", the owner of a body
        // line needs Children or Subtree.
        let mut outermost: Option<usize> = None;
        if let Some(own) = li.owner {
            let is_heading = matches!(li.kind, LineKind::Heading(_));
            let mut chain = Vec::new();
            let mut c = if is_heading { o.headlines[own].parent } else { Some(own) };
            while let Some(x) = c {
                chain.push(x);
                if Some(x) == root {
                    break;
                }
                c = o.headlines[x].parent;
            }
            for (k, &x) in chain.iter().enumerate().rev() {
                let needs_body = k == 0 && !is_heading;
                let cur = self.locals[x];
                let ok = if needs_body {
                    matches!(cur, Local::Children | Local::Subtree)
                } else {
                    cur != Local::Folded
                };
                if !ok {
                    self.locals[x] = Local::Children;
                    outermost.get_or_insert(x);
                }
            }
        }
        let mut drawer_span: Option<(usize, usize)> = None;
        if matches!(li.kind, LineKind::Property | LineKind::DrawerBody | LineKind::DrawerEnd) {
            let lo = self.acc_lines(lines).start;
            if let Some(b) = (lo..=i).rev().find(|&j| {
                matches!(lines.lines[j].kind, LineKind::PropertiesBegin(_) | LineKind::DrawerBegin)
            }) {
                if self.open.insert(b) {
                    let end = (b..self.acc_lines(lines).end)
                        .find(|&j| lines.lines[j].kind == LineKind::DrawerEnd)
                        .unwrap_or(b);
                    drawer_span = Some((b, end + 1));
                }
            }
        }
        if let Some(x) = outermost {
            let lo = lines.line_at(o.headlines[x].line_start);
            let hi = line_end_of(doc, lines, subtree_range(o, x).end);
            Some(self.splice(doc, lines, lo, hi))
        } else {
            drawer_span.map(|(a, b)| self.splice(doc, lines, a, b))
        }
    }

    /// True when the byte at `offset` is on a line with no row, or is the newline ending a folded
    /// heading or drawer row (the line after it is hidden).
    pub fn is_hidden(&self, lines: &Lines, offset: usize) -> bool {
        if lines.lines.is_empty() || self.rows.is_empty() {
            return false;
        }
        let i = lines.line_at(offset);
        let row = self.rows[self.row_of_point(lines, offset)];
        if row.line != i {
            return true;
        }
        matches!(row.kind, crate::RowKind::FoldedHeading | crate::RowKind::FoldedDrawer { .. })
            && offset >= lines.lines[i].end
            && offset < lines.lines[i].next
    }

    /// Every headline's level as of the last build or patch (an editor compares them across an edit).
    pub fn levels(&self) -> &[usize] {
        &self.levels
    }

    pub fn narrow_root(&self) -> Option<usize> {
        self.narrow.as_ref().map(|n| n.root)
    }

    /// Patch the view after `Document::edit(splices)` returned `r` and `Lines::apply` returned `lc`.
    /// A narrowing follows its root headline; an edit that removes that headline widens.
    pub fn apply_edit(&mut self, doc: &Document, lines: &Lines, splices: &[Splice], r: &Reparse, lc: &LinesChange) -> RowsChange {
        let o = &doc.outline;
        let old_heads = r.heads.clone();
        let sh = |v: usize, d: isize| (v as isize + d) as usize;
        let new_range = old_heads.start..old_heads.start + r.new_heads;
        let same_levels = !r.full
            && r.new_heads == old_heads.len()
            && self.levels[old_heads.clone()]
                .iter()
                .zip(&o.headlines[new_range.clone()])
                .all(|(&l, h)| l == h.level);
        // Locals and levels.
        let fresh_locals: Vec<Local> = (0..r.new_heads)
            .map(|i| self.locals.get(old_heads.start + i).filter(|_| i < old_heads.len()).copied().unwrap_or(Local::Subtree))
            .collect();
        self.locals.splice(old_heads.clone(), fresh_locals);
        self.levels.splice(old_heads.clone(), o.headlines[new_range].iter().map(|h| h.level));
        // Open drawers.
        let line_delta = lc.new_len as isize - lc.old.len() as isize;
        let moved: Vec<usize> = self.open.range(lc.old.start..).copied().collect();
        for i in moved {
            self.open.remove(&i);
            if i >= lc.old.end {
                self.open.insert(sh(i, line_delta));
            }
        }
        self.prev = None;
        // Narrowing.
        let mut widened = false;
        if let Some(n) = self.narrow.take() {
            self.narrow = root_after(doc, &n.head, splices).map(|root| Narrow::of(doc, lines, root));
            widened = self.narrow.is_none();
        }
        // A widened view needs the rows of the whole file, not only the edited ones.
        if same_levels && !widened {
            let a = self.rows.partition_point(|r| r.line < lc.old.start);
            let b = self.rows.partition_point(|r| r.line < lc.old.end);
            // Typing inside a line moves no line: nothing below it to renumber.
            if line_delta != 0 {
                for row in &mut self.rows[b..] {
                    row.line = sh(row.line, line_delta);
                }
            }
            // Only the accessible part of the edited lines has rows.
            let acc = self.acc_lines(lines);
            let (lo, hi) = (lc.old.start.max(acc.start), (lc.old.start + lc.new_len).min(acc.end));
            let new = if lo < hi { build(&self.ctx(doc, lines), lo, hi) } else { Vec::new() };
            let ch = RowsChange { old: a..b, new_len: new.len() };
            self.rows.splice(a..b, new);
            return ch;
        }
        let acc = self.acc_lines(lines);
        let new = build(&self.ctx(doc, lines), acc.start, acc.end);
        for row in &mut self.rows {
            if row.line >= lc.old.end {
                row.line = sh(row.line, line_delta);
            }
        }
        let old = std::mem::replace(&mut self.rows, new);
        let pre = old.iter().zip(&self.rows).take_while(|(a, b)| a == b).count();
        let suf = old[pre..]
            .iter()
            .rev()
            .zip(self.rows[pre..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        RowsChange { old: pre..old.len() - suf, new_len: self.rows.len() - pre - suf }
    }

    /// Fold state of the headings `heads` (clamped to the existing ones).
    pub fn head_folds(&self, heads: Range<usize>) -> Vec<HeadFold> {
        let end = heads.end.min(self.locals.len());
        let start = heads.start.min(end);
        self.locals[start..end].iter().map(|&local| HeadFold { local }).collect()
    }

    /// Write each state list starting at its heading index, then rebuild the rows once.
    pub fn set_head_folds(&mut self, doc: &Document, lines: &Lines, sets: &[(usize, Vec<HeadFold>)]) -> RowsChange {
        for (at, folds) in sets {
            for (i, f) in folds.iter().enumerate() {
                if let Some(l) = self.locals.get_mut(at + i) {
                    *l = f.local;
                }
            }
        }
        self.prev = None;
        self.rebuild(doc, lines)
    }

    pub fn remember(&self) -> Remembered {
        Remembered { locals: self.locals.clone(), open_drawers: self.open.iter().copied().collect() }
    }
}
