use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;
use crate::outline::heading_index_at;

fn relevel(doc: &Document, caret: usize, up: bool, subtree: bool) -> Result<OpResult, OpError> {
    let o = &doc.outline;
    let idx = heading_index_at(o, caret).ok_or(OpError::NotOnHeading)?;
    let root = &o.headlines[idx];
    if up && root.level <= 1 {
        return Err(OpError::AlreadyTopLevel);
    }
    let end = if subtree { root.subtree_end_idx } else { idx + 1 };
    let splices = o.headlines[idx..end]
        .iter()
        .map(|h| {
            if up {
                Splice { from: h.line_start, to: h.line_start + 1, insert: String::new() }
            } else {
                Splice { from: h.line_start, to: h.line_start, insert: "*".into() }
            }
        })
        .collect();
    Ok(OpResult { splices, caret: root.line_start })
}

pub fn promote(doc: &Document, caret: usize) -> Result<OpResult, OpError> { relevel(doc, caret, true, false) }
pub fn demote(doc: &Document, caret: usize) -> Result<OpResult, OpError> { relevel(doc, caret, false, false) }
pub fn promote_subtree(doc: &Document, caret: usize) -> Result<OpResult, OpError> { relevel(doc, caret, true, true) }
pub fn demote_subtree(doc: &Document, caret: usize) -> Result<OpResult, OpError> { relevel(doc, caret, false, true) }
