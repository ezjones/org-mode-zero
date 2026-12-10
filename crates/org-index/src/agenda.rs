//! The agenda engine: pure rows over an `AgendaSource`, after Org's `org-agenda-get-*`.
use crate::entry::IxStamp;
use crate::source::AgendaSource;
use org_core::{days_in_month, Date, Interval, Unit};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Day,
    Week,
    Fortnight,
    Month,
    Days(u32),
}

/// `week_start` counts like `Date::weekday`: 0 = Monday ... 6 = Sunday.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaSpec {
    pub start: Date,
    pub span: Span,
    pub warning_days: u32,
    pub week_start: u8,
    pub plain_stamps: bool,
    pub grid: Option<TimeGrid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeGrid {
    pub hours: Vec<u16>,
    pub only_today: bool,
    pub require_timed: bool,
    pub fill: String,
    pub now_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Scheduled,
    Deadline,
    Timestamp,
    Overdue,
    Upcoming,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowKey {
    pub rel: PathBuf,
    pub olpath: Vec<String>,
    pub nth: usize,
    pub date: Date,
    pub kind: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaRow {
    pub key: RowKey,
    pub kind: RowKind,
    pub rel: PathBuf,
    pub offset: usize,
    pub olpath: Vec<String>,
    pub category: String,
    pub keyword: Option<String>,
    pub done: bool,
    pub priority: Option<char>,
    pub title: String,
    pub tags: Vec<String>,
    pub time: Option<(u8, u8)>,
    pub end_time: Option<(u8, u8)>,
    pub lead: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridLine {
    Hour { at: u16 },
    Now { at: (u8, u8) },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaDay {
    pub date: Date,
    pub rows: Vec<AgendaRow>,
    pub grid: Vec<GridLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileSet {
    pub include: Vec<PathBuf>,
    pub exclude: Vec<PathBuf>,
}

fn date_of(d: (i32, u8, u8)) -> Date {
    Date { year: d.0, month: d.1, day: d.2 }
}

/// A repeater or warning in days (months 30, years 365, as Org's `org-get-wdays`; hours count as none).
fn unit_days(n: u32, unit: u8) -> i64 {
    let n = i64::from(n);
    match unit {
        0 => 0,
        1 => n,
        2 => 7 * n,
        3 => 30 * n,
        _ => 365 * n,
    }
}

/// Does `st` fall on `cur`: its date or a repeat of it (all three repeater kinds show alike). A date range is `block_pos`.
fn occurs(st: &IxStamp, cur: Date) -> bool {
    let base = date_of(st.date);
    if cur < base {
        return false;
    }
    let Some((_, n, unit)) = st.repeater else {
        return cur == base;
    };
    if n == 0 {
        return cur == base;
    }
    match unit {
        3 | 4 => {
            let step = if unit == 3 { n } else { 12 * n };
            let months = (cur.year - base.year) * 12 + i32::from(cur.month) - i32::from(base.month);
            months >= 0 && months as u32 % step == 0 && base.add(Interval { n: months as u32, unit: Unit::Month }) == cur
        }
        _ => {
            let step = unit_days(n, unit).max(1);
            base.days_between(&cur) % step == 0
        }
    }
}

/// A date range `<a>--<b>` shows on every day it covers as `(i/n):`, Org's block rows.
fn block_pos(st: &IxStamp, cur: Date) -> Option<String> {
    let end = date_of(st.end_date?);
    let base = date_of(st.date);
    (cur >= base && cur <= end).then(|| format!("({}/{}):", base.days_between(&cur) + 1, base.days_between(&end) + 1))
}

fn lead_trim(s: String) -> String {
    s.trim_end().to_string()
}

/// What one stamp contributes to one day: the kind, the lead and whether its own time shows.
fn scheduled_on(st: &IxStamp, done: bool, cur: Date, today: Date) -> Option<(RowKind, String, bool, i64)> {
    if !st.active {
        return None;
    }
    let base = date_of(st.date);
    if base > cur {
        return None;
    }
    let repeat_hit = cur > today && occurs(st, cur);
    if cur != base && cur != today && !repeat_hit {
        return None;
    }
    let diff = base.days_between(&cur);
    if let Some((_, n, unit)) = st.warning {
        if diff < unit_days(n, unit) {
            return None; // a delay (`-2d`) on SCHEDULED
        }
    }
    if done && base != cur {
        return None;
    }
    let past = base < today;
    let lead = if cur == today && past { lead_trim(format!("Sched.{diff:>2}x: ")) } else { "Scheduled:".to_string() };
    // Org's `past-scheduled`: any undone row of a stamp whose own date is before today, wherever it shows
    let kind = if done {
        RowKind::Done
    } else if past {
        RowKind::Overdue
    } else {
        RowKind::Scheduled
    };
    // Org adds 99 plus the days since the stamp's own date to the item's priority
    Some((kind, lead, cur == base || repeat_hit, 99 + diff))
}

fn deadline_on(st: &IxStamp, done: bool, cur: Date, today: Date, warning_days: u32) -> Option<(RowKind, String, bool, i64)> {
    if !st.active {
        return None;
    }
    let base = date_of(st.date);
    let repeat_hit = cur > today && occurs(st, cur);
    let diff = cur.days_between(&base); // base - cur
    if cur == base || repeat_hit {
    } else if cur != today {
        return None;
    } else if base > cur {
        let warn = st.warning.map_or(i64::from(warning_days), |(_, n, u)| unit_days(n, u));
        if diff > warn {
            return None;
        }
    }
    if done && base != cur {
        return None;
    }
    let today_view = cur == today;
    let (kind, lead) = if today_view && base < today {
        (RowKind::Overdue, lead_trim(format!("{:>2} d. ago: ", -diff)))
    } else if today_view && base > today {
        (RowKind::Upcoming, lead_trim(format!("In {diff:>3} d.: ")))
    } else {
        (RowKind::Deadline, "Deadline:".to_string())
    };
    let kind = if done { RowKind::Done } else { kind };
    let bonus = if today_view && cur != base { -diff } else { 0 };
    Some((kind, lead, cur == base || repeat_hit, bonus))
}

fn in_set(set: &FileSet, rel: &Path) -> bool {
    (set.include.is_empty() || set.include.iter().any(|p| rel.starts_with(p))) && !set.exclude.iter().any(|p| rel.starts_with(p))
}

fn view_days(spec: &AgendaSpec) -> Vec<Date> {
    let back = |d: Date| d.add_days(-i64::from((d.weekday() + 7 - spec.week_start % 7) % 7));
    let (start, n) = match spec.span {
        Span::Day => (spec.start, 1),
        Span::Week => (back(spec.start), 7),
        Span::Fortnight => (back(spec.start), 14),
        Span::Month => {
            let first = Date { day: 1, ..spec.start };
            (first, i64::from(days_in_month(first.year, first.month)))
        }
        Span::Days(n) => (spec.start, i64::from(n)),
    };
    (0..n).map(|i| start.add_days(i)).collect()
}

struct Item {
    day: usize,
    row: AgendaRow,
    score: i64,
}

/// Rows per day over `src`, only through each file's `planned` headings. Pure: `today` and `now` are arguments.
pub fn build_agenda(src: &AgendaSource, files: &FileSet, spec: &AgendaSpec, today: Date, now: (u8, u8)) -> Vec<AgendaDay> {
    let dates = view_days(spec);
    let mut items: Vec<Item> = Vec::new();
    for (rel, file) in src.files.iter() {
        if file.planned.is_empty() || !in_set(files, rel) {
            continue;
        }
        let mut nth: Option<HashMap<usize, usize>> = None;
        for &i in file.planned.iter() {
            let h = &file.headings[i];
            for (di, &cur) in dates.iter().enumerate() {
                let mut found: Vec<(RowKind, String, Option<&IxStamp>, bool, i64)> = Vec::new();
                if let Some(st) = &h.scheduled {
                    if let Some((k, lead, timed, b)) = scheduled_on(st, h.done, cur, today) {
                        found.push((k, lead, Some(st), timed, b));
                    }
                }
                if let Some(st) = &h.deadline {
                    if let Some((k, lead, timed, b)) = deadline_on(st, h.done, cur, today, spec.warning_days) {
                        found.push((k, lead, Some(st), timed, b));
                    }
                }
                if spec.plain_stamps {
                    let mut best: Option<&IxStamp> = None;
                    for st in h.plain_stamps.iter().chain(h.scheduled.iter()).chain(h.deadline.iter()).filter(|s| s.active) {
                        if let Some(lead) = block_pos(st, cur) {
                            found.push((RowKind::Timestamp, lead, None, false, 0));
                        }
                    }
                    for st in h.plain_stamps.iter().filter(|s| s.active && s.end_date.is_none() && occurs(s, cur)) {
                        if best.is_none_or(|b| (st.time.is_none(), st.time) < (b.time.is_none(), b.time)) {
                            best = Some(st);
                        }
                    }
                    if let Some(st) = best {
                        found.push((RowKind::Timestamp, String::new(), Some(st), true, 0));
                    }
                }
                for (kind, lead, st, timed, bonus) in found {
                    let nth = *nth
                        .get_or_insert_with(|| {
                            let mut seen: HashMap<&[String], usize> = HashMap::new();
                            let mut out = HashMap::new();
                            for (j, hh) in file.headings.iter().enumerate() {
                                let c = seen.entry(&hh.olpath).or_insert(0);
                                out.insert(j, *c);
                                *c += 1;
                            }
                            out
                        })
                        .get(&i)
                        .unwrap_or(&0);
                    let (time, end_time) = match st {
                        Some(s) if timed => (s.time, s.end_time),
                        _ => (None, None),
                    };
                    // `org-get-priority`: A 2000, B 1000, C 0; no cookie counts as B
                    let base_pri = i64::from(b'C' - h.priority.map_or(b'B', |c| c as u8).clamp(b'A', b'C')) * 1000;
                    items.push(Item {
                        day: di,
                        score: base_pri + bonus,
                        row: AgendaRow {
                            key: RowKey { rel: rel.clone(), olpath: h.olpath.to_vec(), nth, date: cur, kind: kind as u8 },
                            kind,
                            rel: rel.clone(),
                            offset: h.offset,
                            olpath: h.olpath.to_vec(),
                            category: file.category.clone(),
                            keyword: h.keyword.clone(),
                            done: h.done,
                            priority: h.priority,
                            title: h.title.clone(),
                            tags: h.tags.clone(),
                            time,
                            end_time,
                            lead,
                        },
                    });
                }
            }
        }
    }
    let mut days: Vec<AgendaDay> = dates.iter().map(|&date| AgendaDay { date, rows: Vec::new(), grid: Vec::new() }).collect();
    let mut per_day: Vec<Vec<Item>> = days.iter().map(|_| Vec::new()).collect();
    for it in items {
        per_day[it.day].push(it);
    }
    // time-up, then priority-down (Org's score: the cookie, plus a bonus for lateness), category; the sort is stable
    for (d, mut its) in days.iter_mut().zip(per_day) {
        its.sort_by(|a, b| {
            let t = |r: &AgendaRow| (r.time.is_none(), r.time);
            t(&a.row).cmp(&t(&b.row)).then(b.score.cmp(&a.score)).then_with(|| a.row.category.cmp(&b.row.category))
        });
        d.rows = its.into_iter().map(|i| i.row).collect();
        if let Some(g) = &spec.grid {
            if (!g.only_today || d.date == today) && (!g.require_timed || d.rows.iter().any(|r| r.time.is_some())) {
                let key = |at: u16| u32::from(at / 100) * 60 + u32::from(at % 100);
                let mut hours = g.hours.clone();
                hours.sort_unstable();
                let now_key = u32::from(now.0) * 60 + u32::from(now.1);
                let mut now_at = (d.date == today).then_some(now_key);
                for at in hours {
                    if now_at.is_some_and(|n| n < key(at)) {
                        d.grid.push(GridLine::Now { at: now });
                        now_at = None;
                    }
                    d.grid.push(GridLine::Hour { at });
                }
                if now_at.is_some() {
                    d.grid.push(GridLine::Now { at: now });
                }
            }
        }
    }
    days
}
