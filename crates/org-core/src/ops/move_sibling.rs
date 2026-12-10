use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;
use crate::outline::heading_index_at;

/// Swap subtree `first` with its next sibling `second`; returns the splice and the new start of
/// whichever subtree `follow` names (offset-preserving).
fn swap(doc: &Document, first: usize, second: usize, caret: usize, caret_in_second: bool) -> OpResult {
    let o = &doc.outline;
    let (a, b) = (&o.headlines[first], &o.headlines[second]);
    let a_text = &doc.text[a.line_start..a.subtree_end];
    let b_text = &doc.text[b.line_start..b.subtree_end];
    let nl = doc.newline();
    let mut insert = String::with_capacity(a_text.len() + b_text.len() + nl.len());
    insert.push_str(b_text);
    if !b_text.ends_with('\n') {
        insert.push_str(nl);
    }
    insert.push_str(a_text);
    let new_caret = if caret_in_second {
        a.line_start + (caret - b.line_start)
    } else {
        let b_len = b_text.len() + if b_text.ends_with('\n') { 0 } else { nl.len() };
        a.line_start + b_len + (caret - a.line_start)
    };
    OpResult { splices: vec![Splice { from: a.line_start, to: b.subtree_end, insert }], caret: new_caret }
}

pub fn move_up(doc: &Document, caret: usize) -> Result<OpResult, OpError> {
    let idx = heading_index_at(&doc.outline, caret).ok_or(OpError::NotOnHeading)?;
    let prev = doc.outline.headlines[idx].prev_sibling.ok_or(OpError::NoSibling)?;
    Ok(swap(doc, prev, idx, caret, true))
}

pub fn move_down(doc: &Document, caret: usize) -> Result<OpResult, OpError> {
    let idx = heading_index_at(&doc.outline, caret).ok_or(OpError::NotOnHeading)?;
    let next = doc.outline.headlines[idx].next_sibling.ok_or(OpError::NoSibling)?;
    Ok(swap(doc, idx, next, caret, false))
}
