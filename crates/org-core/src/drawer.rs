//! Planning lines and property drawers.
use crate::document::Document;
use crate::outline::{Property, PropertyDrawer};
use std::ops::Range;

/// `(content_end, next_line)` of the line starting at `pos`; `\r` before `\n` is not content.
pub(crate) fn line_bounds(text: &str, pos: usize) -> (usize, usize) {
    let b = text.as_bytes();
    let (mut end, next) = match text[pos..].find('\n') {
        Some(n) => (pos + n, pos + n + 1),
        None => (text.len(), text.len()),
    };
    if end > pos && b[end - 1] == b'\r' && next > end {
        end -= 1;
    }
    (end, next)
}

fn trim_blanks(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t')
}

/// The planning line at `pos` (a line start): range from its first keyword to the end of content.
pub(crate) fn parse_planning(text: &str, pos: usize, limit: usize) -> Option<Range<usize>> {
    if pos >= limit {
        return None;
    }
    let (end, _) = line_bounds(text, pos);
    let line = &text[pos..end];
    let trimmed = line.trim_start_matches(|c| c == ' ' || c == '\t');
    if ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|k| trimmed.starts_with(k)) {
        Some(pos + (line.len() - trimmed.len())..end)
    } else {
        None
    }
}

/// `:KEY: value`, `:KEY+: value`, `:KEY:`.
fn parse_property_line(text: &str, pos: usize, end: usize) -> Option<Property> {
    let line = &text[pos..end];
    let t = trim_blanks(line);
    let rest = t.strip_prefix(':')?;
    let close = rest.find(':')?;
    let key = &rest[..close];
    let base = key.strip_suffix('+').unwrap_or(key);
    if base.is_empty() || key.chars().any(char::is_whitespace) {
        return None;
    }
    let after = &rest[close + 1..];
    if !after.is_empty() && !after.starts_with(|c| c == ' ' || c == '\t') {
        return None;
    }
    Some(Property { key: key.to_string(), value: trim_blanks(after).to_string(), line: pos..end })
}

/// A property drawer starting at line start `pos`, which must close before `limit`.
pub(crate) fn parse_property_drawer(text: &str, pos: usize, limit: usize) -> Option<PropertyDrawer> {
    if pos >= limit {
        return None;
    }
    let (end, mut next) = line_bounds(text, pos);
    if !trim_blanks(&text[pos..end]).eq_ignore_ascii_case(":PROPERTIES:") {
        return None;
    }
    let mut entries: Vec<Property> = Vec::new();
    loop {
        if next >= limit {
            return None;
        }
        let (e, n) = line_bounds(text, next);
        if trim_blanks(&text[next..e]).eq_ignore_ascii_case(":END:") {
            return Some(PropertyDrawer { range: pos..n, entries });
        }
        let p = parse_property_line(text, next, e)?;
        if let Some(base) = p.key.strip_suffix('+') {
            // `KEY+` appends to an earlier `KEY`, with a space.
            if let Some(b) = entries.iter_mut().find(|q| q.key.eq_ignore_ascii_case(base)) {
                b.value.push(' ');
                b.value.push_str(&p.value);
            }
        }
        entries.push(p);
        next = n;
    }
}

/// The file-level drawer: the first preamble line that is neither blank nor a comment.
pub(crate) fn parse_file_drawer(text: &str, start: usize, preamble_end: usize) -> Option<PropertyDrawer> {
    let mut pos = start;
    while pos < preamble_end {
        let (end, next) = line_bounds(text, pos);
        let t = trim_blanks(&text[pos..end]);
        if t.is_empty() || t == "#" || t.starts_with("# ") {
            pos = next;
            continue;
        }
        return parse_property_drawer(text, pos, preamble_end);
    }
    None
}

pub(crate) fn drawer_lookup<'a>(d: &'a PropertyDrawer, key: &str) -> Option<&'a str> {
    let plus = format!("{key}+");
    d.entries
        .iter()
        .find(|p| p.key.eq_ignore_ascii_case(key))
        .or_else(|| d.entries.iter().find(|p| p.key.eq_ignore_ascii_case(&plus)))
        .map(|p| p.value.as_str())
}

/// Headline drawer properties, then file-level ones (`#+PROPERTY:` and the file drawer) not
/// overridden by it. The flag is true for file-level values.
pub fn properties_with_file_level<'a>(doc: &'a Document, idx: usize) -> Vec<(&'a str, &'a str, bool)> {
    let mut out: Vec<(&'a str, &'a str, bool)> = Vec::new();
    let is_plus_with_base = |d: &PropertyDrawer, p: &Property| {
        p.key.strip_suffix('+').is_some_and(|b| d.entries.iter().any(|q| q.key.eq_ignore_ascii_case(b)))
    };
    let push_drawer = |out: &mut Vec<(&'a str, &'a str, bool)>, d: &'a PropertyDrawer, file: bool| {
        for p in &d.entries {
            if is_plus_with_base(d, p) || out.iter().any(|(k, _, _)| k.eq_ignore_ascii_case(&p.key)) {
                continue;
            }
            out.push((p.key.as_str(), p.value.as_str(), file));
        }
    };
    if let Some(d) = doc.outline.headlines.get(idx).and_then(|h| h.properties.as_ref()) {
        push_drawer(&mut out, d, false);
    }
    for (k, v) in &doc.settings.properties {
        if !out.iter().any(|(ok, _, _)| ok.eq_ignore_ascii_case(k)) {
            out.push((k.as_str(), v.as_str(), true));
        }
    }
    if let Some(d) = doc.outline.file_properties.as_ref() {
        push_drawer(&mut out, d, true);
    }
    out
}
