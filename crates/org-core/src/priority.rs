//! Heading priorities: `S-up` / `S-down` (`org-priority 'up` / `'down`) and `C-c ,` (`org-priority`).
//!
//! Follows Org 9.7. Up lowers the letter (`B` to `A`), down raises it; past the range the cookie goes
//! away, and a heading without one first gets the default (`org-priority-start-cycle-with-default`).
//! Org's "repeated command goes to the lowest/highest" needs the last command, which a pure op does not
//! have, so the goldens' none-cases (run in batch, where the command repeats) are `KNOWN_DIFFS`.
//! Every splice stays inside the heading line; with tags, the tags are re-aligned to column 77 like
//! `org-align-tags` does after a priority change.
use crate::document::Document;
use crate::ops::{OpError, OpResult, Splice};
use crate::planning::tight;

/// Org's `org-tags-column` (`-77`): the tags end at this column.
const TAGS_END: usize = 77;

fn width(s: &str) -> usize {
    s.chars()
        .map(|c| match c as u32 {
            0x09 => 8,
            0x300..=0x36F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
            0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD => 2,
            _ => 1,
        })
        .sum()
}

fn upcase(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// What the heading line becomes.
enum Change {
    Set(char),
    Remove,
}

fn no_such(doc: &Document) -> OpError {
    OpError::NoSuchPriority {
        highest: doc.settings.priority_highest,
        lowest: doc.settings.priority_lowest,
    }
}

fn in_range(doc: &Document, c: char) -> bool {
    let u = upcase(c);
    u >= doc.settings.priority_highest && u <= doc.settings.priority_lowest
}

fn heading_of(doc: &Document, heading: usize) -> Result<&crate::outline::Headline, OpError> {
    doc.outline.headlines.get(heading).ok_or(OpError::NotOnHeading)
}

/// The cookie's letter of `heading`, if it has a cookie: `Ok(None)` none, `Err` a cookie that is not one char.
fn current(doc: &Document, heading: usize) -> Result<Option<char>, OpError> {
    let h = heading_of(doc, heading)?;
    let Some(r) = h.priority.clone() else {
        return Ok(None);
    };
    let mut it = doc.text[r.start + 2..r.end - 1].chars();
    match (it.next(), it.next()) {
        (Some(c), None) => Ok(Some(c)),
        _ => Err(no_such(doc)),
    }
}

fn apply(doc: &Document, heading: usize, change: Change) -> Result<OpResult, OpError> {
    let h = heading_of(doc, heading)?;
    let text = doc.text.as_str();
    let mut end = h.line_end;
    if text[h.line_start..end].ends_with('\r') {
        end -= 1;
    }
    let ls = h.line_start;
    // The line as a string with the offsets we need moved into it.
    let mut body = text[ls..end].to_string();
    let rel = |o: usize| o - ls;
    let mut tags = h.tags.clone().map(|t| rel(t.start)..rel(t.end));
    let mut shift = |at: usize, del: usize, ins: &str, body: &mut String| {
        body.replace_range(at..at + del, ins);
        if let Some(t) = tags.as_mut()
            && t.start >= at + del
        {
            t.start = t.start + ins.len() - del;
            t.end = t.end + ins.len() - del;
        }
    };
    match (h.priority.clone(), change) {
        (Some(r), Change::Set(c)) => {
            let at = rel(r.start) + 2;
            shift(at, r.end - 1 - (r.start + 2), c.to_string().as_str(), &mut body);
        }
        (Some(r), Change::Remove) => {
            let at = rel(r.start);
            let extra = usize::from(body.as_bytes().get(rel(r.end)) == Some(&b' '));
            shift(at, r.end - r.start + extra, "", &mut body);
        }
        (None, Change::Remove) => return Err(OpError::NoPriority),
        (None, Change::Set(c)) => {
            let (at, ins) = match &h.keyword {
                Some(k) => (rel(k.end), format!(" [#{c}]")),
                None => {
                    // Right after the stars and their blanks, before COMMENT (`* [#B] COMMENT x`).
                    let mut at = h.level.min(body.len());
                    while body.as_bytes().get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
                        at += 1;
                    }
                    let lead = if at > 0 && body.as_bytes()[at - 1] == b'*' { " " } else { "" };
                    (at, format!("{lead}[#{c}] "))
                }
            };
            shift(at, 0, &ins, &mut body);
        }
    }
    if let Some(t) = tags {
        let before = body[..t.start].trim_end_matches([' ', '\t']);
        let tag_text = &body[t.clone()];
        let w = width(before);
        let col = TAGS_END.saturating_sub(width(tag_text)).max(w + 1);
        let aligned = format!("{before}{}{tag_text}{}", " ".repeat(col - w), &body[t.end..]);
        body = aligned;
    }
    let splices: Vec<Splice> = tight(ls, &text[ls..end], &body).into_iter().collect();
    Ok(OpResult { splices, caret: ls })
}

/// `S-up` (`up`) or `S-down` on `heading`: one step through the range, then none.
pub fn priority_step(doc: &Document, heading: usize, up: bool) -> Result<OpResult, OpError> {
    let change = match current(doc, heading)? {
        Some(cur) => {
            let next = if up {
                (cur as u32).checked_sub(1)
            } else {
                (cur as u32).checked_add(1)
            }
            .and_then(char::from_u32);
            match next {
                Some(n) if in_range(doc, n) => Change::Set(n),
                _ => Change::Remove,
            }
        }
        None => {
            let d = doc.settings.priority_default;
            if !in_range(doc, d) {
                return Err(no_such(doc));
            }
            Change::Set(d)
        }
    };
    apply(doc, heading, change)
}

/// `C-c ,`: set the cookie to `letter`; a space or `None` removes it (an error without one).
/// A letter outside the file's range is `NoSuchPriority`. Setting what is there changes nothing.
pub fn set_priority(doc: &Document, heading: usize, letter: Option<char>) -> Result<OpResult, OpError> {
    heading_of(doc, heading)?;
    match letter {
        None | Some(' ') => apply(doc, heading, Change::Remove),
        Some(c) => {
            let s = &doc.settings;
            let c = if s.priority_highest == upcase(s.priority_highest) && s.priority_lowest == upcase(s.priority_lowest) {
                upcase(c)
            } else {
                c
            };
            if !in_range(doc, c) {
                return Err(no_such(doc));
            }
            apply(doc, heading, Change::Set(c))
        }
    }
}
