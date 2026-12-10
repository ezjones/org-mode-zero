//! A repeating task marked done: Org's `org-auto-repeat-maybe`, checked against Emacs 30.2
//! (`tools/org-golden-repeat.sh`).
//!
//! Marking a task done when its entry holds an active timestamp with a repeater:
//! - every such stamp in the entry (the heading, the planning line and the text up to the next
//!   heading) moves by its repeater: `+` once, `++` to the first date after today, `.+` from today;
//! - the state goes back (`REPEAT_TO_STATE`, else the head of the old state's sequence, else the
//!   old state for a type sequence, else no keyword), with no `CLOSED:`;
//! - a `SCHEDULED:` with no repeater is removed;
//! - `:LAST_REPEAT:` is set to now and the state change is logged (`org-log-repeat` is `time`).
//!
//! All of it is one list of splices over the source text: stamps change only in their date, weekday
//! and time bytes, and a repeater, warning or limit is never touched.
use crate::document::Document;
use crate::ops::{
    keyword_splice, next_todo, log_plan, seq_head, seq_index, this_keyword, todo_log, without_closed, LogEntry, OpError, OpResult,
    Splice, Stamp, TodoHow,
};
use crate::settings::{LogWhat, SeqKind};
use crate::timestamp::{timestamps_in, Date, Field, RepeatKind, Timestamp, Unit};
use std::ops::Range;

/// The result of a repeat: the one op and Org's `Entry repeats: ...` echo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeated {
    pub op: OpResult,
    pub message: String,
}

/// One stamp's new date and time.
struct Moved {
    /// Splices over the document text: date, weekday and time bytes only.
    edits: Vec<Splice>,
    /// The stamp as it reads afterwards (Org's `org-last-changed-timestamp`), brackets included.
    text: String,
    /// `SCHEDULED:`, `DEADLINE:` or `Plain:`.
    kind: &'static str,
}

fn weekday_name(d: Date) -> &'static str {
    crate::timestamp::DAYS[d.weekday() as usize]
}

/// `d` plus `months` months, the day kept: a day past the month's end overflows into the next
/// month, as Emacs's `encode-time` does (Jan 31 plus a month is Mar 3).
fn add_months_overflow(d: Date, months: i64) -> Date {
    let total = i64::from(d.year) * 12 + i64::from(d.month) - 1 + months;
    let (year, month) = (total.div_euclid(12) as i32, total.rem_euclid(12) as u8 + 1);
    let first = Date { year, month, day: 1 };
    first.add_days(i64::from(d.day) - 1)
}

/// A date and the minute of the day (when the stamp has a time).
#[derive(Clone, Copy)]
struct At {
    date: Date,
    minute: Option<i64>,
    end_minute: Option<i64>,
}

fn shift_once(a: At, n: u32, unit: Unit) -> At {
    let n = i64::from(n);
    match unit {
        Unit::Hour => {
            let m = a.minute.unwrap_or(0) + n * 60;
            At {
                date: a.date.add_days(m.div_euclid(1440)),
                minute: Some(m.rem_euclid(1440)),
                end_minute: a.end_minute.map(|e| (e + n * 60).rem_euclid(1440)),
            }
        }
        Unit::Day => At { date: a.date.add_days(n), ..a },
        Unit::Week => At { date: a.date.add_days(7 * n), ..a },
        Unit::Month => At { date: add_months_overflow(a.date, n), ..a },
        Unit::Year => At { date: add_months_overflow(a.date, 12 * n), ..a },
    }
}

/// `a` after Org's shift for `kind`.
fn shifted(a: At, kind: RepeatKind, n: u32, unit: Unit, now: &Stamp) -> At {
    let today = Date { year: now.year, month: now.month, day: now.day };
    let now_minute = i64::from(now.hour) * 60 + i64::from(now.minute);
    match kind {
        RepeatKind::Cumulate => shift_once(a, n, unit),
        RepeatKind::Restart => {
            let base = if unit == Unit::Hour {
                let len = match (a.minute, a.end_minute) {
                    (Some(s), Some(e)) => Some((e - s).rem_euclid(1440)),
                    _ => None,
                };
                At { date: today, minute: Some(now_minute), end_minute: len.map(|l| (now_minute + l).rem_euclid(1440)) }
            } else {
                At { date: today, ..a }
            };
            shift_once(base, n, unit)
        }
        RepeatKind::CatchUp => {
            let mut a = shift_once(a, n, unit);
            loop {
                let past = if unit == Unit::Hour {
                    let diff = a.date.days_between(&today) * 1440 + now_minute - a.minute.unwrap_or(0);
                    diff >= 0
                } else {
                    today >= a.date
                };
                if !past {
                    return a;
                }
                a = shift_once(a, n, unit);
            }
        }
    }
}

fn hhmm(m: i64) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The shifted stamp `t` (active, with a repeater), or `None` when it is not repeating.
fn move_stamp(doc: &Document, t: &Timestamp, planning: Option<&Range<usize>>, now: &Stamp) -> Result<Option<Moved>, OpError> {
    let Some(rep) = t.repeat else { return Ok(None) };
    if rep.every.n == 0 {
        return Ok(None);
    }
    if rep.every.unit == Unit::Hour && t.time.is_none() {
        return Err(OpError::RepeatNeedsHour { hours: rep.every.n });
    }
    let field = |f| t.fields.iter().find(|(g, _)| *g == f).map(|(_, r)| r.clone());
    let at = At {
        date: t.ymd(),
        minute: t.time.map(|(h, m)| i64::from(h) * 60 + i64::from(m)),
        end_minute: t.end_time.map(|(h, m)| i64::from(h) * 60 + i64::from(m)),
    };
    let to = shifted(at, rep.kind, rep.every.n, rep.every.unit, now);
    let (y, d) = (field(Field::Year).unwrap(), field(Field::Day).unwrap());
    let mut edits = vec![Splice { from: y.start, to: d.end, insert: format!("{:04}-{:02}-{:02}", to.date.year, to.date.month, to.date.day) }];
    let name = weekday_name(to.date);
    match field(Field::Weekday) {
        Some(w) => edits.push(Splice { from: w.start, to: w.end, insert: name.to_string() }),
        None => edits.push(Splice { from: d.end, to: d.end, insert: format!(" {name}") }),
    }
    if let (Some(h), Some(m), Some(min)) = (field(Field::Hour), field(Field::Minute), to.minute) {
        if rep.every.unit == Unit::Hour {
            edits.push(Splice { from: h.start, to: m.end, insert: hhmm(min) });
            if let (Some(eh), Some(em), Some(e)) =
                (field(Field::EndHour), field(Field::EndMinute), to.end_minute)
            {
                edits.push(Splice { from: eh.start, to: em.end, insert: hhmm(e) });
            }
        }
    }
    // The stamp's own text (a `<a>--<b>` pair counts its first half only).
    let whole = &doc.text[t.range.clone()];
    let first_end = whole.find('>').map_or(whole.len(), |i| i + 1);
    let base = t.range.start;
    let mut text = whole[..first_end].to_string();
    let mut sorted: Vec<&Splice> = edits.iter().collect();
    sorted.sort_by_key(|s| (s.from, s.to));
    for s in sorted.iter().rev() {
        if s.to - base <= first_end {
            text.replace_range(s.from - base..s.to - base, &s.insert);
        }
    }
    let kind = match planning {
        Some(r) if r.contains(&t.range.start) => {
            let before = &doc.text[r.start..t.range.start];
            match (before.rfind("SCHEDULED:"), before.rfind("DEADLINE:")) {
                (Some(s), Some(d)) => if s > d { "SCHEDULED:" } else { "DEADLINE:" },
                (Some(_), None) => "SCHEDULED:",
                (None, Some(_)) => "DEADLINE:",
                (None, None) => "Plain:",
            }
        }
        _ => "Plain:",
    };
    Ok(Some(Moved { edits, text, kind }))
}

/// Every repeating active stamp of heading `idx`'s entry (up to the next heading), in text order.
fn entry_stamps(doc: &Document, idx: usize) -> Vec<Timestamp> {
    let h = &doc.outline.headlines[idx];
    let end = doc.outline.headlines.get(idx + 1).map_or(doc.text.len(), |n| n.line_start);
    timestamps_in(&doc.text[h.line_start..end], h.line_start).into_iter().filter(|t| t.active && t.repeat.is_some()).collect()
}

/// Does the entry repeat? Org looks at the first stamp with a repeater: a zero interval is no repeat.
pub(crate) fn entry_repeats(doc: &Document, idx: usize) -> bool {
    entry_stamps(doc, idx).first().is_some_and(|t| t.repeat.is_some_and(|r| r.every.n != 0))
}

fn moves(doc: &Document, idx: usize, now: &Stamp) -> Result<Vec<Moved>, OpError> {
    let planning = doc.outline.headlines[idx].planning.clone();
    let mut out = Vec::new();
    // Org writes `:LAST_REPEAT:` before it shifts, so a stamp on an existing one is never shifted or echoed.
    let last_repeat = doc.outline.headlines[idx]
        .properties
        .as_ref()
        .and_then(|p| p.entries.iter().find(|e| e.key.eq_ignore_ascii_case("LAST_REPEAT")))
        .map(|e| e.line.clone());
    for t in entry_stamps(doc, idx) {
        if last_repeat.as_ref().is_some_and(|l| l.start <= t.range.start && t.range.start < l.end.max(l.start + 1)) {
            continue;
        }
        if let Some(m) = move_stamp(doc, &t, planning.as_ref(), now)? {
            out.push(m);
        }
    }
    Ok(out)
}

fn message_of(moved: &[Moved]) -> String {
    let mut m = String::from("Entry repeats: ");
    for s in moved {
        m.push_str(s.kind);
        m.push(' ');
        m.push_str(&s.text);
        m.push(' ');
    }
    m
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Start of the line holding `at`.
fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// `SCHEDULED: <..>` and the blanks after it cut out of `line`, with the one blank before it when
/// text precedes it (Org's `org-remove-timestamp-with-keyword`).
fn without_scheduled(line: &str) -> String {
    let Some(s) = line.find("SCHEDULED:") else { return line.to_string() };
    let after = &line[s + "SCHEDULED:".len()..];
    let skip = after.len() - after.trim_start_matches(' ').len();
    let Some(close) = after[skip..].find('>') else { return line.to_string() };
    let mut end = s + "SCHEDULED:".len() + skip + close + 1;
    while line[end..].starts_with([' ', '\t']) {
        end += 1;
    }
    let mut start = s;
    if !line[..start].trim().is_empty() && line[..start].ends_with(' ') {
        start -= 1;
    }
    format!("{}{}", &line[..start], &line[end..])
}

/// Marking heading `idx` done (`to`, reached as `how`) when it repeats: the one op and the echo.
/// `None` when `to` is not a done state, the heading was already done, or nothing in it repeats.
pub(crate) fn repeat_with(
    doc: &Document,
    idx: usize,
    to: Option<&str>,
    how: &TodoHow,
    now: &Stamp,
    note: Option<&str>,
) -> Result<Option<Repeated>, OpError> {
    let Some(to) = to else { return Ok(None) };
    let s = &doc.settings;
    let h = doc.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    let this = this_keyword(doc, idx).filter(|w| s.is_keyword(w));
    if !s.is_done(to) || this.is_some_and(|w| s.is_done(w)) || !entry_repeats(doc, idx) {
        return Ok(None);
    }
    let moved = moves(doc, idx, now)?;
    let message = message_of(&moved);
    // The state the task goes back to.
    let flat = s.flat_keywords();
    let own = h.properties.as_ref().and_then(|p| p.entries.iter().find(|e| e.key.eq_ignore_ascii_case("REPEAT_TO_STATE")));
    let back: Option<String> = match own.map(|e| e.value.trim()).filter(|v| flat.contains(v)) {
        Some(v) => Some(v.to_string()),
        None => match this.and_then(|w| seq_index(doc, w)) {
            Some(i) if s.todo[i].kind == SeqKind::Type => this.map(String::from),
            Some(i) => seq_head(&s.todo[i]),
            None => None,
        },
    };
    let nl = doc.newline();
    let text = doc.text.as_str();
    let mut splices = Vec::new();
    if back.as_deref() != this {
        splices.push(keyword_splice(doc, idx, back.as_deref()));
    }
    splices.extend(crate::cookies::parent_cookie_splices(doc, idx, back.as_deref()));
    // Stamps outside the planning line change in place; the planning line is rebuilt as a whole.
    let plan_range = h.planning.clone();
    let mut plan_edits: Vec<Splice> = Vec::new();
    for m in &moved {
        for e in &m.edits {
            match &plan_range {
                Some(r) if r.contains(&e.from) || e.from == r.end => plan_edits.push(e.clone()),
                _ => splices.push(e.clone()),
            }
        }
    }
    let mut indent = String::new();
    if let Some(r) = &plan_range {
        let ls = line_start(text, r.start);
        indent = indent_of(&text[ls..r.start]).to_string();
        let mut line = text[r.clone()].to_string();
        plan_edits.sort_by_key(|e| (e.from, e.to));
        for e in plan_edits.iter().rev() {
            line.replace_range(e.from - r.start..e.to - r.start, &e.insert);
        }
        let planning = crate::timestamp::planning_of(doc, idx);
        if let Some(sched) = &planning.scheduled {
            if sched.repeat.is_none() && sched.repeater.is_none() {
                line = without_scheduled(&line);
            }
        }
        if let Some(l) = without_closed(&line) {
            line = l;
        }
        if line.trim().is_empty() {
            let (_, next) = crate::drawer::line_bounds(text, r.start);
            splices.push(Splice { from: ls, to: next.min(text.len()), insert: String::new() });
        } else if line != text[r.clone()] {
            splices.push(Splice { from: r.start, to: r.end, insert: line });
        }
    }
    // `:LAST_REPEAT:` in the property drawer.
    let stamp = now.inactive();
    let log_from = match (&h.properties, &plan_range) {
        (Some(pd), _) => pd.range.end,
        (None, Some(r)) => crate::drawer::line_bounds(text, r.start).1,
        (None, None) => h.next_line,
    };
    let mut base = indent.clone();
    let mut drawer_splice: Option<Splice> = None;
    match &h.properties {
        Some(pd) => {
            base = indent_of(&text[line_start(text, pd.range.start)..pd.range.end]).to_string();
            match pd.entries.iter().find(|e| e.key.eq_ignore_ascii_case("LAST_REPEAT")) {
                Some(e) => {
                    let line = &text[e.line.clone()];
                    splices.push(Splice {
                        from: e.line.start,
                        to: e.line.end,
                        insert: format!("{}:{}: {stamp}", indent_of(line), e.key),
                    });
                }
                None => {
                    let drawer = &text[pd.range.clone()];
                    let body = drawer.trim_end_matches(['\r', '\n']);
                    let end_line = pd.range.start + body.rfind('\n').map_or(0, |i| i + 1);
                    splices.push(Splice { from: end_line, to: end_line, insert: format!("{base}:LAST_REPEAT: {stamp}{nl}") });
                }
            }
        }
        None => {
            let at = log_from.min(text.len());
            let prefix = if at > 0 && !text[..at].ends_with('\n') { nl } else { "" };
            drawer_splice = Some(Splice {
                from: at,
                to: at,
                insert: format!("{prefix}{indent}:PROPERTIES:{nl}{indent}:LAST_REPEAT: {stamp}{nl}{indent}:END:{nl}"),
            });
        }
    }
    // The log entry: the one the state change asked for, else `org-log-repeat`'s default time stamp.
    let plan = log_plan(doc, idx, Some(to), how);
    let (kind, what) = plan.entry.unwrap_or((LogEntry::State, LogWhat::Time));
    if !(what == LogWhat::Note && note.is_none()) {
        let from = this;
        let head = match kind {
            LogEntry::Done => todo_log::entry_head(kind, Some(to), from, now),
            LogEntry::State => {
                let q = |w: &str| format!("{:<12}", format!("\"{w}\""));
                format!("- State {} from {} {stamp}", q(to), q(from.unwrap_or("")))
            }
        };
        let note = if what == LogWhat::Note { note.map(str::trim).filter(|n| !n.is_empty()) } else { None };
        let mut log = todo_log::log_splice_at(doc, idx, head, note, &base);
        match drawer_splice.take() {
            Some(mut d) if d.from == log.from => {
                // One insert: the drawer, then the entry (the entry's leading newline is the drawer's now).
                if let Some(rest) = log.insert.strip_prefix(nl) {
                    log.insert = rest.to_string();
                }
                d.insert.push_str(&log.insert);
                splices.push(d);
            }
            Some(d) => {
                splices.push(d);
                splices.push(log);
            }
            None => splices.push(log),
        }
    }
    splices.extend(drawer_splice);
    let caret = crate::list_ops::map_caret(h.line_start, &splices);
    Ok(Some(Repeated { op: OpResult { splices, caret }, message }))
}

/// Marking heading `idx` done as `how` says, when it repeats. `None` when it has no repeater (or the
/// change is not to a done state from a state that is not done).
pub fn repeat_done(doc: &Document, idx: usize, now: Stamp, how: &TodoHow) -> Result<Option<OpResult>, OpError> {
    let to = next_todo(doc, idx, how)?;
    Ok(repeat_with(doc, idx, to.as_deref(), how, &now, None)?.map(|r| r.op))
}

/// Org's echo for marking heading `idx` done (`Entry repeats: SCHEDULED: <...> `, with the trailing
/// space Org's has), `None` when it does not repeat. Call it on the text before the change.
pub fn repeat_message(doc: &Document, idx: usize, now: &Stamp) -> Option<String> {
    if idx >= doc.outline.headlines.len() || !entry_repeats(doc, idx) {
        return None;
    }
    moves(doc, idx, now).ok().map(|m| message_of(&m))
}
