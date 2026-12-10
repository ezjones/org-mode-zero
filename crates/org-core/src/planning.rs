//! Planning lines: `org-schedule`, `org-deadline` and removing either (`C-u org-schedule`).
//!
//! Follows Org 9.7's `org-add-planning-info` and `org-remove-timestamp-with-keyword`: setting an entry
//! drops the old entry of its kind and any `CLOSED:`, puts the new one first on the line (after the
//! indentation), keeps an old repeater when the answer has none and trims trailing blanks. Every op is a
//! splice inside the heading line or its planning line; nothing else is read or touched.
use crate::date::{DateAnswer, stamp_text};
use crate::document::Document;
use crate::ops::{OpError, OpResult, Splice};

/// Which planning keyword an op sets or removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    Scheduled,
    Deadline,
}

impl PlanKind {
    fn keyword(self) -> &'static str {
        match self {
            PlanKind::Scheduled => "SCHEDULED:",
            PlanKind::Deadline => "DEADLINE:",
        }
    }
}

const KEYWORDS: [&str; 3] = ["SCHEDULED:", "DEADLINE:", "CLOSED:"];

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c >= 0x80 || c == b'_'
}

/// Occurrences of `kw` in `s` at a word start, as byte offsets.
fn kw_positions<'a>(s: &'a str, kw: &'a str) -> impl Iterator<Item = usize> + 'a {
    s.match_indices(kw)
        .map(|m| m.0)
        .filter(move |&i| i == 0 || !is_word(s.as_bytes()[i - 1]))
}

/// A stamp after `kw` at byte `i`: `KW *<[^>]+>`, `KW *\[[^]]+\]`. With `generic` either opener is taken and
/// either closer ends it (Org's `org-keyword-time-not-clock-regexp`); otherwise `only` is the one opener.
/// Returns (end of the match, inner start, inner end).
fn kw_stamp(s: &str, i: usize, kw: &str, only: Option<u8>) -> Option<(usize, usize, usize)> {
    let b = s.as_bytes();
    let mut j = i + kw.len();
    while b.get(j) == Some(&b' ') {
        j += 1;
    }
    let open = *b.get(j).filter(|&&c| c == b'<' || c == b'[')?;
    if only.is_some_and(|o| o != open) {
        return None;
    }
    let close = if open == b'<' { b'>' } else { b']' };
    let n = b[j + 1..]
        .iter()
        .position(|&c| c == close || (only.is_none() && (c == b'>' || c == b']')))?;
    (n > 0).then_some((j + 1 + n + 1, j + 1, j + 1 + n))
}

/// First `kw` stamp in `s` (specific regexp): (start, end, inner range).
fn find_entry(s: &str, kw: &str) -> Option<(usize, usize, std::ops::Range<usize>)> {
    let open = if kw == "CLOSED:" { b'[' } else { b'<' };
    kw_positions(s, kw).find_map(|i| kw_stamp(s, i, kw, Some(open)).map(|(e, a, z)| (i, e, a..z)))
}

/// The first keyword entry of any of the three kinds starting at or after `from`.
fn next_keyword(s: &str, from: usize) -> Option<usize> {
    KEYWORDS
        .iter()
        .flat_map(|kw| {
            kw_positions(s, kw).filter(move |&i| i >= from && kw_stamp(s, i, kw, None).is_some())
        })
        .min()
}

/// Delete the entry `kw` from `s` (through the next keyword entry or the end), as Org does.
fn delete_entry(s: &str, kw: &str) -> Option<std::ops::Range<usize>> {
    let (start, end, _) = find_entry(s, kw)?;
    let stop = next_keyword(s, end).unwrap_or(s.len());
    Some(start..stop)
}

/// The first repeater or warning of an old stamp's inner text (Org's `[.+-]+[0-9]+[hdwmy]` with an
/// optional `[/ ][-+]?[0-9]+[hdwmy]` after it), raw.
fn old_cookie(inner: &str) -> Option<&str> {
    let b = inner.as_bytes();
    let unit = |c: u8| matches!(c, b'h' | b'd' | b'w' | b'm' | b'y');
    let digits = |mut i: usize| {
        let s = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        (i > s).then_some(i)
    };
    for i in 0..b.len() {
        let mut j = i;
        while matches!(b.get(j), Some(b'.' | b'+' | b'-')) {
            j += 1;
        }
        if j == i {
            continue;
        }
        // `[.+-]+` is greedy but may give back signs for the digits; digits are never signs, so no backtrack.
        let Some(k) = digits(j) else { continue };
        if !b.get(k).is_some_and(|&c| unit(c)) {
            continue;
        }
        let mut end = k + 1;
        if matches!(b.get(end), Some(b'/' | b' ')) {
            let mut m = end + 1;
            if matches!(b.get(m), Some(b'-' | b'+')) {
                m += 1;
            }
            if let Some(n) = digits(m)
                && b.get(n).is_some_and(|&c| unit(c))
            {
                end = n + 1;
            }
        }
        return Some(&inner[i..end]);
    }
    None
}

/// Where the caret lands after `splices` (a marker that does not advance on an insert at it; inside a
/// removed range it goes to the range's start).
fn caret_after(splices: &[Splice], p: usize) -> usize {
    let mut delta: isize = 0;
    for s in splices {
        if s.to <= p && !(s.from == s.to && s.from == p) {
            delta += s.insert.len() as isize - (s.to - s.from) as isize;
        } else if s.from < p {
            return (s.from as isize + delta) as usize;
        } else {
            break;
        }
    }
    (p as isize + delta) as usize
}

/// Replace `old` (at `at`) by `new` with the least bytes: the common prefix and suffix stay.
pub(crate) fn tight(at: usize, old: &str, new: &str) -> Option<Splice> {
    if old == new {
        return None;
    }
    let mut pre = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) {
        pre -= 1;
    }
    let max = old.len().min(new.len()) - pre;
    let mut suf = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(max)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suf) || !new.is_char_boundary(new.len() - suf) {
        suf -= 1;
    }
    Some(Splice {
        from: at + pre,
        to: at + old.len() - suf,
        insert: new[pre..new.len() - suf].to_string(),
    })
}

/// `org-schedule` / `org-deadline` for `heading` (the heading owning the caret; `None` in the preamble),
/// or with `ans` None the removal of that keyword's entry. `caret` is mapped through the change.
/// Removing what is not there changes nothing (no splices). `CLOSED:` goes when setting, as Org does.
pub fn set_planning(
    doc: &Document,
    heading: Option<usize>,
    caret: usize,
    kind: PlanKind,
    ans: Option<&DateAnswer>,
) -> Result<OpResult, OpError> {
    let idx = heading
        .filter(|&i| i < doc.outline.headlines.len())
        .ok_or(OpError::NotOnHeading)?;
    let h = &doc.outline.headlines[idx];
    let text = &doc.text;
    let kw = kind.keyword();
    let splices = match (ans, h.planning.clone()) {
        (None, None) => Vec::new(),
        (None, Some(p)) => remove_entry(text, h.next_line, p.end, kw),
        (Some(a), None) => {
            let stamp = stamp_text(a, true, None);
            vec![Splice {
                from: h.line_end,
                to: h.line_end,
                insert: format!("{}{kw} {stamp}", doc.newline()),
            }]
        }
        (Some(a), Some(p)) => {
            let line = &text[p.clone()];
            // Old stamp's repeater, kept when the answer brings none.
            let keep = (a.repeater.is_none() && a.warning.is_none())
                .then(|| find_entry(line, kw).and_then(|(_, _, inner)| old_cookie(&line[inner])))
                .flatten();
            let stamp = stamp_text(a, true, keep);
            let mut dels: Vec<std::ops::Range<usize>> = Vec::new();
            dels.extend(delete_entry(line, kw));
            dels.extend(delete_entry(line, "CLOSED:"));
            dels.sort_by_key(|r| r.start);
            let mut rest = String::new();
            let mut at = 0;
            for r in &dels {
                rest.push_str(&line[at..r.start.max(at)]);
                at = at.max(r.end);
            }
            rest.push_str(&line[at..]);
            let rest = rest.trim_end_matches([' ', '\t']);
            let new = if rest.is_empty() {
                format!("{kw} {stamp}")
            } else {
                format!("{kw} {stamp} {rest}")
            };
            tight(p.start, line, &new).into_iter().collect()
        }
    };
    Ok(OpResult {
        caret: caret_after(&splices, caret),
        splices,
    })
}

/// `org-remove-timestamp-with-keyword` on the planning line `[ls, pe)` (`ls` its line start): the
/// `KW <...>` entry and the blanks after it; the blank before goes when the entry was not first, and a
/// line left blank goes with its newline.
fn remove_entry(text: &str, ls: usize, pe: usize, kw: &str) -> Vec<Splice> {
    let line = &text[ls..pe];
    let bytes = line.as_bytes();
    let found = kw_positions(line, kw).find_map(|i| {
        let mut j = i + kw.len();
        let sp = j;
        while bytes.get(j) == Some(&b' ') {
            j += 1;
        }
        if j == sp || bytes.get(j) != Some(&b'<') {
            return None;
        }
        let n = line[j + 1..].find('>')?;
        if n == 0 {
            return None;
        }
        let mut e = j + 1 + n + 1;
        while matches!(bytes.get(e), Some(b' ' | b'\t')) {
            e += 1;
        }
        Some((i, e))
    });
    let Some((mut s, e)) = found else {
        return Vec::new();
    };
    let before = &line[..s];
    if before.contains(|c: char| !c.is_whitespace()) && before.ends_with(' ') {
        s -= 1;
    } else if line[..s].trim_matches([' ', '\t']).is_empty()
        && line[e..].trim_matches([' ', '\t']).is_empty()
    {
        // Whole line gone, with its line ending (none at the end of the file).
        let end = if text[pe..].starts_with("\r\n") {
            pe + 2
        } else if text[pe..].starts_with('\n') {
            pe + 1
        } else {
            pe
        };
        return vec![Splice {
            from: ls,
            to: end,
            insert: String::new(),
        }];
    }
    vec![Splice {
        from: ls + s,
        to: ls + e,
        insert: String::new(),
    }]
}
