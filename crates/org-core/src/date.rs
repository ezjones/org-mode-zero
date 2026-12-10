//! Typed dates (`org-read-date`) and inserting a timestamp (`org-time-stamp`).
//!
//! `parse_date` follows Org's `org-read-date-analyze` step by step (relative shifts, ISO weeks, short
//! ISO, dotted and American dates, am/pm and `14h30` times, time ranges) and then a small stand-in for
//! Emacs's `parse-time-string` (English month and weekday names, numbers, `hh:mm`, ISO dates).
//! Everything is hand-written over the answer string; nothing reads a clock: `now` is passed in.
use crate::document::Document;
use crate::ops::{OpResult, Splice, Stamp};
use crate::timestamp::{
    DAYS, Timestamp, civil_from_days, days_from_civil, norm_offset, timestamp_at, weekday,
};

/// What the date prompt answers. `time` and `end_time` are set only when the input gave a time;
/// `repeater` and `warning` are the raw texts (`+1w`, `-2d`) of the stamp being edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateAnswer {
    pub date: (i32, u8, u8),
    pub time: Option<(u8, u8)>,
    pub end_time: Option<(u8, u8)>,
    pub repeater: Option<String>,
    pub warning: Option<String>,
}

/// The input cannot be turned into a date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateError {
    Invalid(String),
}

impl DateError {
    /// Org's message text.
    pub fn message(&self) -> String {
        match self {
            DateError::Invalid(s) => format!("Invalid date: {s}"),
        }
    }
}

// ---- small matching helpers over bytes (every pattern here is ASCII) ----

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c >= 0x80
}
fn word_start(b: &[u8], i: usize) -> bool {
    i < b.len() && is_word(b[i]) && (i == 0 || !is_word(b[i - 1]))
}
fn word_end(b: &[u8], i: usize) -> bool {
    i > 0 && is_word(b[i - 1]) && (i >= b.len() || !is_word(b[i]))
}
fn blank(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
fn dig(b: &[u8], i: usize) -> bool {
    b.get(i).is_some_and(u8::is_ascii_digit)
}
fn at(b: &[u8], i: usize) -> u8 {
    b.get(i).copied().unwrap_or(0)
}
/// `[0-5][0-9]` at `i`.
fn mm_at(b: &[u8], i: usize) -> bool {
    matches!(at(b, i), b'0'..=b'5') && dig(b, i + 1)
}
/// Ends of `[0-<hi>]?[0-9]` at `i`, longest first.
fn num2_ends(b: &[u8], i: usize, hi: u8) -> Vec<usize> {
    let c = at(b, i);
    if (b'0'..=hi).contains(&c) && dig(b, i + 1) {
        vec![i + 2, i + 1]
    } else if c.is_ascii_digit() {
        vec![i + 1]
    } else {
        vec![]
    }
}
fn num(s: &[u8]) -> i64 {
    s.iter().fold(0i64, |n, &c| {
        n.saturating_mul(10).saturating_add(i64::from(c - b'0'))
    })
}
/// Bytes of the UTF-8 character that starts with `lead`.
fn char_len(lead: u8) -> usize {
    match lead {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}
fn ci_at(b: &[u8], i: usize, pat: &str) -> bool {
    b.len() >= i + pat.len() && b[i..i + pat.len()].eq_ignore_ascii_case(pat.as_bytes())
}
fn digits_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while dig(b, j) {
        j += 1;
    }
    j
}

/// Org's small-year rule (`org-small-year-to-year`): the next 30 years, else a past one.
fn small_year(y: i64, now_year: i64) -> i64 {
    if y >= 100 {
        return y;
    }
    let (century, offset) = (now_year / 100, y - now_year % 100);
    if offset > 30 {
        (century - 1) * 100 + y
    } else if offset > -70 {
        century * 100 + y
    } else {
        (century + 1) * 100 + y
    }
}

const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const WEEKDAYS_LONG: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const MONTHS_LONG: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

fn weekday_of(word: &str) -> Option<i64> {
    let w = word.to_ascii_lowercase();
    (0..7)
        .find(|&i| WEEKDAYS[i] == w || WEEKDAYS_LONG[i] == w)
        .map(|i| i as i64)
}
fn month_of(word: &str) -> Option<i64> {
    let w = word.to_ascii_lowercase();
    (0..12)
        .find(|&i| MONTHS[i] == w || MONTHS_LONG[i] == w)
        .map(|i| i as i64 + 1)
}

// ---- the stand-in for `parse-time-string` ----

#[derive(Default)]
struct Tl {
    sec: Option<i64>,
    min: Option<i64>,
    hour: Option<i64>,
    day: Option<i64>,
    month: Option<i64>,
    year: Option<i64>,
    /// 0 = Sunday.
    wday: Option<i64>,
}

fn parse_time_string(ans: &str) -> Tl {
    let mut tl = Tl::default();
    let b = ans.as_bytes();
    if let Some(tl) = iso_datetime(ans) {
        return tl;
    }
    if b.len() == 8 && b.iter().all(u8::is_ascii_digit) {
        tl.year = Some(num(&b[..4]));
        tl.month = Some(num(&b[4..6]));
        tl.day = Some(num(&b[6..]));
        return tl;
    }
    let tokens: Vec<&str> = ans
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, ':' | '+' | '-')))
        .filter(|t| !t.is_empty())
        .collect();
    for t in &tokens {
        let s = t.as_bytes();
        let iso_date = s.len() >= 10
            && s[..4].iter().all(u8::is_ascii_digit)
            && s[4] == b'-'
            && s[5..7].iter().all(u8::is_ascii_digit)
            && s[7] == b'-'
            && s[8..10].iter().all(u8::is_ascii_digit);
        if iso_date {
            // An ISO date counts only while no year is known yet.
            if s.len() == 10 && tl.year.is_none() {
                tl.year = Some(num(&s[..4]));
                tl.month = Some(num(&s[5..7]));
                tl.day = Some(num(&s[8..10]));
            }
            continue;
        }
        if s.iter().any(|c| matches!(c, b':' | b'+' | b'-')) {
            if tl.hour.is_none()
                && let Some((h, m, sec)) = clock_token(s)
            {
                tl.hour = Some(h);
                tl.min = Some(m);
                tl.sec = Some(sec);
            }
        } else if s.iter().all(u8::is_ascii_digit) {
            let v = num(s);
            if tl.day.is_none() && (1..=31).contains(&v) {
                tl.day = Some(v);
            } else if tl.year.is_none() {
                tl.year = Some(if v < 50 {
                    2000 + v
                } else if v < 100 {
                    1900 + v
                } else {
                    v
                });
            }
        } else if s.iter().all(u8::is_ascii_alphabetic) {
            if tl.wday.is_none() {
                tl.wday = weekday_of(t);
                if tl.wday.is_some() {
                    continue;
                }
            }
            if tl.month.is_none() {
                tl.month = month_of(t);
            }
        }
    }
    tl
}

/// A whole token `h:mm` or `h:mm:ss` (any digits; the minutes need two): (hour, minute, second).
fn clock_token(s: &[u8]) -> Option<(i64, i64, i64)> {
    let h = digits_end(s, 0);
    (h > 0 && at(s, h) == b':' && mm_pair(s, h + 1)).then_some(())?;
    let mut end = h + 3;
    let mut sec = 0;
    if at(s, end) == b':' && mm_pair(s, end + 1) {
        sec = num(&s[end + 1..end + 3]);
        end += 3;
    }
    (end == s.len()).then(|| (num(&s[..h]), num(&s[h + 1..h + 3]), sec))
}

/// The whole answer is an ISO 8601 date and time, `2026-12-01T10:00[:00]` (a hand-written look at the
/// start of `parse-time-string`): leading blanks are fine, a trailing blank is not.
fn iso_datetime(ans: &str) -> Option<Tl> {
    let b = ans.trim_start_matches([' ', '\t', '\n']).as_bytes();
    let ok = b.len() >= 13
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && mm_pair(b, 5)
        && b[7] == b'-'
        && mm_pair(b, 8)
        && matches!(b[10], b'T' | b't')
        && mm_pair(b, 11);
    if !ok {
        return None;
    }
    let (mut min, mut sec, mut end) = (0, 0, 13);
    if at(b, end) == b':' && mm_pair(b, end + 1) {
        min = num(&b[end + 1..end + 3]);
        end += 3;
        if at(b, end) == b':' && mm_pair(b, end + 1) {
            sec = num(&b[end + 1..end + 3]);
            end += 3;
        }
    }
    if b[end..].iter().any(|c| c.is_ascii_whitespace()) {
        return None;
    }
    Some(Tl {
        sec: Some(sec),
        min: Some(min),
        hour: Some(num(&b[11..13])),
        day: Some(num(&b[8..10])),
        month: Some(num(&b[5..7])),
        year: Some(num(&b[..4])),
        wday: None,
    })
}

/// `[0-9][0-9]` at `i`.
fn mm_pair(b: &[u8], i: usize) -> bool {
    dig(b, i) && dig(b, i + 1)
}

// ---- org-read-date-analyze ----

/// A relative shift: the end of the match, the count, the unit text and whether it is `++`/`--`.
struct Rel {
    end: usize,
    n: i64,
    what: String,
    rel: bool,
    /// Set when the unit is a weekday name: its number, 0 = Sunday.
    wday: Option<i64>,
    dir: u8,
}

fn relative(ans: &str) -> Option<Rel> {
    let b = ans.as_bytes();
    let mut i = 0;
    while blank(at(b, i)) {
        i += 1;
    }
    let s0 = i;
    while i - s0 < 2 && matches!(at(b, i), b'+' | b'-') {
        i += 1;
    }
    let sign = &b[s0..i];
    let d_end = digits_end(b, i);
    let n_text = &b[i..d_end];
    let mut j = d_end;
    let boundary = |k: usize| k >= b.len() || blank(b[k]);
    let mut unit: Option<(usize, bool)> = None; // (end, is weekday)
    if matches!(
        at(b, j).to_ascii_lowercase(),
        b'h' | b'd' | b'w' | b'm' | b'y'
    ) && boundary(j + 1)
    {
        unit = Some((j + 1, false));
    } else {
        for name in WEEKDAYS_LONG.iter().chain(WEEKDAYS.iter()) {
            if ci_at(b, j, name) && boundary(j + name.len()) {
                unit = Some((j + name.len(), true));
                break;
            }
        }
    }
    let (what, wday) = match unit {
        Some((end, false)) => {
            let w = ans[j..end].to_string();
            j = end;
            (w, None)
        }
        Some((end, true)) => {
            let w = ans[j..end].to_string();
            j = end;
            let wd = weekday_of(&w);
            (w, wd)
        }
        None => {
            if !boundary(j) {
                return None;
            }
            ("d".to_string(), None)
        }
    };
    if sign.is_empty() && wday.is_none() {
        return None;
    }
    let end = if j < b.len() { j + 1 } else { j };
    let n = if n_text.is_empty() { 1 } else { num(n_text) };
    Some(Rel {
        end,
        n,
        what,
        rel: sign.len() == 2,
        wday,
        dir: sign.last().copied().unwrap_or(b'+'),
    })
}

/// `\<(?:([0-9]+)-)?[wW]([0-9]{1,2})(?:-([0-6]))?([ \t]|$)`: (start, end, year, week, day).
type IsoWeek = (usize, usize, Option<i64>, i64, Option<i64>);

fn iso_week(ans: &str) -> Option<IsoWeek> {
    let b = ans.as_bytes();
    for i in 0..b.len() {
        if !word_start(b, i) {
            continue;
        }
        let mut starts: Vec<(usize, Option<i64>)> = Vec::new();
        let de = digits_end(b, i);
        for e in (i + 1..=de).rev() {
            if at(b, e) == b'-' {
                starts.push((e + 1, Some(num(&b[i..e]))));
            }
        }
        starts.push((i, None));
        for (w, year) in starts {
            if !matches!(at(b, w), b'w' | b'W') {
                continue;
            }
            let wd = digits_end(b, w + 1).min(w + 3);
            for we in (w + 2..=wd).rev() {
                let week = num(&b[w + 1..we]);
                for dayopt in [true, false] {
                    let (end, day) = if dayopt {
                        if at(b, we) == b'-' && matches!(at(b, we + 1), b'0'..=b'6') {
                            (we + 2, Some(i64::from(b[we + 1] - b'0')))
                        } else {
                            continue;
                        }
                    } else {
                        (we, None)
                    };
                    if end >= b.len() {
                        return Some((i, end, year, week, day));
                    }
                    if blank(b[end]) {
                        return Some((i, end + 1, year, week, day));
                    }
                }
            }
        }
    }
    None
}

/// Replace the byte range of `s`.
fn splice_str(s: &str, from: usize, to: usize, with: &str) -> String {
    format!("{}{}{}", &s[..from], with, &s[to..])
}

/// `^ *(([0-9]+)-)?([0-1]?[0-9])-([0-3]?[0-9])([^-0-9]|$)`: (end incl. group 5, year text, month, day, group 5 text).
fn short_iso(b: &[u8]) -> Option<(usize, Option<i64>, i64, i64, usize, usize)> {
    let mut s = 0;
    while at(b, s) == b' ' {
        s += 1;
    }
    let de = digits_end(b, s);
    let mut tries: Vec<(usize, Option<i64>)> = Vec::new();
    for e in (s + 1..=de).rev() {
        if at(b, e) == b'-' {
            tries.push((e + 1, Some(num(&b[s..e]))));
        }
    }
    tries.push((s, None));
    for (m, year) in tries {
        for me in num2_ends(b, m, b'1') {
            if at(b, me) != b'-' {
                continue;
            }
            for de2 in num2_ends(b, me + 1, b'3') {
                let ok = de2 >= b.len() || !(b[de2] == b'-' || b[de2].is_ascii_digit());
                if ok {
                    let g5 = if de2 < b.len() {
                        (de2, de2 + char_len(b[de2]))
                    } else {
                        (de2, de2)
                    };
                    return Some((g5.1, year, num(&b[m..me]), num(&b[me + 1..de2]), g5.0, g5.1));
                }
            }
        }
    }
    None
}

/// `^ *(3[01]|0?[1-9]|[12][0-9])\. ?(0?[1-9]|1[012])\.( ?[1-9][0-9]{3})?`: (end, day, month, year).
fn dotted(b: &[u8]) -> Option<(usize, i64, i64, Option<i64>)> {
    let mut s = 0;
    while at(b, s) == b' ' {
        s += 1;
    }
    let mut day_ends = Vec::new();
    if at(b, s) == b'3' && matches!(at(b, s + 1), b'0' | b'1') {
        day_ends.push(s + 2);
    }
    if at(b, s) == b'0' && matches!(at(b, s + 1), b'1'..=b'9') {
        day_ends.push(s + 2);
    }
    if matches!(at(b, s), b'1'..=b'9') {
        day_ends.push(s + 1);
    }
    if matches!(at(b, s), b'1' | b'2') && dig(b, s + 1) {
        day_ends.push(s + 2);
    }
    for de in day_ends {
        if at(b, de) != b'.' {
            continue;
        }
        let mut m = de + 1;
        if at(b, m) == b' ' {
            m += 1;
        }
        let mut month_ends = Vec::new();
        if at(b, m) == b'0' && matches!(at(b, m + 1), b'1'..=b'9') {
            month_ends.push(m + 2);
        }
        if matches!(at(b, m), b'1'..=b'9') {
            month_ends.push(m + 1);
        }
        if at(b, m) == b'1' && matches!(at(b, m + 1), b'0'..=b'2') {
            month_ends.push(m + 2);
        }
        for me in month_ends {
            if at(b, me) != b'.' {
                continue;
            }
            let mut y = me + 1;
            if at(b, y) == b' ' {
                y += 1;
            }
            if matches!(at(b, y), b'1'..=b'9') && dig(b, y + 1) && dig(b, y + 2) && dig(b, y + 3) {
                return Some((
                    y + 4,
                    num(&b[s..de]),
                    num(&b[m..me]),
                    Some(num(&b[y..y + 4])),
                ));
            }
            return Some((me + 1, num(&b[s..de]), num(&b[m..me]), None));
        }
    }
    None
}

/// `^ *(0?[1-9]|1[012])/(0?[1-9]|[12][0-9]|3[01])(/([0-9]+))?([^/0-9]|$)`: (end, month, day, year, g5 range).
#[allow(clippy::type_complexity)]
fn american(b: &[u8]) -> Option<(i64, i64, Option<i64>, usize, usize)> {
    let mut s = 0;
    while at(b, s) == b' ' {
        s += 1;
    }
    let mut mends = Vec::new();
    if at(b, s) == b'0' && matches!(at(b, s + 1), b'1'..=b'9') {
        mends.push(s + 2);
    }
    if matches!(at(b, s), b'1'..=b'9') {
        mends.push(s + 1);
    }
    if at(b, s) == b'1' && matches!(at(b, s + 1), b'0'..=b'2') {
        mends.push(s + 2);
    }
    for me in mends {
        if at(b, me) != b'/' {
            continue;
        }
        let d = me + 1;
        let mut dends = Vec::new();
        if at(b, d) == b'0' && matches!(at(b, d + 1), b'1'..=b'9') {
            dends.push(d + 2);
        }
        if matches!(at(b, d), b'1'..=b'9') {
            dends.push(d + 1);
        }
        if matches!(at(b, d), b'1' | b'2') && dig(b, d + 1) {
            dends.push(d + 2);
        }
        if at(b, d) == b'3' && matches!(at(b, d + 1), b'0' | b'1') {
            dends.push(d + 2);
        }
        for de in dends {
            let mut opts: Vec<(usize, Option<i64>)> = Vec::new();
            if at(b, de) == b'/' && dig(b, de + 1) {
                let ye = digits_end(b, de + 1);
                for e in (de + 2..=ye).rev() {
                    opts.push((e, Some(num(&b[de + 1..e]))));
                }
                opts.push((de + 2, Some(num(&b[de + 1..de + 2])))); // unreachable duplicate guard
            }
            opts.push((de, None));
            for (end, year) in opts {
                if end >= b.len() {
                    return Some((num(&b[s..me]), num(&b[d..de]), year, end, end));
                }
                if !(b[end] == b'/' || b[end].is_ascii_digit()) {
                    return Some((num(&b[s..me]), num(&b[d..de]), year, end, end + char_len(b[end])));
                }
            }
        }
    }
    None
}

/// `(\`|[^+])[012]?[0-9]:[0-9][0-9]([ \t\n]|$)`: is there a plain `hh:mm`?
fn has_hhmm(b: &[u8]) -> bool {
    (0..b.len()).any(|p| {
        (p == 0 || b[p - 1] != b'+')
            && num2_ends(b, p, b'2').into_iter().any(|e| {
                at(b, e) == b':'
                    && mm_pair(b, e + 1)
                    && (e + 3 >= b.len() || matches!(b[e + 3], b' ' | b'\t' | b'\n'))
            })
    })
}

/// `([012]?[0-9])(:([0-5][0-9]))?(am|pm)\>`: (start, end, hour, minute, pm).
fn ampm(b: &[u8]) -> Option<(usize, usize, i64, i64, bool)> {
    for i in 0..b.len() {
        for he in num2_ends(b, i, b'2') {
            let mut opts = Vec::new();
            if at(b, he) == b':' && mm_at(b, he + 1) {
                opts.push((he + 3, num(&b[he + 1..he + 3])));
            }
            opts.push((he, 0));
            for (p, m) in opts {
                if (ci_at(b, p, "am") || ci_at(b, p, "pm")) && word_end(b, p + 2) {
                    return Some((
                        i,
                        p + 2,
                        num(&b[i..he]),
                        m,
                        b[p].eq_ignore_ascii_case(&b'p'),
                    ));
                }
            }
        }
    }
    None
}

/// `(?:([012]?[0-9])?h([0-5][0-9]))|(?:([012]?[0-9])h([0-5][0-9])?)\>`: (start, end, hour, minute).
fn hh_h_mm(b: &[u8]) -> Option<(usize, usize, i64, i64)> {
    for i in 0..b.len() {
        // First alternative: optional hour, `h`, two minute digits.
        let mut starts: Vec<(usize, i64)> = num2_ends(b, i, b'2')
            .into_iter()
            .map(|e| (e, num(&b[i..e])))
            .collect();
        starts.push((i, 0));
        for (h, hour) in &starts {
            if at(b, *h).eq_ignore_ascii_case(&b'h') && mm_at(b, h + 1) {
                return Some((i, h + 3, *hour, num(&b[h + 1..h + 3])));
            }
        }
        // Second alternative: hour, `h`, optional minutes, then a word end.
        for (h, hour) in starts.iter().filter(|(h, _)| *h > i) {
            if at(b, *h).eq_ignore_ascii_case(&b'h') {
                if mm_at(b, h + 1) && word_end(b, h + 3) {
                    return Some((i, h + 3, *hour, num(&b[h + 1..h + 3])));
                }
                if word_end(b, h + 1) {
                    return Some((i, h + 1, *hour, 0));
                }
            }
        }
    }
    None
}

/// `([012]?[0-9]):([0-6][0-9])\+([012]?[0-9])(:([0-5][0-9]))?`: (start, end, h, m, h2add, m2add).
fn duration(b: &[u8]) -> Option<(usize, usize, i64, i64, i64, i64)> {
    for i in 0..b.len() {
        for he in num2_ends(b, i, b'2') {
            if at(b, he) == b':'
                && matches!(at(b, he + 1), b'0'..=b'6')
                && dig(b, he + 2)
                && at(b, he + 3) == b'+'
                && let Some(h2e) = num2_ends(b, he + 4, b'2').into_iter().next()
            {
                {
                    let (end, m2) = if at(b, h2e) == b':' && mm_at(b, h2e + 1) {
                        (h2e + 3, num(&b[h2e + 1..h2e + 3]))
                    } else {
                        (h2e, 0)
                    };
                    return Some((
                        i,
                        end,
                        num(&b[i..he]),
                        num(&b[he + 1..he + 3]),
                        num(&b[he + 4..h2e]),
                        m2,
                    ));
                }
            }
        }
    }
    None
}

/// One `org-plain-time-of-day-regexp` time at `i`: (end, hour, minute, pm, text range).
fn plain_time(b: &[u8], i: usize) -> Option<(usize, i64, i64, Option<bool>)> {
    if !word_start(b, i) {
        return None;
    }
    for he in num2_ends(b, i, b'2') {
        let hour = num(&b[i..he]);
        if at(b, he) == b':' && mm_at(b, he + 1) {
            let m = num(&b[he + 1..he + 3]);
            let p = he + 3;
            if (ci_at(b, p, "am") || ci_at(b, p, "pm")) && word_end(b, p + 2) {
                return Some((p + 2, hour, m, Some(b[p].eq_ignore_ascii_case(&b'p'))));
            }
            if word_end(b, p) {
                return Some((p, hour, m, None));
            }
        }
        if (ci_at(b, he, "am") || ci_at(b, he, "pm")) && word_end(b, he + 2) {
            return Some((he + 2, hour, 0, Some(b[he].eq_ignore_ascii_case(&b'p'))));
        }
    }
    None
}

fn to_24h(h: i64, pm: Option<bool>) -> i64 {
    match pm {
        Some(false) if h == 12 => 0,
        Some(true) if h < 12 => h + 12,
        _ => h,
    }
}

/// The time range in `ans`: the first time and, when it is followed by `-` and a second one, that end time.
/// Returns the end time and the answer without the `-end` part.
fn time_range(ans: &str) -> Option<((i64, i64), String)> {
    let b = ans.as_bytes();
    for i in 0..b.len() {
        if let Some((e1, ..)) = plain_time(b, i) {
            if at(b, e1) == b'-' {
                let s2 = if at(b, e1 + 1) == b'-' {
                    e1 + 2
                } else {
                    e1 + 1
                };
                if let Some((e2, h, m, pm)) = plain_time(b, s2) {
                    return Some(((to_24h(h, pm), m), splice_str(ans, e1, e2, "")));
                }
            }
            return None;
        }
    }
    None
}

/// Days since 1970-01-01 of a possibly overflowing `year-month-day`.
fn encode_days(year: i64, month: i64, day: i64) -> Option<i64> {
    let total = year.checked_mul(12)?.checked_add(month - 1)?;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    let y = i32::try_from(y).ok().filter(|y| y.abs() < 1_000_000)?;
    days_from_civil(y, m as u8, 1).checked_add(day.checked_sub(1)?)
}

/// Read what a user typed at the date prompt, like `org-read-date` (English names only).
/// `now` is the clock; `default` is the stamp being edited, whose date and time fill what the input
/// leaves out (and whose repeater and warning the answer carries).
pub fn parse_date(
    input: &str,
    now: Stamp,
    default: Option<&Timestamp>,
) -> Result<DateAnswer, DateError> {
    let bad = || DateError::Invalid(input.to_string());
    let now_year = i64::from(now.year);
    let (def_date, def_h, def_m) = match default {
        Some(t) => (
            t.date,
            t.time.map_or(0, |x| i64::from(x.0)),
            t.time.map_or(0, |x| i64::from(x.1)),
        ),
        None => (
            (now.year, now.month, now.day),
            i64::from(now.hour),
            i64::from(now.minute),
        ),
    };
    let def_days = days_from_civil(def_date.0, def_date.1, def_date.2);
    let now_days = days_from_civil(now.year, now.month, now.day);
    let mut ans = input.to_string();
    let mut kill_year = false;
    let mut delta: Option<Rel> = None;
    let mut iso: Option<(Option<i64>, i64, Option<i64>)> = None;

    if ans.trim_matches(|c| c == ' ' || c == '\t') == "." {
        ans = "+0".to_string();
    }
    if let Some(r) = relative(&ans) {
        ans = splice_str(&ans, 0, r.end, "");
        delta = Some(r);
    }
    if let Some((s, e, year, week, day)) = iso_week(&ans) {
        iso = Some((year.map(|y| small_year(y, now_year)), week, day));
        ans = splice_str(&ans, s, e, "");
    }
    if let Some((end, year, month, day, g5s, g5e)) = short_iso(ans.as_bytes()) {
        let y = match year {
            Some(y) => small_year(y, now_year),
            None => {
                kill_year = true;
                now_year
            }
        };
        let g5 = ans[g5s..g5e].to_string();
        ans = splice_str(&ans, 0, end, &format!("{y:04}-{month:02}-{day:02}{g5}"));
    }
    if let Some((end, day, month, year)) = dotted(ans.as_bytes()) {
        let y = year.unwrap_or_else(|| {
            kill_year = true;
            now_year
        });
        ans = splice_str(&ans, 0, end, &format!("{y:04}-{month:02}-{day:02}"));
    }
    if let Some((month, day, year, end, g5e)) = american(ans.as_bytes()) {
        let y = match year {
            Some(y) => small_year(y, now_year),
            None => {
                kill_year = true;
                now_year
            }
        };
        let g5 = ans[end..g5e].to_string();
        ans = splice_str(&ans, 0, g5e, &format!("{y:04}-{month:02}-{day:02}{g5}"));
    }
    for _ in 0..2 {
        if !has_hhmm(ans.as_bytes())
            && let Some((s, e, h, m, pm)) = ampm(ans.as_bytes())
        {
            let h = to_24h(h, Some(pm));
            ans = splice_str(&ans, s, e, &format!("{h:02}:{m:02}"));
        }
    }
    for _ in 0..2 {
        if !has_hhmm(ans.as_bytes())
            && let Some((s, e, h, m)) = hh_h_mm(ans.as_bytes())
        {
            ans = splice_str(&ans, s, e, &format!("{h:02}:{m:02}"));
        }
    }
    if let Some((s, e, h, m, h2, m2)) = duration(ans.as_bytes()) {
        let (mut eh, mut em) = (h + h2, m + m2);
        if em >= 60 {
            eh += 1;
            em -= 60;
        }
        ans = splice_str(&ans, s, e, &format!("{h:02}:{m:02}-{eh:02}:{em:02}"));
    }
    let mut end_time = None;
    if let Some((end, rest)) = time_range(&ans) {
        end_time = Some(end);
        ans = rest;
    }

    // ---- the date from what is left ----
    let tl = parse_time_string(&ans);
    let (now_month, now_day) = (i64::from(now.month), i64::from(now.day));
    let mut futurep = false;
    let mut day = tl.day.unwrap_or(i64::from(def_date.2));
    let mut month = if let Some(m) = tl.month {
        m
    } else if tl.day.is_some() {
        futurep = true;
        if day < now_day {
            now_month + 1
        } else {
            now_month
        }
    } else {
        i64::from(def_date.1)
    };
    let mut year = if let Some(y) = tl.year.filter(|_| !kill_year) {
        y
    } else if futurep {
        if month > now_month || day >= now_day {
            now_year
        } else {
            now_year + 1
        }
    } else if tl.month.is_some() {
        if month > now_month {
            now_year
        } else if month < now_month || day < now_day {
            now_year + 1
        } else {
            now_year
        }
    } else {
        i64::from(def_date.0)
    };
    let mut hour = tl.hour.unwrap_or(def_h);
    let minute = tl.min.unwrap_or(def_m);
    let second = tl.sec.unwrap_or(0);
    let mut time_given = tl.hour.is_some();

    if let Some((iso_year, week, iso_day)) = iso {
        year = iso_year.unwrap_or(year);
        let d = iso_day.or(tl.wday).unwrap_or(1);
        let y = i32::try_from(year)
            .ok()
            .filter(|y| y.abs() < 1_000_000)
            .ok_or_else(bad)?;
        let monday = days_from_civil(y, 1, 4) - i64::from(weekday(y, 1, 4));
        let days = monday + 7 * (week - 1) + if d == 0 { 6 } else { d - 1 };
        let (cy, cm, cd) = civil_from_days(days);
        (year, month, day) = (i64::from(cy), i64::from(cm), i64::from(cd));
    } else if let Some(r) = &delta {
        if !r.rel {
            (year, month, day) = (now_year, now_month, now_day);
        }
        let (n, what) = match r.wday {
            Some(w1) => {
                let rel_days = if r.rel { def_days } else { now_days };
                let wd = (rel_days + 4).rem_euclid(7);
                let mut d = (7 + w1 - wd).rem_euclid(7);
                if d == 0 {
                    d = 7;
                }
                if r.dir == b'-' {
                    d -= 7;
                    if d == 0 {
                        d = -7;
                    }
                }
                if r.n > 1 {
                    d = (r.n - 1)
                        .checked_mul(if r.dir == b'-' { -7 } else { 7 })
                        .and_then(|x| d.checked_add(x))
                        .ok_or_else(bad)?;
                }
                (d, "d".to_string())
            }
            None => (if r.dir == b'-' { -r.n } else { r.n }, r.what.clone()),
        };
        if n.unsigned_abs() > 1_000_000_000_000 {
            return Err(bad());
        }
        match what.as_str() {
            "h" => {
                time_given = true;
                hour += n;
            }
            "d" => day += n,
            "w" => day += 7 * n,
            "m" => month += n,
            "y" => year += n,
            _ => {}
        }
    } else if let Some(w) = tl.wday.filter(|_| tl.day.is_none()) {
        let base = encode_days(year, month, day).ok_or_else(bad)?;
        let wd = (base + 4).rem_euclid(7);
        if w != wd {
            day += (w - wd + 7) % 7;
        }
    }
    if year < 100 {
        year += 2000;
    }
    year = year.clamp(1970, 2037);
    let days = encode_days(year, month, day).ok_or_else(bad)?;
    let total = hour
        .checked_mul(60)
        .and_then(|h| h.checked_add(minute))
        .and_then(|m| m.checked_add(second.div_euclid(60)))
        .ok_or_else(bad)?;
    let (y, m, d) = civil_from_days(days.checked_add(total.div_euclid(1440)).ok_or_else(bad)?);
    let tod = total.rem_euclid(1440);
    Ok(DateAnswer {
        date: (y, m, d),
        time: time_given.then_some(((tod / 60) as u8, (tod % 60) as u8)),
        end_time: end_time.and_then(|(h, m)| (h < 24 && m < 60).then_some((h as u8, m as u8))),
        repeater: default
            .and_then(|t| t.repeater.as_ref())
            .map(|r| repeater_text(r.1, r.2, r.3)),
        warning: default
            .and_then(|t| t.warning.as_ref())
            .map(|w| format!("-{}{}", w.1, w.2)),
    })
}

fn repeater_text(kind: char, v: u32, u: char) -> String {
    format!(
        "{}{v}{u}",
        match kind {
            'c' => "++",
            'r' => ".+",
            _ => "+",
        }
    )
}

/// The text of a new stamp for `ans`: `<2026-11-21 Sat 10:00-11:30 +1w>`.
pub(crate) fn stamp_text(ans: &DateAnswer, active: bool, keep: Option<&str>) -> String {
    let (o, c) = if active { ('<', '>') } else { ('[', ']') };
    let (y, m, d) = ans.date;
    let mut s = format!(
        "{o}{y:04}-{m:02}-{d:02} {}",
        DAYS[weekday(y, m, d) as usize]
    );
    if let Some((h, mi)) = ans.time {
        s += &format!(" {h:02}:{mi:02}");
        if let Some((h, mi)) = ans.end_time {
            s += &format!("-{h:02}:{mi:02}");
        }
    }
    match keep {
        Some(k) => {
            s.push(' ');
            s += k;
        }
        None => {
            for x in [&ans.repeater, &ans.warning].into_iter().flatten() {
                s.push(' ');
                s += x;
            }
        }
    }
    s.push(c);
    s
}

/// `org-time-stamp`: insert a timestamp for `ans` at `offset` (the selection is never touched). A stamp
/// under the caret is replaced instead, keeping its repeater and warning, and the caret ends before
/// the closing bracket then. `active` picks `<>` or `[]`. Adds no newline; the BOM stays first.
pub fn insert_timestamp(doc: &Document, offset: usize, ans: &DateAnswer, active: bool) -> OpResult {
    let mut at = norm_offset(doc, offset);
    let text = &doc.text;
    if at > 0 && text.as_bytes()[at - 1] == b'\r' && text.as_bytes().get(at) == Some(&b'\n') {
        at -= 1;
    }
    if let Some(t) = timestamp_at(doc, at) {
        let marks: Vec<_> = t
            .repeater
            .iter()
            .map(|r| &r.0)
            .chain(t.warning.iter().map(|w| &w.0))
            .collect();
        let keep = (!marks.is_empty()).then(|| {
            let from = marks.iter().map(|r| r.start).min().unwrap();
            let to = marks.iter().map(|r| r.end).max().unwrap();
            text[from..to].to_string()
        });
        let new = stamp_text(ans, active, keep.as_deref());
        let caret = t.range.start + new.len() - usize::from(keep.is_some());
        return OpResult {
            splices: vec![Splice {
                from: t.range.start,
                to: t.range.end,
                insert: new,
            }],
            caret,
        };
    }
    let new = stamp_text(ans, active, None);
    let caret = at + new.len();
    OpResult {
        splices: vec![Splice {
            from: at,
            to: at,
            insert: new,
        }],
        caret,
    }
}
