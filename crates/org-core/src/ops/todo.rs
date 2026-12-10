use super::splice::{OpError, OpResult, Splice};
use super::stamp::Stamp;
use crate::document::Document;
use crate::outline::heading_index_at;
use crate::settings::{LogDone, LogWhat, SeqKind, TodoSeq};

/// Advance the headline's TODO keyword: `next_todo(Cycle { repeated: false })` plus the keyword
/// rewrite, plus the parent's statistics cookie.
pub fn cycle_todo(doc: &Document, caret: usize) -> Result<OpResult, OpError> {
    let idx = heading_index_at(&doc.outline, caret).ok_or(OpError::NotOnHeading)?;
    let to = next_todo(doc, idx, &TodoHow::Cycle { repeated: false })?;
    let mut splices = vec![keyword_splice(doc, idx, to.as_deref())];
    splices.extend(crate::cookies::parent_cookie_splices(doc, idx, to.as_deref()));
    let caret = crate::list_ops::map_caret(doc.outline.headlines[idx].line_start, &splices);
    Ok(OpResult { splices, caret })
}

pub(crate) fn keyword_splice(doc: &Document, idx: usize, to: Option<&str>) -> Splice {
    let h = &doc.outline.headlines[idx];
    let bytes = doc.text.as_bytes();
    match (&h.keyword, to) {
        (Some(kw), Some(t)) => Splice { from: kw.start, to: kw.end, insert: t.to_string() },
        (Some(kw), None) => {
            let mut end = kw.end;
            while end < h.line_end && bytes[end] == b' ' {
                end += 1;
            }
            Splice { from: kw.start, to: end, insert: String::new() }
        }
        (None, t) => {
            let mut at = h.line_start + h.level;
            while at < h.line_end && (bytes[at] == b' ' || bytes[at] == b'\t') {
                at += 1;
            }
            Splice { from: at, to: at, insert: t.map(|t| format!("{t} ")).unwrap_or_default() }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TodoHow {
    Cycle { repeated: bool },
    Right,
    Left,
    NextSet,
    PrevSet,
    To(Option<String>),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Keep,
    Add,
    Remove,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogEntry {
    State,
    Done,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogPlan {
    pub closed: Closed,
    pub entry: Option<(LogEntry, LogWhat)>,
}
pub(crate) fn this_keyword<'a>(doc: &'a Document, idx: usize) -> Option<&'a str> {
    doc.outline.headlines[idx].keyword.as_ref().map(|k| &doc.text[k.clone()])
}

/// Index of the sequence holding `w`.
pub(crate) fn seq_index(doc: &Document, w: &str) -> Option<usize> {
    doc.settings.todo.iter().position(|s| s.keywords.iter().any(|k| k.name == w))
}

pub(crate) fn seq_head(seq: &TodoSeq) -> Option<String> {
    seq.keywords.first().map(|k| k.name.clone())
}

/// The keyword to put on heading `idx` for `how`, or None to clear it. See the plan's table.
pub fn next_todo(doc: &Document, idx: usize, how: &TodoHow) -> Result<Option<String>, OpError> {
    let settings = &doc.settings;
    let flat = settings.flat_keywords();
    if let TodoHow::To(x) = how {
        return match x {
            None => Ok(None),
            Some(w) if flat.contains(&w.as_str()) => Ok(Some(w.clone())),
            Some(_) => Err(OpError::InvalidTarget),
        };
    }
    if flat.is_empty() {
        return Err(OpError::NoTodoKeywords);
    }
    let this = this_keyword(doc, idx).filter(|w| flat.contains(w));
    let pos = this.and_then(|w| flat.iter().position(|k| *k == w));
    let sets = &settings.todo;
    let set_pos = this.and_then(|w| seq_index(doc, w));
    let head = |i: usize| seq_head(&sets[i]);
    Ok(match how {
        TodoHow::To(_) => unreachable!(),
        TodoHow::Right => match pos {
            None => Some(flat[0].to_string()),
            Some(p) => flat.get(p + 1).map(|w| w.to_string()),
        },
        TodoHow::Left => match pos {
            None => Some(flat[flat.len() - 1].to_string()),
            Some(0) => None,
            Some(p) => Some(flat[p - 1].to_string()),
        },
        TodoHow::NextSet => match set_pos {
            None => head(0), // Emacs 30.2: the 1st sequence head
            Some(i) => head((i + 1) % sets.len()),
        },
        TodoHow::PrevSet => match set_pos {
            None => head(sets.len() - 1),
            Some(i) => head((i + sets.len() - 1) % sets.len()),
        },
        TodoHow::Cycle { repeated } => match (this, pos, set_pos) {
            (Some(w), Some(p), Some(si)) => {
                let seq = &sets[si];
                if seq.done.last().map(String::as_str) == Some(w) || p + 1 == flat.len() {
                    None
                } else if seq.kind == SeqKind::Type && !repeated {
                    seq.done.first().cloned()
                } else {
                    Some(flat[p + 1].to_string())
                }
            }
            _ => head(0),
        },
    })
}

/// What the state change to `to` should do besides the keyword: `CLOSED:` and the log entry
/// (Org's `org-todo`).
pub fn log_plan(doc: &Document, idx: usize, to: Option<&str>, how: &TodoHow) -> LogPlan {
    let s = &doc.settings;
    let keep = LogPlan { closed: Closed::Keep, entry: None };
    let logging = s.logs_states() || s.log.done != LogDone::None;
    if !logging || matches!(how, TodoHow::NextSet | TodoHow::PrevSet) {
        return keep;
    }
    let this = this_keyword(doc, idx).filter(|w| s.is_keyword(w));
    let to = to.filter(|w| s.is_keyword(w));
    let dolog = match to.and_then(|w| s.keyword(w)).map(|k| k.enter) {
        Some(e) if e != LogWhat::None => e,
        _ => this.and_then(|w| s.keyword(w)).map(|k| k.exit).unwrap_or(LogWhat::None),
    };
    let is_done = |w: Option<&str>| w.is_some_and(|w| s.is_done(w));
    let is_active = |w: Option<&str>| w.is_some_and(|w| s.is_keyword(w) && !s.is_done(w));
    let mut plan = keep;
    if to.is_none() || (is_active(to) && !is_active(this)) {
        plan.closed = Closed::Remove;
    }
    if is_done(to) && !is_done(this) && s.log.done != LogDone::None {
        plan.closed = Closed::Add;
        if dolog == LogWhat::None && s.log.done == LogDone::Note {
            plan.entry = Some((LogEntry::Done, LogWhat::Note));
        }
    }
    if to.is_some() && dolog != LogWhat::None {
        plan.entry = Some((LogEntry::State, dolog));
    }
    plan
}

/// Does heading `idx`'s planning line hold a timestamp with a repeater (`+1w`, `++1w`, `.+1w`)?
pub fn has_repeater(doc: &Document, idx: usize) -> bool {
    let Some(r) = doc.outline.headlines[idx].planning.clone() else { return false };
    let line = &doc.text[r];
    let mut rest = line;
    while let Some(open) = rest.find(['<', '[']) {
        let close_ch = if rest.as_bytes()[open] == b'<' { '>' } else { ']' };
        let Some(len) = rest[open + 1..].find(close_ch) else { break };
        let inner = &rest[open + 1..open + 1 + len];
        if inner.split_whitespace().any(is_repeater) {
            return true;
        }
        rest = &rest[open + 1 + len + 1..];
    }
    false
}

fn is_repeater(tok: &str) -> bool {
    let t = tok.strip_prefix("++").or_else(|| tok.strip_prefix(".+")).or_else(|| tok.strip_prefix('+'));
    let Some(t) = t else { return false };
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && matches!(t.as_bytes().get(digits), Some(b'h' | b'd' | b'w' | b'm' | b'y'))
}

/// `planning` with its `CLOSED: ...` part removed (through the next `SCHEDULED:`/`DEADLINE:`
/// keyword or the end), trailing blanks trimmed. None when there was no `CLOSED:`.
pub(crate) fn without_closed(planning: &str) -> Option<String> {
    let c = planning.find("CLOSED:")?;
    let after = &planning[c + 7..];
    let end = [after.find("SCHEDULED:"), after.find("DEADLINE:")]
        .into_iter()
        .flatten()
        .min()
        .map_or(planning.len(), |p| c + 7 + p);
    let joined = format!("{}{}", &planning[..c], &planning[end..]);
    Some(joined.trim_end_matches([' ', '\t']).to_string())
}

fn closed_splice(doc: &Document, idx: usize, closed: Closed, now: &Stamp) -> Option<Splice> {
    let h = &doc.outline.headlines[idx];
    match (closed, h.planning.clone()) {
        (Closed::Keep, _) | (Closed::Remove, None) => None,
        (Closed::Add, None) => Some(Splice {
            from: h.line_end,
            to: h.line_end,
            insert: format!("{}CLOSED: {}", doc.newline(), now.inactive()),
        }),
        (Closed::Add, Some(r)) => {
            let old = &doc.text[r.clone()];
            let rest = without_closed(old).unwrap_or_else(|| old.to_string());
            let sep = if rest.is_empty() { "" } else { " " };
            Some(Splice { from: r.start, to: r.end, insert: format!("CLOSED: {}{sep}{rest}", now.inactive()) })
        }
        (Closed::Remove, Some(r)) => {
            let rest = without_closed(&doc.text[r.clone()])?;
            if rest.is_empty() {
                // Only CLOSED was on the line: drop the line with the newline before it.
                Some(Splice { from: h.line_end, to: r.end, insert: String::new() })
            } else {
                Some(Splice { from: r.start, to: r.end, insert: rest })
            }
        }
    }
}

/// Change heading `idx`'s keyword to `to`, update `CLOSED:` and add the log entry as `log_plan`
/// says. `note` is the text for a `Note` entry; None means it was aborted.
pub fn set_todo(
    doc: &Document,
    idx: usize,
    to: Option<&str>,
    how: &TodoHow,
    now: &Stamp,
    note: Option<&str>,
) -> Result<OpResult, OpError> {
    let h = doc.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    if let Some(w) = to {
        if !doc.settings.is_keyword(w) {
            return Err(OpError::InvalidTarget);
        }
    }
    if let Some(r) = crate::repeat::repeat_with(doc, idx, to, how, now, note)? {
        return Ok(r.op);
    }
    let plan = log_plan(doc, idx, to, how);
    let mut splices = vec![keyword_splice(doc, idx, to)];
    splices.extend(crate::cookies::parent_cookie_splices(doc, idx, to));
    splices.extend(closed_splice(doc, idx, plan.closed, now));
    if let Some((kind, what)) = plan.entry {
        // A note entry without text means the note was aborted: nothing is logged.
        let skip = what == LogWhat::Note && note.is_none();
        if !skip {
            let from = this_keyword(doc, idx).filter(|w| doc.settings.is_keyword(w));
            let head = super::todo_log::entry_head(kind, to, from, now);
            let note = if what == LogWhat::Note { note.map(str::trim).filter(|n| !n.is_empty()) } else { None };
            splices.push(super::todo_log::log_splice(doc, idx, head, note));
        }
    }
    let caret = crate::list_ops::map_caret(h.line_start, &splices);
    Ok(OpResult { splices, caret })
}
