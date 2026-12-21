//! Edit heading tags (`:tag1:tag2:`) as minimal byte `Splice`s on the heading line only.

use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;
use crate::planning::tight;

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '%')
}

fn is_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// Whether `tag` is a non-empty valid Org tag (`[[:alnum:]_@#%]+`).
pub fn is_valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.chars().all(is_tag_char)
}

/// Parse user tag input accepting colon-separated (`:work:urgent:`, `work:urgent`),
/// comma-separated, or whitespace-separated tag lists.
///
/// Trims whitespace, deduplicates while preserving first-seen order, returns an empty `Vec` for
/// blank input, and rejects newlines or invalid tag characters with [`OpError::InvalidTarget`].
pub fn parse_tags_input(input: &str) -> Result<Vec<String>, OpError> {
    if input.contains(['\n', '\r']) {
        return Err(OpError::InvalidTarget);
    }
    let mut out: Vec<String> = Vec::new();
    for raw in input.split([':', ',', ' ', '\t']) {
        if raw.is_empty() {
            continue;
        }
        if !is_valid_tag(raw) {
            return Err(OpError::InvalidTarget);
        }
        if !out.iter().any(|existing| existing.as_str() == raw) {
            out.push(raw.to_string());
        }
    }
    Ok(out)
}

fn format_tags(tags: &[&str]) -> String {
    let mut out = String::new();
    if tags.is_empty() {
        return out;
    }
    out.push(':');
    for tag in tags {
        out.push_str(tag);
        out.push(':');
    }
    out
}

/// Set heading `idx`'s tags to `tags` (deduplicated in order), touching only bytes inside that
/// heading's line (excluding its line ending).
///
/// Idempotent: returns empty splices when the heading already has the exact same tag list.
/// When clearing all tags, strips separator whitespace before the old tag block while preserving
/// the mandatory space after the leading `*` stars on empty-title headings.
pub fn set_tags(doc: &Document, idx: usize, tags: &[&str]) -> Result<OpResult, OpError> {
    let h = doc.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    let mut clean: Vec<&str> = Vec::with_capacity(tags.len());
    for &tag in tags {
        if !is_valid_tag(tag) {
            return Err(OpError::InvalidTarget);
        }
        if !clean.contains(&tag) {
            clean.push(tag);
        }
    }

    let text = doc.text.as_str();
    let ls = h.line_start;
    let mut end = h.line_end;
    if text[ls..end].ends_with('\r') {
        end -= 1;
    }

    if h.tag_list(text) == clean {
        return Ok(OpResult { splices: Vec::new(), caret: ls });
    }

    let bytes = text.as_bytes();
    // Never remove the mandatory space immediately after the leading `*` stars.
    let min_keep = (ls + h.level + 1).min(end);

    let splice = match (&h.tags, clean.is_empty()) {
        (Some(tag_range), true) => {
            let mut from = tag_range.start;
            while from > min_keep && is_ws(bytes[from - 1]) {
                from -= 1;
            }
            Some(Splice { from, to: end, insert: String::new() })
        }
        (Some(tag_range), false) => {
            let formatted = format_tags(&clean);
            tight(tag_range.start, &text[tag_range.start..end], &formatted)
        }
        (None, true) => None,
        (None, false) => {
            let mut from = end;
            while from > min_keep && is_ws(bytes[from - 1]) {
                from -= 1;
            }
            let formatted = format_tags(&clean);
            let insert = if from > ls && is_ws(bytes[from - 1]) {
                formatted
            } else {
                format!(" {formatted}")
            };
            tight(from, &text[from..end], &insert)
        }
    };

    let splices: Vec<Splice> = splice.into_iter().collect();
    Ok(OpResult { splices, caret: ls })
}

/// Toggle `tag` on heading `idx`: removes it if present, appends it if absent.
pub fn toggle_tag(doc: &Document, idx: usize, tag: &str) -> Result<OpResult, OpError> {
    let h = doc.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    if !is_valid_tag(tag) {
        return Err(OpError::InvalidTarget);
    }
    let current = h.tag_list(&doc.text);
    let next: Vec<&str> = if current.contains(&tag) {
        current.into_iter().filter(|&t| t != tag).collect()
    } else {
        let mut v = current;
        v.push(tag);
        v
    };
    set_tags(doc, idx, &next)
}
