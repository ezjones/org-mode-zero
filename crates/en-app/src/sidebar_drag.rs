//! Dragging in the sidebar as a pure question: given the rows, the row being dragged and where the pointer is,
//! what would a drop do and what is drawn? Ported from ezwrite's resolver (no GPUI).
use crate::filter::Filter;
use crate::sidebar_rows::{Row, RowKind};
use std::path::PathBuf;

/// Where the pointer is, as the sidebar sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    /// Over no row and not below them: a release changes nothing.
    Nothing,
    /// Over row `index`, `frac` of the way down it (0 top, 1 bottom).
    Row { index: usize, frac: f32 },
    /// In the empty area below the last row.
    Below,
}

/// Where a heading lands; `offset` is a heading line start in the file `rel`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadingDrop {
    Before { rel: PathBuf, offset: usize },
    After { rel: PathBuf, offset: usize },
    Into { rel: PathBuf, offset: usize },
    FileTop { rel: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropAction {
    MoveHeading { rel: PathBuf, offset: usize, to: HeadingDrop },
    MoveFile { rel: PathBuf, to_dir: PathBuf },
}

/// What the sidebar draws while a plan is the live target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    None,
    /// An insertion line above row `boundary` (`rows.len()` is below the last), indented to `depth`.
    Line { boundary: usize, depth: usize },
    /// The row is highlighted: "drop into".
    Into { row: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropPlan {
    pub action: DropAction,
    pub mark: Mark,
}

/// Which part of a row the pointer is in: where a drop would go.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Zone {
    Top,
    Middle,
    Bottom,
}

pub(crate) fn zone(frac: f32) -> Zone {
    if frac < 0.25 {
        Zone::Top
    } else if frac > 0.75 {
        Zone::Bottom
    } else {
        Zone::Middle
    }
}

/// The first row after row `i` and everything under it (its headings, its folder's contents).
fn end_of(rows: &[Row], i: usize) -> usize {
    let d = rows[i].depth;
    i + 1 + rows[i + 1..].iter().take_while(|r| r.depth > d).count()
}

/// Whether a press on `key` may start a drag: not while a filter hides rows, never a folder or a gone row.
pub fn can_drag(rows: &[Row], key: &str, filter: &Filter) -> bool {
    !filter.is_active() && rows.iter().any(|r| r.key == key && !matches!(r.kind, RowKind::Folder { .. }))
}

/// What dropping the row `from_key` at `pointer` would do; None when that is no target (no mark, no change).
pub fn resolve(rows: &[Row], from_key: &str, pointer: Pointer) -> Option<DropPlan> {
    let at = rows.iter().position(|r| r.key == from_key)?;
    match &rows[at].kind {
        RowKind::Folder { .. } => None,
        RowKind::Heading { rel, offset, .. } => {
            let Pointer::Row { index, frac } = pointer else { return None };
            let target = rows.get(index)?;
            // A drop on the heading itself or inside its subtree is no target.
            if (at..end_of(rows, at)).contains(&index) {
                return None;
            }
            let action = |to| DropAction::MoveHeading { rel: rel.clone(), offset: *offset, to };
            match &target.kind {
                RowKind::Heading { rel: r2, offset: o2, .. } => {
                    let (rel2, off2) = (r2.clone(), *o2);
                    Some(match zone(frac) {
                        Zone::Top => DropPlan { action: action(HeadingDrop::Before { rel: rel2, offset: off2 }), mark: Mark::Line { boundary: index, depth: target.depth } },
                        Zone::Bottom => DropPlan { action: action(HeadingDrop::After { rel: rel2, offset: off2 }), mark: Mark::Line { boundary: end_of(rows, index), depth: target.depth } },
                        Zone::Middle => DropPlan { action: action(HeadingDrop::Into { rel: rel2, offset: off2 }), mark: Mark::Into { row: index } },
                    })
                }
                RowKind::File { rel: r2 } => Some(DropPlan { action: action(HeadingDrop::FileTop { rel: r2.clone() }), mark: Mark::Into { row: index } }),
                RowKind::Folder { .. } => None,
            }
        }
        RowKind::File { rel } => {
            let parent = rel.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            match pointer {
                Pointer::Nothing => None,
                Pointer::Below => {
                    if parent.as_os_str().is_empty() {
                        return None;
                    }
                    Some(DropPlan { action: DropAction::MoveFile { rel: rel.clone(), to_dir: PathBuf::new() }, mark: Mark::Line { boundary: rows.len(), depth: 0 } })
                }
                Pointer::Row { index, .. } => match &rows.get(index)?.kind {
                    RowKind::Folder { rel: dir, .. } if *dir != parent => {
                        Some(DropPlan { action: DropAction::MoveFile { rel: rel.clone(), to_dir: dir.clone() }, mark: Mark::Into { row: index } })
                    }
                    _ => None,
                },
            }
        }
    }
}
