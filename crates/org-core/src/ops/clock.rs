//! Org clocking operations (`org-clock-in`, `org-clock-out`, `org-clock-cancel`, and entry
//! duration totals), returning minimal byte `Splice`s over the source text.

use super::splice::{OpError, Splice};
use super::stamp::Stamp;
use crate::document::Document;
use crate::drawer::line_bounds;
use crate::scan::bom_len;
use crate::timestamp::{DAYS, Timestamp, days_from_civil, days_in_month, weekday};
use std::ops::Range;

/// A local date and time to the minute for Org `CLOCK:` lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClockTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

impl ClockTime {
    /// Convert from [`Stamp`].
    pub fn from_stamp(s: &Stamp) -> ClockTime {
        ClockTime {
            year: s.year,
            month: s.month,
            day: s.day,
            hour: s.hour,
            minute: s.minute,
        }
    }

    /// Convert to [`Stamp`], computing its weekday from the civil date.
    pub fn to_stamp(self) -> Stamp {
        Stamp {
            year: self.year,
            month: self.month,
            day: self.day,
            weekday: weekday(self.year, self.month, self.day),
            hour: self.hour,
            minute: self.minute,
        }
    }

    /// Format as an Org inactive timestamp with English weekday, e.g. `[2026-12-21 Mon 10:15]`.
    pub fn format_inactive(self) -> String {
        let wd = weekday(self.year, self.month, self.day) as usize;
        format!(
            "[{:04}-{:02}-{:02} {} {:02}:{:02}]",
            self.year, self.month, self.day, DAYS[wd], self.hour, self.minute
        )
    }

    /// Elapsed whole minutes from `start` to `self`, clamped at 0 if `self < start`.
    pub fn minutes_since(self, start: ClockTime) -> u64 {
        let diff = total_minutes(self) - total_minutes(start);
        if diff <= 0 { 0 } else { diff as u64 }
    }
}

fn total_minutes(t: ClockTime) -> i64 {
    days_from_civil(t.year, t.month, t.day) * 1440
        + i64::from(t.hour) * 60
        + i64::from(t.minute)
}

/// An open (running) `CLOCK:` line found in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenClock {
    /// Index into `Document.outline.headlines`.
    pub heading: usize,
    /// Byte range of the open `CLOCK:` line's content (excluding its trailing `\r\n` or `\n`).
    pub line_range: Range<usize>,
    /// Start timestamp parsed from the line.
    pub start: ClockTime,
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn entry_limit(doc: &Document, idx: usize) -> usize {
    doc.outline
        .headlines
        .get(idx + 1)
        .map_or(doc.text.len(), |n| n.line_start)
}

/// Byte ranges of closed `#+BEGIN_<kind>` ... `#+END_<kind>` blocks in `from..limit`.
/// Unclosed blocks are treated as plain text.
fn closed_block_skips(text: &str, from: usize, limit: usize) -> Vec<Range<usize>> {
    let mut skips = Vec::new();
    let mut open: Option<(usize, String)> = None;
    let mut pos = from;
    while pos < limit {
        let (end, next) = line_bounds(text, pos);
        let t = text[pos..end].trim_matches([' ', '\t']);
        if let Some((start, kind)) = &open {
            if strip_prefix_ci(t, "#+end_")
                .is_some_and(|rest| rest.trim_matches([' ', '\t']).eq_ignore_ascii_case(kind))
            {
                let block_start = *start;
                skips.push(block_start..next);
                open = None;
            }
        } else if let Some(rest) = strip_prefix_ci(t, "#+begin_") {
            let kind = rest
                .split(|c: char| c == ' ' || c == '\t')
                .next()
                .unwrap_or("");
            if !kind.is_empty() {
                open = Some((pos, kind.to_ascii_lowercase()));
            }
        }
        if next <= pos {
            break;
        }
        pos = next;
    }
    skips
}

fn in_skip(skips: &[Range<usize>], pos: usize) -> Option<usize> {
    skips.iter().find(|r| r.contains(&pos)).map(|r| r.end)
}

fn parse_clock_timestamp(line: &str, at: usize) -> Option<(ClockTime, usize)> {
    let ts = Timestamp::parse_at(line, at)?;
    if ts.active {
        return None;
    }
    let (year, month, day) = ts.date;
    if day > days_in_month(year, month) {
        return None;
    }
    let (hour, minute) = ts.time?;
    Some((
        ClockTime {
            year,
            month,
            day,
            hour,
            minute,
        },
        ts.range.end,
    ))
}

fn parse_arrow_minutes(tail: &str) -> Option<u64> {
    let trimmed = tail.trim_matches([' ', '\t']);
    let after_arrow = trimmed.strip_prefix("=>")?;
    let dur = after_arrow.trim_matches([' ', '\t']);
    let (h_str, m_str) = dur.split_once(':')?;
    if h_str.is_empty()
        || m_str.is_empty()
        || !h_str.bytes().all(|b| b.is_ascii_digit())
        || !m_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let hours: u64 = h_str.parse().ok()?;
    let mins: u64 = m_str.parse().ok()?;
    hours.checked_mul(60)?.checked_add(mins)
}

enum ParsedClock {
    Open(ClockTime),
    Closed(u64),
}

fn parse_clock_line(line: &str) -> Option<ParsedClock> {
    let indent_len = indent_of(line).len();
    let after_indent = &line[indent_len..];
    let after_kw = after_indent.strip_prefix("CLOCK:")?;
    let ws_len = after_kw.len() - after_kw.trim_start_matches([' ', '\t']).len();
    if ws_len == 0 {
        return None;
    }
    let ts_start = indent_len + "CLOCK:".len() + ws_len;
    let (start, after_start) = parse_clock_timestamp(line, ts_start)?;
    let rest = &line[after_start..];
    if rest.trim_matches([' ', '\t']).is_empty() {
        return Some(ParsedClock::Open(start));
    }
    if let Some(after_dash) = rest.strip_prefix("--") {
        if after_dash.starts_with('[') {
            let (end, after_end) = parse_clock_timestamp(line, after_start + 2)?;
            let tail = &line[after_end..];
            if let Some(mins) = parse_arrow_minutes(tail) {
                return Some(ParsedClock::Closed(mins));
            }
            if tail.trim_matches([' ', '\t']).is_empty() {
                return Some(ParsedClock::Closed(end.minutes_since(start)));
            }
        }
    }
    None
}

struct LogbookDrawer {
    start: usize,
    body_start: usize,
    end_line_start: usize,
    end: usize,
    indent: String,
}

fn find_logbook_matching(
    text: &str,
    from: usize,
    limit: usize,
    skips: &[Range<usize>],
    pred: impl Fn(&LogbookDrawer) -> bool,
) -> Option<LogbookDrawer> {
    let mut pos = from;
    while pos < limit {
        if let Some(skip_end) = in_skip(skips, pos) {
            pos = skip_end;
            continue;
        }
        let (end, next) = line_bounds(text, pos);
        let line = &text[pos..end];
        if line.trim_matches([' ', '\t']).eq_ignore_ascii_case(":LOGBOOK:") {
            let indent = indent_of(line).to_string();
            let body_start = next;
            let mut cur = next;
            let mut closed = None;
            while cur < limit {
                let (e2, n2) = line_bounds(text, cur);
                if text[cur..e2]
                    .trim_matches([' ', '\t'])
                    .eq_ignore_ascii_case(":END:")
                {
                    closed = Some(LogbookDrawer {
                        start: pos,
                        body_start,
                        end_line_start: cur,
                        end: n2,
                        indent,
                    });
                    break;
                }
                if n2 <= cur {
                    break;
                }
                cur = n2;
            }
            if let Some(d) = closed {
                let after = d.end;
                if pred(&d) {
                    return Some(d);
                }
                pos = after;
                continue;
            }
        }
        if next <= pos {
            break;
        }
        pos = next;
    }
    None
}

fn entry_meta_end_and_indent(doc: &Document, idx: usize) -> (usize, String) {
    let text = doc.text.as_str();
    let h = &doc.outline.headlines[idx];
    match (&h.properties, &h.planning) {
        (Some(pd), _) => {
            let ind = indent_of(&text[pd.range.start..pd.range.end]).to_string();
            (pd.range.end.min(text.len()), ind)
        }
        (None, Some(pl)) => {
            let ls = h.next_line;
            let ind = text[ls..pl.start].to_string();
            let next = line_bounds(text, ls).1;
            (next.min(text.len()), ind)
        }
        (None, None) => (h.next_line.min(text.len()), String::new()),
    }
}

/// Find the first open `CLOCK: [YYYY-MM-DD Day HH:MM]` line (without `--[...]`) in `doc`.
pub fn find_open_clock(doc: &Document) -> Option<OpenClock> {
    let text = doc.text.as_str();
    for (idx, h) in doc.outline.headlines.iter().enumerate() {
        let limit = entry_limit(doc, idx);
        let skips = closed_block_skips(text, h.next_line, limit);
        let mut pos = h.next_line;
        while pos < limit {
            if let Some(skip_end) = in_skip(&skips, pos) {
                pos = skip_end;
                continue;
            }
            let (end, next) = line_bounds(text, pos);
            if let Some(ParsedClock::Open(start)) = parse_clock_line(&text[pos..end]) {
                return Some(OpenClock {
                    heading: idx,
                    line_range: pos..end,
                    start,
                });
            }
            if next <= pos {
                break;
            }
            pos = next;
        }
    }
    None
}

/// Clock in on heading `idx` at `now`.
///
/// When `into_drawer` is `true`, inserts `CLOCK: [YYYY-MM-DD Day HH:MM]` at the top of an existing
/// closed `:LOGBOOK:` drawer (preserving its indentation), or creates a new `:LOGBOOK:` drawer
/// directly after planning/`:PROPERTIES:`. When `into_drawer` is `false`, inserts directly below
/// planning/`:PROPERTIES:` (matching an existing `CLOCK:` line's indentation if one starts there).
pub fn clock_in(
    doc: &Document,
    idx: usize,
    now: ClockTime,
    into_drawer: bool,
) -> Result<Vec<Splice>, OpError> {
    if idx >= doc.outline.headlines.len() {
        return Err(OpError::NotOnHeading);
    }
    let text = doc.text.as_str();
    let nl = doc.newline();
    let limit = entry_limit(doc, idx);
    let (after_meta, base_indent) = entry_meta_end_and_indent(doc, idx);
    let skips = closed_block_skips(text, after_meta, limit);
    let ts = now.format_inactive();

    if into_drawer {
        if let Some(drawer) = find_logbook_matching(text, after_meta, limit, &skips, |_| true) {
            let line = format!("{}CLOCK: {ts}{nl}", drawer.indent);
            return Ok(vec![Splice {
                from: drawer.body_start,
                to: drawer.body_start,
                insert: line,
            }]);
        }
        let prefix = if after_meta > bom_len(text) && !text[..after_meta].ends_with('\n') {
            nl
        } else {
            ""
        };
        let insert = format!(
            "{prefix}{base_indent}:LOGBOOK:{nl}{base_indent}CLOCK: {ts}{nl}{base_indent}:END:{nl}"
        );
        return Ok(vec![Splice {
            from: after_meta,
            to: after_meta,
            insert,
        }]);
    }

    let indent = if after_meta < limit {
        let (end, _) = line_bounds(text, after_meta);
        let line = &text[after_meta..end];
        if parse_clock_line(line).is_some() {
            indent_of(line).to_string()
        } else {
            base_indent
        }
    } else {
        base_indent
    };
    let prefix = if after_meta > bom_len(text) && !text[..after_meta].ends_with('\n') {
        nl
    } else {
        ""
    };
    let insert = format!("{prefix}{indent}CLOCK: {ts}{nl}");
    Ok(vec![Splice {
        from: after_meta,
        to: after_meta,
        insert,
    }])
}

/// Close the open `CLOCK:` line in `doc` at `now`, appending `--[YYYY-MM-DD Day HH:MM] =>  H:MM`.
///
/// Elapsed minutes are clamped at 0 if `now < start`. Returns `Err(OpError::NotOnTimestamp)` if
/// there is no open clock in `doc`.
pub fn clock_out(doc: &Document, now: ClockTime) -> Result<Vec<Splice>, OpError> {
    let open = find_open_clock(doc).ok_or(OpError::NotOnTimestamp)?;
    let elapsed = now.minutes_since(open.start);
    let hours = elapsed / 60;
    let mins = elapsed % 60;
    let end_ts = now.format_inactive();
    let suffix = format!("--{end_ts} => {hours:2}:{mins:02}");
    let trimmed_len = doc.text[open.line_range.clone()]
        .trim_end_matches([' ', '\t'])
        .len();
    let from = open.line_range.start + trimmed_len;
    Ok(vec![Splice {
        from,
        to: open.line_range.end,
        insert: suffix,
    }])
}

/// Cancel the open `CLOCK:` line in `doc`, removing the line and cleaning up an enclosing
/// `:LOGBOOK:` drawer if it becomes empty.
///
/// Returns `Err(OpError::NotOnTimestamp)` if there is no open clock in `doc`.
pub fn clock_cancel(doc: &Document) -> Result<Vec<Splice>, OpError> {
    let open = find_open_clock(doc).ok_or(OpError::NotOnTimestamp)?;
    let text = doc.text.as_str();
    let limit = entry_limit(doc, open.heading);
    let h = &doc.outline.headlines[open.heading];
    let (_, next_after_clock) = line_bounds(text, open.line_range.start);
    let skips = closed_block_skips(text, h.next_line, limit);

    if let Some(drawer) = find_logbook_matching(text, h.next_line, limit, &skips, |d| {
        d.body_start <= open.line_range.start && open.line_range.start < d.end_line_start
    }) {
        let before = text[drawer.body_start..open.line_range.start].trim();
        let after =
            text[next_after_clock.min(drawer.end_line_start)..drawer.end_line_start].trim();
        if before.is_empty() && after.is_empty() {
            return Ok(vec![Splice {
                from: drawer.start,
                to: drawer.end,
                insert: String::new(),
            }]);
        }
    }

    Ok(vec![Splice {
        from: open.line_range.start,
        to: next_after_clock,
        insert: String::new(),
    }])
}

/// Sum closed `CLOCK:` durations (in minutes) within heading `idx`'s own entry.
pub fn heading_clock_minutes(doc: &Document, idx: usize) -> u64 {
    let Some(h) = doc.outline.headlines.get(idx) else {
        return 0;
    };
    let text = doc.text.as_str();
    let limit = entry_limit(doc, idx);
    let skips = closed_block_skips(text, h.next_line, limit);
    let mut total: u64 = 0;
    let mut pos = h.next_line;
    while pos < limit {
        if let Some(skip_end) = in_skip(&skips, pos) {
            pos = skip_end;
            continue;
        }
        let (end, next) = line_bounds(text, pos);
        if let Some(ParsedClock::Closed(mins)) = parse_clock_line(&text[pos..end]) {
            total = total.saturating_add(mins);
        }
        if next <= pos {
            break;
        }
        pos = next;
    }
    total
}
