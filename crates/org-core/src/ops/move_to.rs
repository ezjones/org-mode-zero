use super::refile::{place_at, prepare};
use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;

/// Where a moved or inserted subtree goes, as heading indices of the same document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest {
    Before(usize),
    After(usize),
    /// The last child of the heading.
    Into(usize),
    /// Level 1, at the end of the file.
    FileTop,
}

/// Old heading indices `from` now start at new index `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub from: std::ops::Range<usize>,
    pub to: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOp {
    pub op: OpResult,
    pub moved: Vec<Moved>,
}

/// The landing index, the insert offset and the new root level for `dest`.
fn resolve(doc: &Document, dest: Dest) -> Result<(usize, usize, usize), OpError> {
    let o = &doc.outline;
    let get = |t: usize| o.headlines.get(t).ok_or(OpError::InvalidTarget);
    Ok(match dest {
        Dest::Before(t) => (t, get(t)?.line_start, get(t)?.level),
        Dest::After(t) => (get(t)?.subtree_end_idx, get(t)?.subtree_end, get(t)?.level),
        Dest::Into(t) => (get(t)?.subtree_end_idx, get(t)?.subtree_end, get(t)?.level + 1),
        Dest::FileTop => (o.headlines.len(), doc.text.len(), 1),
    })
}

fn target_index(dest: Dest) -> Option<usize> {
    match dest {
        Dest::Before(t) | Dest::After(t) | Dest::Into(t) => Some(t),
        Dest::FileTop => None,
    }
}

pub fn move_to(doc: &Document, idx: usize, dest: Dest) -> Result<MoveOp, OpError> {
    let o = &doc.outline;
    let root = o.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    let (i, e) = (idx, root.subtree_end_idx);
    let (k, at, new_level) = resolve(doc, dest)?;
    if let Some(t) = target_index(dest) {
        let inside = t > i && t < e;
        if inside || (t == i && matches!(dest, Dest::Into(_))) {
            return Err(OpError::IntoOwnSubtree);
        }
    }
    if k > i && k < e {
        return Err(OpError::IntoOwnSubtree);
    }
    let (start, end) = (root.line_start, root.subtree_end);
    let subtree = &doc.text[start..end];
    if k == i || k == e {
        if new_level == root.level {
            return Ok(MoveOp { op: OpResult { splices: vec![], caret: start }, moved: vec![] });
        }
        let insert = prepare(doc, subtree, root.level, new_level, false);
        let splice = Splice { from: start, to: end, insert };
        return Ok(MoveOp { op: OpResult { splices: vec![splice], caret: start }, moved: vec![] });
    }
    let removal = Splice { from: start, to: end, insert: String::new() };
    let (ins, caret_old) = place_at(doc, at, new_level, subtree, root.level, false, Some(&removal));
    let caret = if ins.from >= end { caret_old - (end - start) } else { caret_old };
    let n = e - i;
    let moved = if k < i {
        vec![Moved { from: i..e, to: k }, Moved { from: k..i, to: k + n }]
    } else {
        vec![Moved { from: i..e, to: k - n }, Moved { from: e..k, to: i }]
    };
    Ok(MoveOp { op: OpResult { splices: vec![removal, ins], caret }, moved })
}

/// Insert another document's `subtree` (root at `level`) at `dest`, converting its line endings
/// to this document's.
pub fn insert_at(doc: &Document, dest: Dest, subtree: &str, level: usize) -> Result<OpResult, OpError> {
    let (_, at, new_level) = resolve(doc, dest)?;
    let (splice, caret) = place_at(doc, at, new_level, subtree, level, true, None);
    Ok(OpResult { splices: vec![splice], caret })
}
