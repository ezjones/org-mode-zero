use super::splice::{OpError, OpResult, Splice};
use crate::document::Document;
use crate::settings::{parse_todo_spec, SeqKind};

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.is_char_boundary(prefix.len()) && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// Set the file's `#+TODO:` line to `value`: replace the first one outside blocks (keeping the key's
/// spelling and the line ending), else insert `#+TODO: <value>` after the leading `#+` lines.
/// The result's `caret` is the start of the line written (the op has no caret to keep).
pub fn set_todo_line(doc: &Document, value: &str) -> Result<OpResult, OpError> {
    let value = value.trim();
    parse_todo_spec(value, SeqKind::Sequence).map_err(|_| OpError::InvalidTodoSpec)?;
    let text = doc.text.as_str();
    let bom = if text.starts_with('\u{FEFF}') { '\u{FEFF}'.len_utf8() } else { 0 };

    let mut in_block = false;
    let mut pos = bom;
    while pos < text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
        let line_end = if end > pos && text.as_bytes()[end - 1] == b'\r' { end - 1 } else { end };
        let line = &text[pos..line_end];
        let t = line.trim_start_matches([' ', '\t']);
        if in_block {
            if starts_with_ci(t, "#+end_") {
                in_block = false;
            }
        } else if starts_with_ci(t, "#+begin_") {
            in_block = true;
        } else if let Some(rest) = t.strip_prefix("#+") {
            if let Some(colon) = rest.find(':') {
                let key = rest[..colon].to_ascii_uppercase();
                if matches!(key.as_str(), "TODO" | "SEQ_TODO" | "TYP_TODO") {
                    let after = pos + (line.len() - t.len()) + 2 + colon + 1;
                    let from = after + line[after - pos..].len() - line[after - pos..].trim_start_matches([' ', '\t']).len();
                    return Ok(OpResult {
                        splices: vec![Splice { from, to: line_end, insert: value.to_string() }],
                        caret: pos,
                    });
                }
            }
        }
        pos = if end < text.len() { end + 1 } else { text.len() };
    }

    // Insert after the leading run of `#+` lines.
    let nl = doc.newline();
    let mut at = bom;
    while at < text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        let line = &text[at..end];
        if !line.starts_with("#+") || starts_with_ci(line, "#+begin_") {
            break;
        }
        at = if end < text.len() { end + 1 } else { text.len() };
    }
    let needs_nl = at > bom && at == text.len() && !text.ends_with('\n');
    let insert = if needs_nl { format!("{nl}#+TODO: {value}") } else { format!("#+TODO: {value}{nl}") };
    let caret = at + if needs_nl { nl.len() } else { 0 };
    Ok(OpResult { splices: vec![Splice { from: at, to: at, insert }], caret })
}
