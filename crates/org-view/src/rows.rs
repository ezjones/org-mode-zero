//! Visible rows: which lines show, and how.
use crate::fold::Local;
use crate::lines::{LineKind, Lines};
use org_core::Document;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Line,
    /// A headline whose next line is hidden by a fold (drawn with `" …"`).
    FoldedHeading,
    /// A closed drawer (property drawers included): one row on its first line.
    FoldedDrawer { entries: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub kind: RowKind,
}

/// Row indices of the list before the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowsChange {
    pub old: Range<usize>,
    pub new_len: usize,
}

/// The rows a fold change touched, in the new row list (pure data: what the editor may animate).
/// `first_row` is where the change starts (the toggled heading's own row when it is the first to
/// change); `last_row` is the last row of the new list inside the change (equal to `first_row` when
/// the change only removed rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldDelta {
    pub first_row: usize,
    pub last_row: usize,
}

impl FoldDelta {
    /// Rows of the new list inside the change.
    pub fn len(&self) -> usize {
        self.last_row - self.first_row + 1
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn contains(&self, row: usize) -> bool {
        (self.first_row..=self.last_row).contains(&row)
    }
}

impl RowsChange {
    /// The changed rows of the new list.
    pub fn fold_delta(&self) -> FoldDelta {
        FoldDelta { first_row: self.old.start, last_row: (self.old.start + self.new_len).saturating_sub(1).max(self.old.start) }
    }

    /// How many rows appeared (positive) or went (negative).
    pub fn row_shift(&self) -> isize {
        self.new_len as isize - self.old.len() as isize
    }
}

pub(crate) struct Ctx<'a> {
    pub doc: &'a Document,
    pub lines: &'a Lines,
    pub locals: &'a [Local],
    pub open: &'a BTreeSet<usize>,
    /// Narrowed root headline.
    pub root: Option<usize>,
    /// End (exclusive) of the accessible line range.
    pub acc_hi: usize,
}

impl Ctx<'_> {
    fn parent(&self, h: usize) -> Option<usize> {
        self.doc.outline.headlines[h].parent
    }

    /// Headline `h` is shown: every ancestor (up to the narrowed root) is not `Folded`.
    fn vis(&self, memo: &mut HashMap<usize, bool>, h: usize) -> bool {
        let mut chain = Vec::new();
        let mut c = h;
        let mut v = loop {
            if let Some(&v) = memo.get(&c) {
                break v;
            }
            if Some(c) == self.root {
                memo.insert(c, true);
                break true;
            }
            match self.parent(c) {
                None => {
                    memo.insert(c, true);
                    break true;
                }
                Some(p) => {
                    chain.push(c);
                    c = p;
                }
            }
        };
        let mut pid = c;
        for &x in chain.iter().rev() {
            v = v && self.locals[pid] != Local::Folded;
            memo.insert(x, v);
            pid = x;
        }
        v
    }

    fn body_vis(&self, memo: &mut HashMap<usize, bool>, owner: Option<usize>) -> bool {
        match owner {
            None => true,
            Some(o) => self.vis(memo, o) && matches!(self.locals[o], Local::Children | Local::Subtree),
        }
    }

    fn line_vis_after_heading(&self, memo: &mut HashMap<usize, bool>, i: usize) -> bool {
        let li = &self.lines.lines[i];
        match li.kind {
            LineKind::Heading(h) => self.vis(memo, h),
            _ => self.body_vis(memo, li.owner),
        }
    }

    fn drawer_entries(&self, begin: usize) -> usize {
        let mut n = 0;
        for l in &self.lines.lines[begin + 1..self.acc_hi.max(begin + 1)] {
            match l.kind {
                LineKind::DrawerEnd => break,
                LineKind::Property | LineKind::DrawerBody => n += 1,
                _ => {}
            }
        }
        n
    }
}

/// Rows for lines `lo..hi`, which must start at a headline, a drawer's first line or line 0.
pub(crate) fn build(c: &Ctx, lo: usize, hi: usize) -> Vec<Row> {
    let mut memo = HashMap::new();
    let mut rows = Vec::new();
    // Inside a drawer: are its inner lines shown?
    let mut drawer: Option<bool> = None;
    for i in lo..hi {
        let li = &c.lines.lines[i];
        match li.kind {
            LineKind::Heading(h) => {
                drawer = None;
                if c.vis(&mut memo, h) {
                    let hidden_next =
                        i + 1 < c.acc_hi && !c.line_vis_after_heading(&mut memo, i + 1);
                    let kind = if hidden_next { RowKind::FoldedHeading } else { RowKind::Line };
                    rows.push(Row { line: i, kind });
                }
            }
            LineKind::PropertiesBegin(_) | LineKind::DrawerBegin => {
                if c.body_vis(&mut memo, li.owner) {
                    if c.open.contains(&i) {
                        rows.push(Row { line: i, kind: RowKind::Line });
                        drawer = Some(true);
                    } else {
                        let entries = c.drawer_entries(i);
                        rows.push(Row { line: i, kind: RowKind::FoldedDrawer { entries } });
                        drawer = Some(false);
                    }
                } else {
                    drawer = Some(false);
                }
            }
            LineKind::Property | LineKind::DrawerBody | LineKind::DrawerEnd if drawer.is_some() => {
                if drawer == Some(true) {
                    rows.push(Row { line: i, kind: RowKind::Line });
                }
                if li.kind == LineKind::DrawerEnd {
                    drawer = None;
                }
            }
            _ => {
                if c.body_vis(&mut memo, li.owner) {
                    rows.push(Row { line: i, kind: RowKind::Line });
                }
            }
        }
    }
    rows
}
