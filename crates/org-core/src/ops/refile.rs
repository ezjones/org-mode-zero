use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;
use crate::outline::{heading_index_at, subtree_range};
use crate::scan::parse_outline;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefileTarget {
    Heading(usize),
    FileTop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    pub removal: Splice,
    pub subtree: String,
    pub level: usize,
}

pub fn extract_subtree(doc: &Document, caret: usize) -> Result<Extracted, OpError> {
    let idx = heading_index_at(&doc.outline, caret).ok_or(OpError::NotOnHeading)?;
    let r = subtree_range(&doc.outline, idx);
    Ok(Extracted {
        removal: Splice { from: r.start, to: r.end, insert: String::new() },
        subtree: doc.text[r].to_string(),
        level: doc.outline.headlines[idx].level,
    })
}

/// Re-level the headlines of `subtree` so its root (at `level`) becomes `new_level`; optionally
/// convert every line ending to the destination's style.
pub(crate) fn prepare(doc: &Document, subtree: &str, level: usize, new_level: usize, convert: bool) -> String {
    let o = parse_outline(subtree, &doc.settings);
    let mut out = String::with_capacity(subtree.len() + 16);
    let mut pos = 0;
    for h in &o.headlines {
        out.push_str(&subtree[pos..h.line_start]);
        let lv = (h.level + new_level).saturating_sub(level).max(1);
        out.push_str(&"*".repeat(lv));
        pos = h.line_start + h.level;
    }
    out.push_str(&subtree[pos..]);
    if convert {
        let unix = out.replace("\r\n", "\n");
        if doc.newline() == "\r\n" { unix.replace('\n', "\r\n") } else { unix }
    } else {
        out
    }
}

/// Build the insert splice for `subtree` at the end of `target`'s subtree (or the file). `removal`,
/// if given, is a splice of the same document that is applied together with the insert.
pub(crate) fn place(
    doc: &Document,
    target: RefileTarget,
    subtree: &str,
    level: usize,
    convert: bool,
    removal: Option<&Splice>,
) -> Result<(Splice, usize), OpError> {
    let o = &doc.outline;
    let (at, new_level) = match target {
        RefileTarget::FileTop => (doc.text.len(), 1),
        RefileTarget::Heading(t) => {
            let h = o.headlines.get(t).ok_or(OpError::InvalidTarget)?;
            (h.subtree_end, h.level + 1)
        }
    };
    Ok(place_at(doc, at, new_level, subtree, level, convert, removal))
}

/// Like `place`, with the insert point `at` and the subtree root's new level given.
pub(crate) fn place_at(
    doc: &Document,
    at: usize,
    new_level: usize,
    subtree: &str,
    level: usize,
    convert: bool,
    removal: Option<&Splice>,
) -> (Splice, usize) {
    let len = doc.text.len();
    let start = if doc.outline.bom { 3 } else { 0 };
    let nl = doc.newline();
    let body = prepare(doc, subtree, level, new_level, convert);
    // Does the text right before the insert point (after the removal) end a line?
    let removed_to_end = removal.is_some_and(|r| r.to == at);
    let lead = at == len && at > start && !doc.text.ends_with('\n') && !removed_to_end;
    // Is there text after the insert point once the removal is applied?
    let after = match removal {
        Some(r) if r.from >= at => (len - at) - (r.to - r.from),
        _ => len - at,
    };
    let mut insert = String::with_capacity(body.len() + 2);
    if lead {
        insert.push_str(nl);
    }
    insert.push_str(&body);
    if after > 0 && !body.ends_with('\n') {
        insert.push_str(nl);
    }
    let caret_in_old = at + usize::from(lead) * nl.len();
    (Splice { from: at, to: at, insert }, caret_in_old)
}

pub fn insert_subtree(doc: &Document, target: RefileTarget, subtree: &str, level: usize) -> Result<OpResult, OpError> {
    let (splice, caret) = place(doc, target, subtree, level, true, None)?;
    Ok(OpResult { splices: vec![splice], caret })
}

pub fn refile(doc: &Document, caret: usize, target: RefileTarget) -> Result<OpResult, OpError> {
    let idx = heading_index_at(&doc.outline, caret).ok_or(OpError::NotOnHeading)?;
    if let RefileTarget::Heading(t) = target {
        let root = &doc.outline.headlines[idx];
        if t >= idx && t < root.subtree_end_idx {
            return Err(OpError::InvalidTarget);
        }
    }
    let e = extract_subtree(doc, caret)?;
    let (ins, caret_old) = place(doc, target, &e.subtree, e.level, false, Some(&e.removal))?;
    let removed = e.removal.to - e.removal.from;
    let caret = if ins.from >= e.removal.to { caret_old - removed } else { caret_old };
    Ok(OpResult { splices: vec![e.removal, ins], caret })
}
