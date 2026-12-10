//! Set or remove keys of the file-level property drawer, as `Splice`s on its lines only.

use crate::document::Document;
use crate::ops::splice::Splice;
use crate::scan::bom_len;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyError {
    BadKey,
    BadValue,
}

fn check_key(key: &str) -> Result<(), PropertyError> {
    if key.is_empty() || key.ends_with('+') || key.contains(|c: char| c.is_whitespace() || c == ':') {
        Err(PropertyError::BadKey)
    } else {
        Ok(())
    }
}

fn check_value(value: &str) -> Result<&str, PropertyError> {
    let v = value.trim_matches(|c| c == ' ' || c == '\t');
    if v.is_empty() || v.contains(['\n', '\r']) {
        Err(PropertyError::BadValue)
    } else {
        Ok(v)
    }
}

/// Org's `org-property-format`: `"%-10s %s"`.
fn format_line(key: &str, value: &str) -> String {
    format!("{:<10} {}", format!(":{key}:"), value)
}

/// One line of the drawer while the changes are applied.
struct Slot {
    key: String,
    value: String,
    /// The original line `line` range or `None` for an appended one.
    orig: Option<(usize, usize)>,
    changed: bool,
    deleted: bool,
}

/// Each change sets (`Some(value)`) or removes (`None`) one key of the file-level drawer, in order.
pub fn update_file_properties(doc: &Document, changes: &[(&str, Option<&str>)]) -> Result<Vec<Splice>, PropertyError> {
    let mut checked = Vec::with_capacity(changes.len());
    for (k, v) in changes {
        check_key(k)?;
        checked.push((*k, v.map(check_value).transpose()?));
    }
    let text = doc.text.as_str();
    let nl = doc.newline();
    let drawer = doc.outline.file_properties.as_ref();
    let mut slots: Vec<Slot> = drawer
        .map(|d| {
            d.entries
                .iter()
                .map(|p| Slot {
                    key: p.key.clone(),
                    value: p.value.clone(),
                    orig: Some((p.line.start, p.line.end)),
                    changed: false,
                    deleted: false,
                })
                .collect()
        })
        .unwrap_or_default();
    let had = slots.len();
    for (key, value) in checked {
        let at = slots.iter().position(|s| !s.deleted && s.key.eq_ignore_ascii_case(key));
        let at = if value.is_none() {
            slots.iter().position(|s| !s.deleted && is_key_or_plus(&s.key, key))
        } else {
            at
        };
        match (at, value) {
            (Some(i), Some(v)) => {
                if slots[i].value != v {
                    slots[i].value = v.to_string();
                    slots[i].key = key.to_string();
                    slots[i].changed = true;
                }
            }
            (Some(_), None) => {
                // Org deletes every `KEY` and `KEY+` line.
                for s in slots.iter_mut().filter(|s| !s.deleted && is_key_or_plus(&s.key, key)) {
                    s.deleted = true;
                }
            }
            (None, Some(v)) => {
                slots.push(Slot { key: key.to_string(), value: v.to_string(), orig: None, changed: true, deleted: false })
            }
            (None, None) => {}
        }
    }
    // Appended lines that were deleted again leave nothing behind.
    slots.retain(|s| s.orig.is_some() || !s.deleted);
    let touched = slots.iter().any(|s| s.changed || s.deleted);
    if !touched {
        return Ok(vec![]);
    }
    match drawer {
        None => {
            let lines: String = slots.iter().map(|s| format!("{}{nl}", format_line(&s.key, &s.value))).collect();
            let mut at = bom_len(text);
            // Org puts the drawer after leading `# ` comment lines, never after blank lines or keywords.
            while at < text.len() {
                let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
                let t = text[at..end].trim_matches(|c: char| c == ' ' || c == '\t' || c == '\r' || c == '\n');
                if t == "#" || t.starts_with("# ") {
                    at = end;
                } else {
                    break;
                }
            }
            let lead = if at == text.len() && at > bom_len(text) && !text.ends_with('\n') { nl } else { "" };
            Ok(vec![Splice { from: at, to: at, insert: format!("{lead}:PROPERTIES:{nl}{lines}:END:{nl}") }])
        }
        Some(d) => {
            let live = slots.iter().filter(|s| !s.deleted).count();
            if live == 0 && had > 0 {
                return Ok(vec![Splice { from: d.range.start, to: d.range.end, insert: String::new() }]);
            }
            let mut out = Vec::new();
            let mut appended = String::new();
            for s in &slots {
                match s.orig {
                    Some((from, to)) if s.deleted => {
                        let rest = &text[to..];
                        let eol = if rest.starts_with("\r\n") { 2 } else { usize::from(rest.starts_with('\n')) };
                        out.push(Splice { from: line_start(text, from), to: to + eol, insert: String::new() });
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
            Ok(out)
        }
    }
}

fn is_key_or_plus(slot_key: &str, key: &str) -> bool {
    let k = slot_key.strip_suffix('+').unwrap_or(slot_key);
    k.eq_ignore_ascii_case(key)
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

pub fn set_file_property(doc: &Document, key: &str, value: &str) -> Result<Vec<Splice>, PropertyError> {
    update_file_properties(doc, &[(key, Some(value))])
}

pub fn remove_file_property(doc: &Document, key: &str) -> Result<Vec<Splice>, PropertyError> { // gate: allowed
    update_file_properties(doc, &[(key, None)])
}
