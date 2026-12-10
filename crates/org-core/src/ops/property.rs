//! Set or remove keys of a heading's property drawer, as `Splice`s on that drawer's lines only.

use crate::document::Document;
use crate::ops::splice::{OpError, OpResult, Splice};

fn check_key(key: &str) -> Result<(), OpError> {
    let base = key.strip_suffix('+').unwrap_or(key);
    if base.is_empty() || key.contains(|c: char| c.is_whitespace() || c == ':') {
        Err(OpError::BadPropertyKey)
    } else {
        Ok(())
    }
}

fn check_value(value: &str) -> Result<&str, OpError> {
    if value.contains(['\n', '\r']) {
        Err(OpError::MultilineValue)
    } else {
        Ok(value.trim_matches(|c| c == ' ' || c == '\t'))
    }
}

/// Org's `org-property-format` (`"%-10s %s"`); an empty value leaves just `:KEY:`, as Emacs does.
fn format_line(key: &str, value: &str) -> String {
    if value.is_empty() { format!(":{key}:") } else { format!("{:<10} {}", format!(":{key}:"), value) }
}

fn is_key_or_plus(slot_key: &str, key: &str) -> bool {
    slot_key.strip_suffix('+').unwrap_or(slot_key).eq_ignore_ascii_case(key.strip_suffix('+').unwrap_or(key))
}

/// The value written on one drawer line (`:KEY: value`), without Org's `KEY+` merging.
fn raw_value(line: &str) -> &str {
    let t = line.trim_matches(|c| c == ' ' || c == '\t');
    let rest = t.strip_prefix(':').unwrap_or(t);
    rest.find(':').map_or("", |i| rest[i + 1..].trim_matches(|c| c == ' ' || c == '\t'))
}

/// One line of the drawer while the changes are applied.
struct Slot {
    key: String,
    value: String,
    /// The original line (without its newline), or `None` for an appended one.
    orig: Option<(usize, usize)>,
    changed: bool,
    deleted: bool,
}

pub fn set_property(doc: &Document, idx: usize, key: &str, value: &str) -> Result<OpResult, OpError> {
    update_properties(doc, idx, &[(key, Some(value))])
}

/// Removes every `KEY` and `KEY+` line; a missing key is `Err(NoSuchProperty)`.
pub fn remove_property(doc: &Document, idx: usize, key: &str) -> Result<OpResult, OpError> {
    check_key(key)?;
    let h = doc.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    let has = h.properties.as_ref().is_some_and(|d| d.entries.iter().any(|p| is_key_or_plus(&p.key, key)));
    if !has {
        return Err(OpError::NoSuchProperty);
    }
    update_properties(doc, idx, &[(key, None)])
}

/// Each change sets (`Some`) or removes (`None`) one key of heading `idx`'s drawer, in order; a missing
/// key's removal is a no-op here. One call, non-overlapping splices.
pub fn update_properties(doc: &Document, idx: usize, changes: &[(&str, Option<&str>)]) -> Result<OpResult, OpError> {
    let h = doc.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    let mut checked = Vec::with_capacity(changes.len());
    for (k, v) in changes {
        check_key(k)?;
        checked.push((*k, v.map(check_value).transpose()?));
    }
    let text = doc.text.as_str();
    let nl = doc.newline();
    let drawer = h.properties.as_ref();
    let mut slots: Vec<Slot> = drawer
        .map(|d| {
            d.entries
                .iter()
                .map(|p| Slot {
                    key: p.key.clone(),
                    value: raw_value(&text[p.line.clone()]).to_string(),
                    orig: Some((p.line.start, p.line.end)),
                    changed: false,
                    deleted: false,
                })
                .collect()
        })
        .unwrap_or_default();
    let had = slots.len();
    for (key, value) in checked {
        match value {
            Some(v) => match slots.iter().position(|s| !s.deleted && s.key.eq_ignore_ascii_case(key)) {
                Some(i) => {
                    if slots[i].value != v {
                        slots[i].value = v.to_string();
                        slots[i].key = key.to_string();
                        slots[i].changed = true;
                    }
                }
                None => slots.push(Slot { key: key.to_string(), value: v.to_string(), orig: None, changed: true, deleted: false }),
            },
            None => {
                // Org deletes every `KEY` and `KEY+` line.
                for s in slots.iter_mut().filter(|s| !s.deleted && is_key_or_plus(&s.key, key)) {
                    s.deleted = true;
                }
            }
        }
    }
    // Appended lines that were deleted again leave nothing behind.
    slots.retain(|s| s.orig.is_some() || !s.deleted);
    let caret = h.line_start;
    if !slots.iter().any(|s| s.changed || s.deleted) {
        return Ok(OpResult { splices: vec![], caret });
    }
    let splices = match drawer {
        None => {
            let lines: String = slots.iter().map(|s| format!("{}{nl}", format_line(&s.key, &s.value))).collect();
            let at = match &h.planning {
                Some(r) => text[r.end..].find('\n').map_or(text.len(), |i| r.end + i + 1),
                None => h.next_line,
            };
            let lead = if at == text.len() && !text.ends_with('\n') { nl } else { "" };
            vec![Splice { from: at, to: at, insert: format!("{lead}:PROPERTIES:{nl}{lines}:END:{nl}") }]
        }
        Some(d) => {
            let live = slots.iter().filter(|s| !s.deleted).count();
            if live == 0 && had > 0 {
                vec![Splice { from: d.range.start, to: d.range.end, insert: String::new() }]
            } else {
                let mut out = Vec::new();
                let mut appended = String::new();
                for s in &slots {
                    match s.orig {
                        Some((from, to)) if s.deleted => {
                            let rest = &text[to..];
                            let eol = if rest.starts_with("\r\n") { 2 } else { usize::from(rest.starts_with('\n')) };
                            out.push(Splice { from, to: to + eol, insert: String::new() });
                        }
                        Some((from, to)) if s.changed => {
                            out.push(Splice { from, to, insert: format_line(&s.key, &s.value) });
                        }
                        Some(_) => {}
                        None => appended.push_str(&format!("{}{nl}", format_line(&s.key, &s.value))),
                    }
                }
                if !appended.is_empty() {
                    let body = text[d.range.clone()].trim_end_matches(['\n', '\r']);
                    let end_line = d.range.start + body.rfind('\n').map_or(0, |i| i + 1);
                    out.push(Splice { from: end_line, to: end_line, insert: appended });
                }
                out
            }
        }
    };
    Ok(OpResult { splices, caret })
}
