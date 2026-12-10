//! The state-change log entry of `set_todo`: its text and its place (Org's `org-log-beginning`).
use super::splice::Splice;
use super::stamp::Stamp;
use super::todo::LogEntry;
use crate::document::Document;

/// `"WORD"` padded with spaces to 12 characters (no padding when longer).
fn quoted(w: &str) -> String {
    format!("{:<12}", format!("\"{w}\""))
}

/// The first line of the entry, with no indentation and no note marker.
pub(crate) fn entry_head(kind: LogEntry, to: Option<&str>, from: Option<&str>, now: &Stamp) -> String {
    let ts = now.inactive();
    match kind {
        LogEntry::Done => format!("- CLOSING NOTE {ts}"),
        LogEntry::State => {
            let from = from.map(quoted).unwrap_or_else(|| " ".repeat(12));
            format!("- State {} from {from} {ts}", quoted(to.unwrap_or("")))
        }
    }
}

/// (end of the line's content without its terminator, start of the next line).
fn line_end_of(text: &str, at: usize) -> (usize, usize) {
    let rest = &text[at..];
    match rest.find('\n') {
        Some(i) => {
            let e = if i > 0 && rest.as_bytes()[i - 1] == b'\r' { i - 1 } else { i };
            (at + e, at + i + 1)
        }
        None => (text.len(), text.len()),
    }
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn is_log_item(line: &str) -> bool {
    let t = line.trim_start_matches([' ', '\t']);
    ["- State ", "- CLOSING NOTE ", "- Note taken "].iter().any(|p| t.starts_with(p))
}

/// The splice that adds the entry to heading `idx`. `note`: already trimmed, non-empty.
pub(super) fn log_splice(doc: &Document, idx: usize, head: String, note: Option<&str>) -> Splice {
    log_splice_at(doc, idx, head, note, "")
}

/// [`log_splice`] with `base` as the indentation of a new entry or drawer (Org indents them like the
/// planning line or property drawer above); an existing log item's or `:LOGBOOK:`'s own indent wins.
pub(crate) fn log_splice_at(doc: &Document, idx: usize, head: String, note: Option<&str>, base: &str) -> Splice {
    let text = doc.text.as_str();
    let nl = doc.newline();
    let h = &doc.outline.headlines[idx];
    let limit = doc.outline.headlines.get(idx + 1).map_or(text.len(), |n| n.line_start);
    // Start of the line after the heading, its planning line and its property drawer.
    let p = match (&h.properties, &h.planning) {
        (Some(pd), _) => pd.range.end,
        (None, pl) => line_end_of(text, pl.as_ref().map_or(h.line_end, |r| r.end)).1,
    }
    .min(text.len());
    let lines = |from: usize| {
        let mut at = from;
        std::iter::from_fn(move || {
            if at >= limit {
                return None;
            }
            let (e, n) = line_end_of(text, at);
            let r = (at, e, n);
            at = n;
            Some(r)
        })
    };
    let render = |indent: &str| -> String {
        let mut out = format!("{indent}{head}");
        if let Some(n) = note {
            out.push_str(" \\\\");
            for l in n.lines() {
                out.push_str(nl);
                if !l.trim().is_empty() {
                    out.push_str(indent);
                    out.push_str("  ");
                    out.push_str(l);
                }
            }
        }
        out
    };
    let log = doc.settings.log;
    // (insertion point, indentation, wrap in a new drawer)
    let (at, indent, new_drawer): (usize, String, bool) = if log.into_drawer {
        let found = lines(p).find(|&(s, e, _)| text[s..e].trim().eq_ignore_ascii_case(":LOGBOOK:"));
        match found {
            Some((s, _, next)) => {
                let ind = indent_of(&text[s..]).to_string();
                if log.reversed {
                    (next, ind, false)
                } else {
                    let end = lines(next)
                        .find(|&(s2, e2, _)| text[s2..e2].trim().eq_ignore_ascii_case(":END:"))
                        .map_or(limit, |(s2, _, _)| s2);
                    (end, ind, false)
                }
            }
            None => (p, base.to_string(), true),
        }
    } else {
        let q = lines(p).find(|&(s, e, _)| !text[s..e].trim().is_empty()).map_or(limit, |(s, _, _)| s);
        if log.reversed {
            (q, base.to_string(), false)
        } else {
            let mut end = q;
            let mut ind = base.to_string();
            let mut item_indent: Option<String> = None;
            for (s, e, n) in lines(q) {
                let line = &text[s..e];
                if is_log_item(line) {
                    ind = indent_of(line).to_string();
                    item_indent = Some(ind.clone());
                } else if let Some(i) = &item_indent {
                    if line.trim().is_empty() || indent_of(line).len() <= i.len() {
                        break;
                    }
                } else {
                    break;
                }
                end = n;
            }
            (end, ind, false)
        }
    };
    let prefix = if at > 0 && !text[..at].ends_with('\n') { nl } else { "" };
    let body = if new_drawer {
        format!("{indent}:LOGBOOK:{nl}{}{nl}{indent}:END:", render(&indent))
    } else {
        render(&indent)
    };
    let suffix = if at < text.len() || (new_drawer && prefix.is_empty()) { nl } else { "" };
    Splice { from: at, to: at, insert: format!("{prefix}{body}{suffix}") }
}
