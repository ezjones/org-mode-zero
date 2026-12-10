//! Org timestamps: hand-written parse and format, and changing the field under the caret
//! (`org-timestamp-change`). Every op returns splices over the source text plus a caret.
use crate::document::Document;
use crate::ops::{OpError, OpResult, Splice};
use std::ops::Range;

/// A part of a timestamp the caret can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Year,
    Month,
    Day,
    Weekday,
    Hour,
    Minute,
    EndHour,
    EndMinute,
    RepeaterSign,
    RepeaterValue,
    RepeaterUnit,
    WarningSign,
    WarningValue,
    WarningUnit,
}

/// One timestamp, `<...>` or `[...]`; ranges are byte offsets into the document, brackets included.
/// `repeater` is (range, kind, value, unit) with kind `'+'` (`+`), `'c'` (`++`) or `'r'` (`.+`);
/// `warning` is (range, value, unit). `fields` holds the byte range of every part, in text order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timestamp {
    pub range: Range<usize>,
    pub active: bool,
    pub date: (i32, u8, u8),
    pub time: Option<(u8, u8)>,
    pub end_time: Option<(u8, u8)>,
    pub repeater: Option<(Range<usize>, char, u32, char)>,
    pub warning: Option<(Range<usize>, u32, char)>,
    pub fields: Vec<(Field, Range<usize>)>,
    /// Plan 7's typed views, beside the tuple fields above. `end_date` is set only by
    /// [`parse_timestamp`] for a `<a>--<b>` date range (then `range` covers both stamps).
    pub end_date: Option<Date>,
    pub repeat: Option<Repeater>,
    pub warn: Option<Warning>,
}

pub(crate) const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// Field order is text order; where two fields touch (a value and its unit) the later one wins.
const UNITS: [char; 4] = ['d', 'w', 'm', 'y'];

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        let ok = self.peek() == Some(c);
        self.i += usize::from(ok);
        ok
    }
    /// `lo..=hi` digits; the number and its byte range.
    fn digits(&mut self, lo: usize, hi: usize) -> Option<(u32, Range<usize>)> {
        let s = self.i;
        while self.i - s < hi && self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i - s < lo {
            return None;
        }
        let mut n: u32 = 0;
        for &c in &self.b[s..self.i] {
            n = n.checked_mul(10)?.checked_add(u32::from(c - b'0'))?;
        }
        Some((n, s..self.i))
    }
    /// A word boundary: the next byte is a space or the closing bracket.
    fn at_boundary(&self, close: u8) -> bool {
        matches!(self.peek(), Some(c) if c == b' ' || c == close)
    }
}

impl Timestamp {
    /// Parse the timestamp whose opening bracket is at `start` in `text`; `None` when the bytes
    /// there are not a well-formed timestamp.
    pub fn parse_at(text: &str, start: usize) -> Option<Timestamp> {
        let b = text.as_bytes();
        let (active, close) = match b.get(start)? {
            b'<' => (true, b'>'),
            b'[' => (false, b']'),
            _ => return None,
        };
        let mut p = P { b, i: start + 1 };
        let mut fields = Vec::new();
        let (y, yr) = p.digits(4, 4)?;
        p.eat(b'-').then_some(())?;
        let (m, mr) = p.digits(2, 2)?;
        p.eat(b'-').then_some(())?;
        let (d, dr) = p.digits(2, 2)?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        fields.push((Field::Year, yr));
        fields.push((Field::Month, mr));
        fields.push((Field::Day, dr));
        let (mut time, mut end_time, mut repeater, mut warning) = (None, None, None, None);
        let mut stage = 0;
        while p.peek() == Some(b' ') {
            while p.eat(b' ') {}
            let c = p.peek()?;
            if c.is_ascii_digit() && stage < 2 {
                let (h, hr) = p.digits(1, 2)?;
                p.eat(b':').then_some(())?;
                let (mi, mr) = p.digits(2, 2)?;
                if h > 23 || mi > 59 {
                    return None;
                }
                time = Some((h as u8, mi as u8));
                fields.push((Field::Hour, hr));
                fields.push((Field::Minute, mr));
                if p.peek() == Some(b'-') && p.b.get(p.i + 1).is_some_and(u8::is_ascii_digit) {
                    p.i += 1;
                    let (h, hr) = p.digits(1, 2)?;
                    p.eat(b':').then_some(())?;
                    let (mi, mr) = p.digits(2, 2)?;
                    if h > 23 || mi > 59 {
                        return None;
                    }
                    end_time = Some((h as u8, mi as u8));
                    fields.push((Field::EndHour, hr));
                    fields.push((Field::EndMinute, mr));
                }
                stage = 2;
            } else if c == b'+' || c == b'.' || c == b'-' {
                let s = p.i;
                let (is_rep, kind) = match c {
                    b'+' => (true, if p.b.get(p.i + 1) == Some(&b'+') { 'c' } else { '+' }),
                    b'.' => (true, 'r'),
                    _ => (false, '-'),
                };
                if (is_rep && repeater.is_some()) || (!is_rep && warning.is_some()) {
                    return None;
                }
                match c {
                    b'.' => {
                        p.i += 1;
                        p.eat(b'+').then_some(())?;
                    }
                    b'+' => p.i += 1 + usize::from(kind == 'c'),
                    _ => p.i += 1 + usize::from(p.b.get(p.i + 1) == Some(&b'-')),
                }
                let sign = s..p.i;
                let (v, vr) = p.digits(1, 9)?;
                let u = p.peek().filter(|u| b"hdwmy".contains(u))?;
                let ur = p.i..p.i + 1;
                p.i += 1;
                let u = u as char;
                if is_rep && p.peek() == Some(b'/') {
                    p.i += 1;
                    p.digits(1, 9)?;
                    p.peek().filter(|u| b"hdwmy".contains(u))?;
                    p.i += 1;
                }
                if is_rep {
                    fields.push((Field::RepeaterSign, sign));
                    fields.push((Field::RepeaterValue, vr));
                    fields.push((Field::RepeaterUnit, ur));
                    repeater = Some((s..p.i, kind, v, u));
                } else {
                    fields.push((Field::WarningSign, sign));
                    fields.push((Field::WarningValue, vr));
                    fields.push((Field::WarningUnit, ur));
                    warning = Some((s..p.i, v, u));
                }
                stage = 3;
            } else if stage == 0 {
                let s = p.i;
                let rest = &text[s..];
                let len = rest
                    .find(|c: char| matches!(c, ']' | '[' | '<' | '>' | '+' | '-' | ' ' | '\r' | '\n') || c.is_ascii_digit())
                    .unwrap_or(rest.len());
                if len == 0 {
                    return None;
                }
                p.i += len;
                fields.push((Field::Weekday, s..p.i));
                stage = 1;
            } else {
                return None;
            }
            if !p.at_boundary(close) {
                return None;
            }
        }
        p.eat(close).then_some(())?;
        let typed_repeat = repeater.as_ref().and_then(|(r, kind, v, u)| {
            let kind = match kind {
                '+' => RepeatKind::Cumulate,
                'c' => RepeatKind::CatchUp,
                _ => RepeatKind::Restart,
            };
            let upto = text[r.clone()].split_once('/').and_then(|(_, t)| Interval::parse(t));
            Some(Repeater { kind, every: Interval { n: *v, unit: Unit::from_char(*u)? }, upto })
        });
        let typed_warn = warning.as_ref().and_then(|(r, v, u)| {
            Some(Warning { first_only: text[r.clone()].starts_with("--"), by: Interval { n: *v, unit: Unit::from_char(*u)? } })
        });
        Some(Timestamp {
            range: start..p.i,
            active,
            date: (y as i32, m as u8, d as u8),
            time,
            end_time,
            repeater,
            warning,
            fields,
            end_date: None,
            repeat: typed_repeat,
            warn: typed_warn,
        })
    }

    /// The canonical text: single spaces, the weekday name recomputed.
    pub fn format(&self) -> String {
        let (y, m, d) = self.date;
        let (o, c) = if self.active { ('<', '>') } else { ('[', ']') };
        let mut s = format!("{o}{y:04}-{m:02}-{d:02} {}", DAYS[weekday(y, m, d) as usize]);
        if let Some((h, mi)) = self.time {
            s += &format!(" {h:02}:{mi:02}");
            if let Some((h, mi)) = self.end_time {
                s += &format!("-{h:02}:{mi:02}");
            }
        }
        if let Some((_, kind, v, u)) = &self.repeater {
            s += &format!(" {}{v}{u}", match kind { 'c' => "++", 'r' => ".+", _ => "+" });
        }
        if let Some((_, v, u)) = &self.warning {
            s += &format!(" -{v}{u}");
        }
        s.push(c);
        s
    }

    fn field(&self, f: Field) -> Option<Range<usize>> {
        self.fields.iter().find(|(g, _)| *g == f).map(|(_, r)| r.clone())
    }
}

pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days in `month` (1-12) of `year`.
pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date; `day` may overflow its month.
pub(crate) fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468 + i64::from(d) - 1
}

pub(crate) fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m as u8, d as u8)
}

/// 0 = Monday ... 6 = Sunday, as `Stamp::weekday`.
pub fn weekday(year: i32, month: u8, day: u8) -> u8 {
    (days_from_civil(year, month, day) + 3).rem_euclid(7) as u8
}

/// Clamp into the text, past the BOM, and down to a char boundary.
pub(crate) fn norm_offset(doc: &Document, offset: usize) -> usize {
    let text = &doc.text;
    let mut o = offset.min(text.len()).max(crate::scan::bom_len(text));
    while !text.is_char_boundary(o) {
        o -= 1;
    }
    o
}

/// The timestamp under `offset`: the caret on its brackets, inside it, or just after the closing
/// bracket (Org's lax `org-at-timestamp-p`). Only the caret's own line is read.
pub fn timestamp_at(doc: &Document, offset: usize) -> Option<Timestamp> {
    let text = &doc.text;
    let offset = norm_offset(doc, offset);
    let ls = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let le = text[offset..].find('\n').map_or(text.len(), |i| offset + i);
    let le = if text[..le].ends_with('\r') { le - 1 } else { le };
    if offset > le {
        return None;
    }
    let (mut inside, mut after) = (None, None);
    let mut i = ls;
    while i < le {
        if matches!(text.as_bytes()[i], b'<' | b'[') {
            if let Some(t) = Timestamp::parse_at(&text[..le], i) {
                i = t.range.end;
                if t.range.start <= offset && offset < t.range.end {
                    inside = Some(t);
                } else if t.range.end == offset {
                    after = Some(t);
                }
                continue;
            }
        }
        i += 1;
    }
    inside.or(after)
}

/// What the caret is on.
enum Where {
    Bracket,
    After,
    Field(Field, Range<usize>),
}

fn locate(t: &Timestamp, c: usize) -> Option<Where> {
    if c == t.range.start || c + 1 == t.range.end {
        return Some(Where::Bracket);
    }
    if c == t.range.end {
        return Some(Where::After);
    }
    // A field owns the character after it too (Org's inclusive match ranges); the later field wins.
    t.fields.iter().rev().find(|(_, r)| r.start <= c && c <= r.end).map(|(f, r)| Where::Field(*f, r.clone()))
}

/// The values a change produces; unchanged parts are not spliced.
struct New {
    date: (i32, u8, u8),
    time: Option<(u8, u8)>,
    end: Option<(u8, u8)>,
    rep: Option<(u32, char)>,
    warn: Option<(u32, char)>,
}

fn normalize(y: i32, m: u8, d: u8) -> (i32, u8, u8) {
    civil_from_days(days_from_civil(y, m, 1) + i64::from(d) - 1)
}

fn add_minutes(t: (u8, u8), by: i64) -> (u8, u8) {
    let n = (i64::from(t.0) * 60 + i64::from(t.1) + by).rem_euclid(1440);
    ((n / 60) as u8, (n % 60) as u8)
}

fn step_unit(u: char, delta: i32) -> Option<char> {
    let at = UNITS.iter().position(|x| *x == u)? as i64;
    Some(UNITS[(at + i64::from(delta)).clamp(0, 3) as usize])
}

/// `org-timestamp-change` for one field. `None` when the change has no effect.
fn compute(t: &Timestamp, f: Field, delta: i32) -> Result<New, OpError> {
    let mut n = New {
        date: t.date,
        time: t.time,
        end: t.end_time,
        rep: t.repeater.as_ref().map(|r| (r.2, r.3)),
        warn: t.warning.as_ref().map(|w| (w.1, w.2)),
    };
    let (y, m, d) = t.date;
    let days = days_from_civil(y, m, d);
    match f {
        Field::Year => n.date = normalize(y.checked_add(delta).ok_or(OpError::BadDate)?, m, d),
        Field::Month => {
            let total = i64::from(y) * 12 + i64::from(m) - 1 + i64::from(delta);
            n.date = normalize(total.div_euclid(12) as i32, total.rem_euclid(12) as u8 + 1, d);
        }
        Field::Day | Field::Weekday => n.date = civil_from_days(days + i64::from(delta)),
        Field::Hour | Field::Minute => {
            let Some((h, mi)) = t.time else { return Ok(n) };
            let by = if f == Field::Hour {
                60 * i64::from(delta)
            } else {
                // Org rounds minutes to a multiple of five: a step goes to the next multiple.
                let mut cur = i64::from(mi);
                for _ in 0..delta.unsigned_abs() {
                    cur = if delta > 0 { (cur.div_euclid(5) + 1) * 5 } else if cur.rem_euclid(5) == 0 { cur - 5 } else { cur.div_euclid(5) * 5 };
                }
                cur - i64::from(mi)
            };
            let total = i64::from(h) * 60 + i64::from(mi) + by;
            n.date = civil_from_days(days + total.div_euclid(1440));
            n.time = Some(add_minutes((h, mi), by));
            n.end = t.end_time.map(|e| add_minutes(e, by));
        }
        Field::EndHour => n.end = t.end_time.map(|e| add_minutes(e, 60 * i64::from(delta))),
        Field::EndMinute => n.end = t.end_time.map(|e| add_minutes(e, i64::from(delta))),
        Field::RepeaterSign | Field::WarningSign => {}
        // `++` and `.+` repeaters, and an hour unit, are left alone, as Emacs 30.2 does.
        Field::RepeaterValue if t.repeater.as_ref().is_some_and(|r| r.1 == '+') => {
            n.rep = n.rep.map(|(v, u)| ((i64::from(v) + i64::from(delta)).clamp(1, 999_999_999) as u32, u));
        }
        Field::RepeaterUnit if t.repeater.as_ref().is_some_and(|r| r.1 == '+') => {
            n.rep = n.rep.map(|(v, u)| (v, step_unit(u, delta).unwrap_or(u)));
        }
        Field::RepeaterValue | Field::RepeaterUnit => {}
        Field::WarningValue => n.warn = n.warn.map(|(v, u)| ((i64::from(v) + i64::from(delta)).clamp(1, 999_999_999) as u32, u)),
        Field::WarningUnit => n.warn = n.warn.map(|(v, u)| (v, step_unit(u, delta).unwrap_or(u))),
    }
    if !(0..=9999).contains(&n.date.0) {
        return Err(OpError::BadDate);
    }
    Ok(n)
}

/// Splices that turn `t` into `n`: only the parts whose text differs, each on its own.
fn splices_for(doc: &Document, t: &Timestamp, n: &New) -> Vec<Splice> {
    let text = &doc.text;
    let mut out = Vec::new();
    let mut put = |r: Range<usize>, s: String| {
        if text[r.clone()] != s {
            out.push(Splice { from: r.start, to: r.end, insert: s });
        }
    };
    let date_changed = n.date != t.date;
    if date_changed {
        put(t.field(Field::Year).unwrap(), format!("{:04}", n.date.0));
        put(t.field(Field::Month).unwrap(), format!("{:02}", n.date.1));
        let day = t.field(Field::Day).unwrap();
        put(day.clone(), format!("{:02}", n.date.2));
        let name = DAYS[weekday(n.date.0, n.date.1, n.date.2) as usize];
        match t.field(Field::Weekday) {
            Some(w) => put(w, name.to_string()),
            None => out.push(Splice { from: day.end, to: day.end, insert: format!(" {name}") }),
        }
    }
    let mut put = |r: Range<usize>, s: String| {
        if text[r.clone()] != s {
            out.push(Splice { from: r.start, to: r.end, insert: s });
        }
    };
    for (new, hf, mf) in [(n.time, Field::Hour, Field::Minute), (n.end, Field::EndHour, Field::EndMinute)] {
        if let (Some((h, m)), Some(hr), Some(mr)) = (new, t.field(hf), t.field(mf)) {
            put(hr, format!("{h:02}"));
            put(mr, format!("{m:02}"));
        }
    }
    if let (Some((v, u)), Some(vr), Some(ur)) = (n.rep, t.field(Field::RepeaterValue), t.field(Field::RepeaterUnit)) {
        put(vr, v.to_string());
        put(ur, u.to_string());
    }
    if let (Some((v, u)), Some(vr), Some(ur)) = (n.warn, t.field(Field::WarningValue), t.field(Field::WarningUnit)) {
        put(vr, v.to_string());
        put(ur, u.to_string());
    }
    out
}

/// Toggle `<>` and `[]` on one timestamp.
fn toggle(t: &Timestamp) -> Vec<Splice> {
    let (o, c) = if t.active { ("[", "]") } else { ("<", ">") };
    vec![
        Splice { from: t.range.start, to: t.range.start + 1, insert: o.to_string() },
        Splice { from: t.range.end - 1, to: t.range.end, insert: c.to_string() },
    ]
}

fn no_change(offset: usize) -> OpResult {
    OpResult { splices: Vec::new(), caret: offset }
}

/// Shift-up/down: change the field under the caret by `delta` steps. The brackets toggle active
/// and inactive; just after the closing bracket nothing happens. The caret stays on the field
/// (on its last character when it was on the separator after it).
pub fn change_field(doc: &Document, offset: usize, delta: i32) -> Result<OpResult, OpError> {
    let offset = norm_offset(doc, offset);
    let t = timestamp_at(doc, offset).ok_or(OpError::NotOnTimestamp)?;
    match locate(&t, offset).ok_or(OpError::NotOnTimestamp)? {
        Where::After => Ok(no_change(offset)),
        Where::Bracket => Ok(OpResult { splices: toggle(&t), caret: offset }),
        Where::Field(f, old) => {
            let n = compute(&t, f, delta)?;
            let splices = splices_for(doc, &t, &n);
            let new_len = splices.iter().find(|s| s.from == old.start && s.to == old.end).map_or(old.len(), |s| s.insert.len());
            let start = crate::ops::map_offset(&splices, old.start);
            Ok(OpResult { caret: start + (offset - old.start).min(new_len.saturating_sub(1)), splices })
        }
    }
}

/// Shift-left/right: change the day, whatever field the caret is on (`org-timestamp-up-day`).
pub fn shift_day(doc: &Document, offset: usize, delta: i32) -> Result<OpResult, OpError> {
    let offset = norm_offset(doc, offset);
    let t = timestamp_at(doc, offset).ok_or(OpError::NotOnTimestamp)?;
    locate(&t, offset).ok_or(OpError::NotOnTimestamp)?;
    let n = compute(&t, Field::Day, delta)?;
    let splices = splices_for(doc, &t, &n);
    // Replacements keep their length; an inserted weekday name pushes the caret when it is before it.
    let shift: isize = splices.iter().filter(|s| s.to <= offset).map(|s| s.insert.len() as isize - (s.to - s.from) as isize).sum();
    let mut caret = (offset as isize + shift) as usize;
    // A caret inside a replaced range never leaves the replacement: clamp to its end, on a char boundary.
    let mut new_start: isize = 0;
    for s in &splices {
        let start = (s.from as isize + new_start) as usize;
        if s.from < offset && offset < s.to {
            let end = start + s.insert.len();
            caret = caret.min(end);
            while caret > start && !s.insert.is_char_boundary(caret - start) {
                caret -= 1;
            }
        }
        new_start += s.insert.len() as isize - (s.to - s.from) as isize;
    }
    Ok(OpResult { splices, caret })
}

// ---- Plan 7: typed dates, intervals, planning lines ----

/// A civil date; the weekday is computed, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    fn from_char(c: char) -> Option<Unit> {
        Some(match c {
            'h' => Unit::Hour,
            'd' => Unit::Day,
            'w' => Unit::Week,
            'm' => Unit::Month,
            'y' => Unit::Year,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    pub n: u32,
    pub unit: Unit,
}

impl Interval {
    /// `3d`, `1w`: digits then one unit letter, nothing else.
    fn parse(t: &str) -> Option<Interval> {
        let c = t.chars().last()?;
        let n = t[..t.len() - c.len_utf8()].parse().ok()?;
        Some(Interval { n, unit: Unit::from_char(c)? })
    }
}

/// `+` (cumulate), `++` (catch up), `.+` (restart).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatKind {
    Cumulate,
    CatchUp,
    Restart,
}

/// `+1d/2d`: `upto` is the habit's upper bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeater {
    pub kind: RepeatKind,
    pub every: Interval,
    pub upto: Option<Interval>,
}

/// `-3d` (`first_only` false) or `--3d` (`first_only` true).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Warning {
    pub first_only: bool,
    pub by: Interval,
}

impl Date {
    /// 0 = Monday ... 6 = Sunday, as [`weekday`].
    pub fn weekday(&self) -> u8 {
        weekday(self.year, self.month, self.day)
    }
    fn days(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }
    pub fn add_days(&self, n: i64) -> Date {
        let (year, month, day) = civil_from_days(self.days() + n);
        Date { year, month, day }
    }
    /// `o - self` in days.
    pub fn days_between(&self, o: &Date) -> i64 {
        o.days() - self.days()
    }
    /// Months and years clamp to the target month's last day; an hour interval counts whole days.
    pub fn add(&self, i: Interval) -> Date {
        let n = i64::from(i.n);
        let months = match i.unit {
            Unit::Hour => return self.add_days(n / 24),
            Unit::Day => return self.add_days(n),
            Unit::Week => return self.add_days(7 * n),
            Unit::Month => n,
            Unit::Year => 12 * n,
        };
        let total = i64::from(self.year) * 12 + i64::from(self.month) - 1 + months;
        let (year, month) = (total.div_euclid(12) as i32, total.rem_euclid(12) as u8 + 1);
        Date { year, month, day: self.day.min(days_in_month(year, month)) }
    }
}

fn date_of(d: (i32, u8, u8)) -> Date {
    Date { year: d.0, month: d.1, day: d.2 }
}

impl Timestamp {
    /// The date as a [`Date`].
    pub fn ymd(&self) -> Date {
        date_of(self.date)
    }
}

/// Planning keywords (`SCHEDULED:`, `DEADLINE:`, `CLOSED:`) and their stamps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Planning {
    pub scheduled: Option<Timestamp>,
    pub deadline: Option<Timestamp>,
    pub closed: Option<Timestamp>,
}

/// One timestamp whose opening bracket is the first byte of `s`; `at` is added to every offset.
/// A `<a>--<b>` pair is one timestamp with `end_date` set. `None` for a malformed stamp or an
/// impossible date (month 13, day 40, 02-30).
pub fn parse_timestamp(s: &str, at: usize) -> Option<Timestamp> {
    let mut t = Timestamp::parse_at(s, 0)?;
    let d = t.ymd();
    if d.day > days_in_month(d.year, d.month) {
        return None;
    }
    let open = s.as_bytes()[0];
    if s[t.range.end..].starts_with("--") && s.as_bytes().get(t.range.end + 2) == Some(&open) {
        if let Some(e) = Timestamp::parse_at(s, t.range.end + 2) {
            let ed = e.ymd();
            if ed.day <= days_in_month(ed.year, ed.month) {
                t.end_date = Some(ed);
                t.range.end = e.range.end;
            }
        }
    }
    shift_ranges(&mut t, at);
    Some(t)
}

fn shift_ranges(t: &mut Timestamp, at: usize) {
    let sh = |r: &Range<usize>| r.start + at..r.end + at;
    t.range = sh(&t.range);
    if let Some(r) = &mut t.repeater {
        r.0 = sh(&r.0);
    }
    if let Some(w) = &mut t.warning {
        w.0 = sh(&w.0);
    }
    for f in &mut t.fields {
        f.1 = sh(&f.1);
    }
}

/// Every active timestamp in `text` (which starts at byte `from` of the document), in order.
/// Skipped: closed `src` and `example` blocks, and sexp diary entries. Drawers are read.
pub fn timestamps_in(text: &str, from: usize) -> Vec<Timestamp> {
    let mut out = Vec::new();
    let mut pos = 0;
    // Lines of closed src/example blocks, as byte ranges to skip.
    let mut skips: Vec<Range<usize>> = Vec::new();
    let mut open: Option<(usize, &str)> = None;
    while pos < text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1);
        let line = text[pos..end].trim();
        let lower = line.to_ascii_lowercase();
        match open {
            None => {
                for kind in ["src", "example"] {
                    let b = format!("#+begin_{kind}");
                    if lower == b || lower.starts_with(&format!("{b} ")) {
                        open = Some((pos, kind));
                    }
                }
            }
            Some((start, kind)) => {
                if lower == format!("#+end_{kind}") {
                    skips.push(start..end);
                    open = None;
                }
            }
        }
        pos = end;
    }
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if let Some(r) = skips.iter().find(|r| r.contains(&i)) {
            i = r.end;
            continue;
        }
        if b[i] == b'<' {
            if let Some(t) = parse_timestamp(&text[i..], from + i) {
                i = t.range.end - from;
                out.push(t);
                continue;
            }
        }
        i += 1;
    }
    out
}

/// The heading's planning line: each keyword's stamp. Absent line or keyword gives `None`.
pub fn planning_of(doc: &Document, idx: usize) -> Planning {
    let mut p = Planning::default();
    let Some(r) = doc.outline.headlines.get(idx).and_then(|h| h.planning.clone()) else { return p };
    let line = &doc.text[r.clone()];
    for (kw, slot) in [("SCHEDULED:", 0), ("DEADLINE:", 1), ("CLOSED:", 2)] {
        let mut from = 0;
        while let Some(i) = line[from..].find(kw) {
            let k = from + i;
            from = k + kw.len();
            if k > 0 && !line.as_bytes()[k - 1].is_ascii_whitespace() {
                continue;
            }
            let rest = &line[from..];
            let off = rest.len() - rest.trim_start_matches(' ').len();
            let at = from + off;
            if let Some(t) = line.get(at..).filter(|s| s.starts_with(['<', '[']))
                .and_then(|s| parse_timestamp(s, r.start + at))
            {
                match slot {
                    0 => p.scheduled = Some(t),
                    1 => p.deadline = Some(t),
                    _ => p.closed = Some(t),
                }
                break;
            }
        }
    }
    p
}
