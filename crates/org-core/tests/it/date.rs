use org_core::*;

/// The fixed "now" of the goldens: 2026-11-21 Sat 10:00.
const NOW: Stamp = Stamp {
    year: 2026,
    month: 11,
    day: 21,
    weekday: 5,
    hour: 10,
    minute: 0,
};

fn d(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn hm(s: &str) -> (u8, u8) {
    (s[..2].parse().unwrap(), s[3..5].parse().unwrap())
}

/// Each row: (stamp being edited, input, date, time, end time), from Emacs 30.2 `org-read-date`
/// with the clock fixed at `NOW` and TZ=UTC (`org-read-date` with FROM-STRING).
/// Rows where our canonical `HH:MM` end time differs from Org's raw text are zero-padded here.
#[allow(clippy::type_complexity)]
const TABLE: &[(Option<&str>, &str, &str, Option<&str>, Option<&str>)] = &[
    (None, "9am-11am", "2026-11-21", Some("09:00"), Some("11:00")),
    (None, "9am", "2026-11-21", Some("09:00"), None),
    (None, "3pm", "2026-11-21", Some("15:00"), None),
    (None, "12am", "2026-11-21", Some("00:00"), None),
    (None, "12pm", "2026-11-21", Some("12:00"), None),
    (None, "9:30pm", "2026-11-21", Some("21:30"), None),
    (
        None,
        "10:00-9:30",
        "2026-11-21",
        Some("10:00"),
        Some("09:30"),
    ),
    (
        None,
        "10:00+1:30",
        "2026-11-21",
        Some("10:00"),
        Some("11:30"),
    ),
    (None, "10:00+2", "2026-11-21", Some("10:00"), Some("12:00")),
    (None, "14h30", "2026-11-21", Some("14:30"), None),
    (None, "14h", "2026-11-21", Some("14:00"), None),
    (None, "h30", "2026-11-21", Some("00:30"), None),
    (None, "5h", "2026-11-21", Some("05:00"), None),
    (None, "+3h", "2026-11-21", Some("13:00"), None),
    (None, "+3h 8:00", "2026-11-21", Some("11:00"), None),
    (None, "++3h", "2026-11-21", Some("13:00"), None),
    (None, "+25h", "2026-11-22", Some("11:00"), None),
    (None, "+1d 10am", "2026-11-22", Some("10:00"), None),
    (None, "w1", "2025-12-29", None, None),
    (None, "w47", "2026-11-16", None, None),
    (None, "2027-w3", "2027-01-18", None, None),
    (None, "2027-w3-2", "2027-01-19", None, None),
    (None, "w5-0", "2026-02-01", None, None),
    (None, "2026-w1-7", "2026-11-21", None, None),
    (None, "jan 31 +1m", "2027-01-31", None, None),
    (None, "+1m", "2026-12-21", None, None),
    (None, "-1m", "2026-10-21", None, None),
    (None, "+13m", "2027-12-21", None, None),
    (None, "+0", "2026-11-21", None, None),
    (None, "+0d", "2026-11-21", None, None),
    (None, ".", "2026-11-21", None, None),
    (None, " . ", "2026-11-21", None, None),
    (None, "12/25", "2026-12-25", None, None),
    (None, "12/25/27", "2027-12-25", None, None),
    (None, "12/25/2027", "2027-12-25", None, None),
    (None, "5/30/7", "2007-05-30", None, None),
    (None, "1/1", "2027-01-01", None, None),
    (None, "2027-1-1", "2027-01-01", None, None),
    (None, "1-1", "2027-01-01", None, None),
    (None, "2-30", "2027-03-02", None, None),
    (None, "12-31", "2026-12-31", None, None),
    (None, "13-1", "2027-01-01", None, None),
    (None, "1.1.", "2027-01-01", None, None),
    (None, "31.12.", "2026-12-31", None, None),
    (None, "31.12.2027", "2027-12-31", None, None),
    (None, "5. 5.", "2027-05-05", None, None),
    (None, "31.12. 10:00", "2026-12-31", Some("10:00"), None),
    (None, "1.5.2028", "2028-05-01", None, None),
    (None, "dec 5", "2026-12-05", None, None),
    (None, "dec 5 2025", "2025-12-05", None, None),
    (None, "jan 5", "2027-01-05", None, None),
    (None, "nov 21", "2026-11-21", None, None),
    (None, "nov 20", "2027-11-20", None, None),
    (None, "nov 22", "2026-11-22", None, None),
    (None, "5", "2026-12-05", None, None),
    (None, "21", "2026-11-21", None, None),
    (None, "20", "2026-12-20", None, None),
    (None, "22", "2026-11-22", None, None),
    (None, "31", "2026-12-01", None, None),
    (None, "1", "2026-12-01", None, None),
    (None, "32", "2032-11-21", None, None),
    (None, "0", "2000-11-21", None, None),
    (None, "99", "1999-11-21", None, None),
    (None, "2040", "2037-11-21", None, None),
    (None, "2027", "2027-11-21", None, None),
    (None, "1969", "1970-11-21", None, None),
    (None, "jan", "2027-01-21", None, None),
    (None, "nov", "2026-11-21", None, None),
    (None, "dec", "2026-12-21", None, None),
    (None, "sat", "2026-11-28", None, None),
    (None, "sun", "2026-11-22", None, None),
    (None, "mon", "2026-11-23", None, None),
    (None, "sat 21", "2026-11-28", None, None),
    (None, "fri 5", "2026-11-27", None, None),
    (None, "sun dec 6", "2026-11-22", None, None),
    (None, "mon 25", "2026-11-23", None, None),
    (None, "+2fri", "2026-12-04", None, None),
    (None, "+3 fri", "2026-11-24", None, None),
    (None, "-2fri", "2026-11-13", None, None),
    (None, "2+fri", "2026-11-21", None, None),
    (None, "++fri", "2026-11-27", None, None),
    (None, "++2fri", "2026-12-04", None, None),
    (None, "--fri", "2026-11-20", None, None),
    (None, "--2d", "2026-11-19", None, None),
    (None, "-+2d", "2026-11-23", None, None),
    (None, "+1w", "2026-11-28", None, None),
    (None, "+1W", "2026-11-21", None, None),
    (None, "+1D", "2026-11-21", None, None),
    (None, "+2sat", "2026-12-05", None, None),
    (None, "sat", "2026-11-28", None, None),
    (None, "+sat", "2026-11-28", None, None),
    (None, "-sat", "2026-11-14", None, None),
    (None, "++sat", "2026-11-28", None, None),
    (None, "tomorrow", "2026-11-21", None, None),
    (None, "today", "2026-11-21", None, None),
    (
        None,
        "2026-12-01 10:00-11:30",
        "2026-12-01",
        Some("10:00"),
        Some("11:30"),
    ),
    (None, "2026-12-01 10:00-", "2026-12-01", None, None),
    (None, "10:00 2026-12-01", "2026-12-01", Some("10:00"), None),
    (None, "10:61", "2026-11-21", Some("11:01"), None),
    (None, "25:00", "2026-11-22", Some("01:00"), None),
    (None, "24:00", "2026-11-22", Some("00:00"), None),
    (None, "0:00", "2026-11-21", Some("00:00"), None),
    (None, "23:59", "2026-11-21", Some("23:59"), None),
    (None, "7:05", "2026-11-21", Some("07:05"), None),
    (None, "7:5", "2026-11-21", None, None),
    (None, "10:00:30", "2026-11-21", Some("10:00"), None),
    (None, "dec 5 10:00 +3d", "2026-12-05", Some("10:00"), None),
    (None, "+3d dec 5", "2026-11-24", None, None),
    (Some("2026-12-25 Fri"), "", "2026-12-25", None, None),
    (Some("2026-12-25 Fri"), "+1d", "2026-11-22", None, None),
    (Some("2026-12-25 Fri"), "++1d", "2026-12-26", None, None),
    (Some("2026-12-25 Fri"), "++1w", "2027-01-01", None, None),
    (Some("2026-12-25 Fri"), "+1w", "2026-11-28", None, None),
    (Some("2026-12-25 Fri"), "fri", "2026-11-27", None, None),
    (Some("2026-12-25 Fri"), "++fri", "2027-01-01", None, None),
    (Some("2026-12-25 Fri"), "-fri", "2026-11-20", None, None),
    (Some("2026-12-25 Fri"), "--fri", "2026-12-18", None, None),
    (Some("2026-12-25 Fri"), "5", "2026-12-05", None, None),
    (Some("2026-12-25 Fri"), "3", "2026-12-03", None, None),
    (Some("2026-12-25 Fri"), "jan", "2027-01-25", None, None),
    (Some("2026-12-25 Fri"), "sat", "2026-11-28", None, None),
    (
        Some("2026-12-25 Fri"),
        "14:30",
        "2026-12-25",
        Some("14:30"),
        None,
    ),
    (
        Some("2026-12-25 Fri 08:15"),
        "+3h",
        "2026-11-21",
        Some("11:15"),
        None,
    ),
    (
        Some("2026-12-25 Fri 08:15"),
        "++3h",
        "2026-12-25",
        Some("11:15"),
        None,
    ),
    (
        Some("2026-12-25 Fri"),
        "++3h",
        "2026-12-25",
        Some("03:00"),
        None,
    ),
    (Some("2026-12-25 Fri 08:15"), "", "2026-12-25", None, None),
    (Some("2026-12-25 Fri"), "w1", "2025-12-29", None, None),
    (Some("2026-12-25 Fri"), "2027-w2", "2027-01-11", None, None),
    (Some("2026-12-25 Fri"), "++1m", "2027-01-25", None, None),
    (Some("2026-12-25 Fri"), "++1y", "2027-12-25", None, None),
    (None, "nov 2026-12-01", "2026-12-01", None, None),
    (None, "2026-12-01 nov", "2026-12-01", None, None),
    (None, "5 2026-12-01", "2026-12-01", None, None),
    (None, "mon 2026-12-01", "2026-11-23", None, None),
    (None, "dec 25 mon", "2026-12-25", None, None),
    (None, "fri 2026-12-04", "2026-11-27", None, None),
    (None, "tue 2026-12-04", "2026-11-24", None, None),
    (None, "sat 2026-12-05", "2026-11-28", None, None),
    (
        None,
        "2026-12-01 14:30-15:45",
        "2026-12-01",
        Some("14:30"),
        Some("15:45"),
    ),
    (
        None,
        "14:30-15:45",
        "2026-11-21",
        Some("14:30"),
        Some("15:45"),
    ),
    (None, "14:30-15", "2026-11-21", None, None),
    (
        None,
        "14:30+1:15",
        "2026-11-21",
        Some("14:30"),
        Some("15:45"),
    ),
    (None, "2:30pm", "2026-11-21", Some("14:30"), None),
    (
        None,
        "2:30pm-3:30pm",
        "2026-11-21",
        Some("14:30"),
        Some("15:30"),
    ),
    (
        None,
        "2:30pm-4pm",
        "2026-11-21",
        Some("14:30"),
        Some("16:00"),
    ),
    (None, "2pm-3:30", "2026-11-21", None, Some("03:30")),
    (None, "14:30pm", "2026-11-21", Some("14:30"), None),
    (None, "13pm", "2026-11-21", Some("13:00"), None),
    (None, "0am", "2026-11-21", Some("00:00"), None),
    (None, "12:30am", "2026-11-21", Some("00:30"), None),
    (None, "12:30pm", "2026-11-21", Some("12:30"), None),
    (None, "dec 5 3pm", "2026-12-05", Some("15:00"), None),
    (None, "3pm dec 5", "2026-12-05", Some("15:00"), None),
    (None, "3pm tomorrow", "2026-11-21", Some("15:00"), None),
    (None, "+1w 3pm", "2026-11-28", Some("15:00"), None),
    (None, "sun 3pm", "2026-11-22", Some("15:00"), None),
    (None, "thu", "2026-11-26", None, None),
    (None, "thursday", "2026-11-26", None, None),
    (None, "Thursday", "2026-11-26", None, None),
    (None, "THU", "2026-11-26", None, None),
    (None, "friday", "2026-11-27", None, None),
    (None, "wed", "2026-11-25", None, None),
    (None, "january 5", "2027-01-05", None, None),
    (None, "january", "2027-01-21", None, None),
    (None, "march 3 2028", "2028-03-03", None, None),
    (None, "Mar 3 2028", "2028-03-03", None, None),
    (None, "mar 3 27", "2027-03-03", None, None),
    (None, "mar 3 '27", "2027-03-03", None, None),
    (None, "mar 3, 2027", "2027-03-03", None, None),
    (None, "3 mar 2027", "2027-03-03", None, None),
    (None, "3 mar", "2027-03-03", None, None),
    (None, "2027 mar 3", "2027-03-03", None, None),
    (None, "3/4", "2027-03-04", None, None),
    (None, "3/4/5", "2005-03-04", None, None),
    (None, "13/4", "2004-12-13", None, None),
    (None, "3/32", "2032-12-03", None, None),
    (None, "3/31", "2027-03-31", None, None),
    (None, "0/5", "2000-12-05", None, None),
    (None, "12/31/99", "1999-12-31", None, None),
    (None, "1/2/3/4", "2002-12-01", None, None),
    (None, "31.12", "2012-12-01", None, None),
    (None, "31. 12.", "2026-12-31", None, None),
    (None, "31.12.99", "2026-11-21", None, None),
    (None, "31.12.2099", "2037-12-31", None, None),
    (None, "1.13.", "2013-12-01", None, None),
    (None, "0.5.", "2000-12-05", None, None),
    (None, "32.1.", "2032-12-01", None, None),
    (None, "29.2.", "2027-03-01", None, None),
    (None, "29.2.2028", "2028-02-29", None, None),
    (None, "29.2.2027", "2027-03-01", None, None),
    (None, "2028-02-29", "2028-02-29", None, None),
    (None, "2027-02-29", "2027-03-01", None, None),
    (None, "2027-02-30", "2027-03-02", None, None),
    (None, "2027-02-31", "2027-03-03", None, None),
    (None, "2027-04-31", "2027-05-01", None, None),
    (None, "2027-13-01", "2028-01-01", None, None),
    (None, "2027-00-10", "2026-12-10", None, None),
    (None, "2027-12-00", "2027-11-30", None, None),
    (None, "2027-00-00", "2026-11-30", None, None),
    (None, "2037-12-31", "2037-12-31", None, None),
    (None, "2038-01-01", "2037-01-01", None, None),
    (None, "1970-01-01", "1970-01-01", None, None),
    (None, "1969-12-31", "1970-12-31", None, None),
    (None, "69", "1970-11-21", None, None),
    (None, "70", "1970-11-21", None, None),
    (None, "37", "2037-11-21", None, None),
    (None, "38", "2037-11-21", None, None),
    (None, "49", "2037-11-21", None, None),
    (None, "50", "1970-11-21", None, None),
    (None, "2030", "2030-11-21", None, None),
    (None, "2100", "2037-11-21", None, None),
    (None, "x", "2026-11-21", None, None),
    (None, "xyz", "2026-11-21", None, None),
    (None, "--", "2026-11-20", None, None),
    (None, "-", "2026-11-20", None, None),
    (None, "+", "2026-11-22", None, None),
    (None, "++", "2026-11-22", None, None),
    (None, "+-", "2026-11-20", None, None),
    (None, " +1d ", "2026-11-22", None, None),
    (None, "5 6", "2006-12-05", None, None),
    (None, "5 6 7", "2006-12-05", None, None),
    (None, "5 6 2028", "2006-12-05", None, None),
    (None, "dec 5 6", "2006-12-05", None, None),
    (None, "6 dec", "2026-12-06", None, None),
    (None, "dec 6 5", "2005-12-06", None, None),
    (None, "1 2 3 4", "2002-12-01", None, None),
    (None, "12 12", "2012-12-12", None, None),
    (None, "31 31", "2031-12-01", None, None),
    (None, "99 99", "1999-11-21", None, None),
    (None, "99 12", "1999-12-12", None, None),
    (None, "12:00 12:00", "2026-11-21", Some("12:00"), None),
    (None, "dec 5 12:00 13:00", "2026-12-05", Some("12:00"), None),
    (
        None,
        "2027-05-05 10:00 +2d",
        "2027-05-05",
        Some("10:00"),
        None,
    ),
    (None, "+2d 2027-05-05", "2026-11-23", None, None),
    (None, "++2d 2027-05-05", "2027-05-07", None, None),
    (None, "2027-05-05 ++2d", "2027-05-05", None, None),
    (None, "+1m 5", "2026-12-21", None, None),
    (None, "+1y 5", "2027-11-21", None, None),
    (None, "+1y dec 5", "2027-11-21", None, None),
    (None, "++1d dec 5", "2026-12-06", None, None),
    (None, "++1m dec 5", "2027-01-05", None, None),
    (None, "++1y 2030-01-01", "2031-01-01", None, None),
    (None, "++1w mon", "2026-11-28", None, None),
    (None, "++2d fri", "2026-11-23", None, None),
    (None, "++3d 2028-01-01", "2028-01-04", None, None),
    (None, "--3d 2028-01-01", "2027-12-29", None, None),
    (None, "+3w 2028-01-01", "2026-12-12", None, None),
    (None, "-3w", "2026-10-31", None, None),
    (None, "-10y", "2016-11-21", None, None),
    (None, "+100y", "2037-11-21", None, None),
    (None, "+100d", "2027-03-01", None, None),
    (None, "+1000d", "2029-08-17", None, None),
    (None, "+0h", "2026-11-21", Some("10:00"), None),
    (None, "-1h", "2026-11-21", Some("09:00"), None),
    (None, "-30h", "2026-11-20", Some("04:00"), None),
    (None, "+1h 23:30", "2026-11-22", Some("00:30"), None),
    (None, "+1h 9am", "2026-11-21", Some("10:00"), None),
    (None, "+24h", "2026-11-22", Some("10:00"), None),
    (None, "+48h", "2026-11-23", Some("10:00"), None),
    (None, "w10", "2026-03-02", None, None),
    (None, "W10", "2026-03-02", None, None),
    (None, "w10-3", "2026-03-04", None, None),
    (None, "w10-0", "2026-03-08", None, None),
    (None, "w10-6", "2026-03-07", None, None),
    (None, "w53", "2026-12-28", None, None),
    (None, "w0", "2025-12-22", None, None),
    (None, "w100", "2026-11-21", None, None),
    (None, "99-w3", "1999-01-18", None, None),
    (None, "27-w3", "2027-01-18", None, None),
    (None, "2027-W3", "2027-01-18", None, None),
    (None, "2028-w5-1", "2028-01-31", None, None),
    (None, "w3 10:00", "2026-01-12", Some("10:00"), None),
    (None, "w3 mon", "2026-01-12", None, None),
    (None, "w3 fri", "2026-01-16", None, None),
    (None, "w3 sun", "2026-01-18", None, None),
    (None, "w3 sat", "2026-01-17", None, None),
    (None, "10:00 w3", "2026-01-12", Some("10:00"), None),
    (None, "w3-", "2026-11-21", None, None),
    (None, "mon w3", "2026-01-12", None, None),
];

fn default_stamp(s: &str) -> Timestamp {
    let text = format!("<{s}>");
    Timestamp::parse_at(&text, 0).unwrap_or_else(|| panic!("bad default {s}"))
}

#[test]
fn date_inputs_match_org() {
    let mut bad = Vec::new();
    for (def, input, date, time, end) in TABLE {
        let stamp = def.map(default_stamp);
        let want_date: Vec<i32> = date.split('-').map(|p| p.parse().unwrap()).collect();
        let want = (
            (want_date[0], want_date[1] as u8, want_date[2] as u8),
            time.map(hm),
            end.map(hm),
        );
        match parse_date(input, NOW, stamp.as_ref()) {
            Ok(a) if (a.date, a.time, a.end_time) == want => {}
            got => bad.push(format!("{def:?} {input:?}: ours {got:?}, emacs {want:?}")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} rows differ:\n{}",
        bad.len(),
        TABLE.len(),
        bad.join("\n")
    );
}

/// The goldens' `.answer` files: the date `org-read-date` returned for `read-date:<input>` cases.
#[test]
fn golden_answers_match() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/date");
    let mut n = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let path = e.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let Some(base) = name.strip_suffix(".answer") else {
            continue;
        };
        let cmd = std::fs::read_to_string(dir.join(format!("{base}.cmd"))).unwrap();
        let input = cmd.trim_end().split("op=read-date:").nth(1).unwrap();
        let want = std::fs::read_to_string(&path).unwrap();
        let want = want.trim_end().strip_prefix("answer=").unwrap().to_string();
        let a = parse_date(input, NOW, None).unwrap_or_else(|e| panic!("{base}: {e:?}"));
        assert_eq!(
            format!("{:04}-{:02}-{:02}", a.date.0, a.date.1, a.date.2),
            want,
            "{base}: {input:?}"
        );
        n += 1;
    }
    assert!(n >= 25, "only {n} answers");
}

#[test]
fn bad_input_is_a_message_not_a_panic() {
    for s in [
        "+99999999999999d",
        "+999999999999999999999999y",
        "99999999999999999999999 99999999999",
    ] {
        if let Err(e) = parse_date(s, NOW, None) {
            assert!(e.message().starts_with("Invalid date: "), "{e:?}");
        }
    }
    assert_eq!(
        parse_date("+99999999999999d", NOW, None),
        Err(DateError::Invalid("+99999999999999d".to_string()))
    );
}

fn ans(date: (i32, u8, u8), time: Option<(u8, u8)>) -> DateAnswer {
    DateAnswer {
        date,
        time,
        end_time: None,
        repeater: None,
        warning: None,
    }
}

/// Insert at the `‸` caret; the text with `‸` at the new caret.
fn ins(t: &str, a: &DateAnswer, active: bool) -> String {
    let at = t.find('‸').expect("caret marker");
    let text = t.replacen('‸', "", 1);
    let r = insert_timestamp(&d(&text), at, a, active);
    let out = apply_splices(&text, &r.splices);
    format!("{}‸{}", &out[..r.caret], &out[r.caret..])
}

#[test]
fn insert_ts_at_caret_inside_text() {
    assert_eq!(
        ins("Meet ‸at noon", &ans((2026, 11, 21), None), true),
        "Meet <2026-11-21 Sat>‸at noon"
    );
    assert_eq!(
        ins("Meet ‸at", &ans((2026, 12, 1), Some((14, 5))), true),
        "Meet <2026-12-01 Tue 14:05>‸at"
    );
    let a = DateAnswer {
        end_time: Some((15, 30)),
        ..ans((2026, 12, 1), Some((14, 5)))
    };
    assert_eq!(ins("‸", &a, true), "<2026-12-01 Tue 14:05-15:30>‸");
}

#[test]
fn insert_ts_replaces_selection_text_is_not_touched() {
    // The editor passes the caret; a selection around it is never read or removed.
    let text = "aa bb cc";
    let r = insert_timestamp(&d(text), 3, &ans((2026, 11, 21), None), true);
    assert_eq!(r.splices.len(), 1);
    assert_eq!((r.splices[0].from, r.splices[0].to), (3, 3));
    assert_eq!(apply_splices(text, &r.splices), "aa <2026-11-21 Sat>bb cc");
}

#[test]
fn insert_inactive_uses_brackets() {
    assert_eq!(
        ins("x‸", &ans((2026, 11, 22), None), false),
        "x[2026-11-22 Sun]‸"
    );
    assert_eq!(
        ins("x‸", &ans((2026, 11, 22), Some((9, 0))), false),
        "x[2026-11-22 Sun 09:00]‸"
    );
}

#[test]
fn insert_ts_on_stamp_edits_it_keeping_repeater() {
    // Inside the stamp: it is replaced, the repeater and warning stay, the caret sits before `>`.
    assert_eq!(
        ins(
            "Due <2026-1‸1-21 Sat +1w> ok",
            &ans((2026, 11, 22), None),
            true
        ),
        "Due <2026-11-22 Sun +1w‸> ok"
    );
    assert_eq!(
        ins(
            "Due <2026-11-21 Sat 10:00 .+2d -1d>‸ ok",
            &ans((2026, 12, 25), None),
            true
        ),
        "Due <2026-12-25 Fri .+2d -1d‸> ok"
    );
    // The brackets follow the command.
    assert_eq!(
        ins(
            "Due [2026-11-2‸1 Sat +1w] ok",
            &ans((2026, 11, 21), None),
            true
        ),
        "Due <2026-11-21 Sat +1w‸> ok"
    );
    assert_eq!(
        ins(
            "Due <2026-11-2‸1 Sat> ok",
            &ans((2026, 11, 21), None),
            false
        ),
        "Due [2026-11-21 Sat]‸ ok"
    );
    // The weekday is recomputed whatever the stamp said.
    assert_eq!(
        ins("<2026-11-2‸1 Mon>", &ans((2026, 11, 21), None), true),
        "<2026-11-21 Sat>‸"
    );
    // Only the stamp is replaced.
    let text = "a <2026-11-21 Sat +1w> b <2026-11-22 Sun> c";
    let r = insert_timestamp(&d(text), 5, &ans((2026, 12, 1), None), true);
    assert_eq!(r.splices.len(), 1);
    assert_eq!((r.splices[0].from, r.splices[0].to), (2, 22));
}

#[test]
fn crlf_and_bom_untouched() {
    let a = ans((2026, 11, 22), None);
    // CRLF: no newline is added; a caret between CR and LF moves before the CR.
    let text = "Seen \r\nnext\r\n";
    let r = insert_timestamp(&d(text), 6, &a, false);
    assert_eq!(
        apply_splices(text, &r.splices),
        "Seen [2026-11-22 Sun]\r\nnext\r\n"
    );
    assert_eq!(r.caret, 5 + 16);
    // BOM: an insert at offset 0 lands after it; the BOM stays at byte 0.
    let text = "\u{feff}x\n";
    for at in [0, 1, 2, 3] {
        let r = insert_timestamp(&d(text), at, &a, true);
        let out = apply_splices(text, &r.splices);
        assert!(out.starts_with("\u{feff}"), "{at}: {out:?}");
        assert!(r.caret >= 3, "{at}: caret {}", r.caret);
        assert_eq!(
            out,
            if at == 3 {
                "\u{feff}<2026-11-22 Sun>x\n"
            } else {
                "\u{feff}<2026-11-22 Sun>x\n"
            }
        );
    }
    // An offset inside a multibyte character is moved down to its start.
    let text = "é x";
    let r = insert_timestamp(&d(text), 1, &a, true);
    assert_eq!(apply_splices(text, &r.splices), "<2026-11-22 Sun>é x");
    // CRLF stamp edit: the line ending stays.
    let text = "Due <2026-11-21 Sat +1w> ok\r\nnext\r\n";
    let r = insert_timestamp(&d(text), 8, &a, true);
    assert_eq!(
        apply_splices(text, &r.splices),
        "Due <2026-11-22 Sun +1w> ok\r\nnext\r\n"
    );
}

/// An insert changes bytes only at the insert point, or inside the stamp it replaces.
#[test]
fn insert_changes_only_the_insert_or_replaced_range() {
    let texts = [
        "plain text line\nsecond <2026-11-21 Sat +1w> line [2026-01-01 Thu]\r\n\u{e9}\u{4e2d} end",
        "\u{feff}* TODO Task <2026-11-21 Sat 10:00-11:00 .+2d -1d> tail\n",
        "<2026-11-21 Sat>--<2026-11-23 Mon>",
    ];
    let a = ans((2027, 3, 4), Some((8, 9)));
    for text in texts {
        let doc = d(text);
        for at in 0..=text.len() + 2 {
            for active in [true, false] {
                let r = insert_timestamp(&doc, at, &a, active);
                assert_eq!(r.splices.len(), 1, "{at}");
                let s = &r.splices[0];
                assert!(
                    s.to <= text.len()
                        && text.is_char_boundary(s.from)
                        && text.is_char_boundary(s.to),
                    "{at}"
                );
                assert!(
                    s.from >= 3 || !text.starts_with('\u{feff}'),
                    "{at}: splice before the BOM end"
                );
                let out = apply_splices(text, &r.splices);
                assert_eq!(&out[..s.from], &text[..s.from], "{at}");
                assert_eq!(&out[s.from + s.insert.len()..], &text[s.to..], "{at}");
                assert!(
                    out.is_char_boundary(r.caret) && r.caret >= s.from,
                    "{at}: caret {}",
                    r.caret
                );
                assert!(s.insert.starts_with(if active { '<' } else { '[' }), "{at}");
                assert!(!s.insert.contains('\n'), "{at}");
                if s.from < s.to {
                    // A replaced range is exactly one stamp.
                    assert!(
                        Timestamp::parse_at(text, s.from)
                            .is_some_and(|t| t.range == (s.from..s.to)),
                        "{at}"
                    );
                }
            }
        }
    }
}

#[test]
fn non_ascii_after_a_short_date_is_not_a_panic() {
    for s in ["12-1é", "2026-12-01é", "12/1é", "12/1/26é", "12-1\u{3000}"] {
        let r = parse_date(s, NOW, None).unwrap_or_else(|e| panic!("{s:?}: {e:?}"));
        assert_eq!(r.date, (2026, 12, 1), "{s:?}");
    }
}

#[test]
fn weekday_relative_overflow_is_an_error() {
    for s in ["+1317624576693539402fri", "-1317624576693539402fri"] {
        assert!(parse_date(s, NOW, None).is_err(), "{s:?}");
    }
}

#[test]
fn odd_inputs_never_panic() {
    let alphabet: Vec<&str> = vec![
        "1",
        "2",
        "0",
        "9",
        "-",
        "/",
        ".",
        ":",
        " ",
        "+",
        "w",
        "fri",
        "d",
        "é",
        "\u{3000}",
        "日",
        "pm",
        "T",
        "99999999999",
    ];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..20_000 {
        let mut s = String::new();
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let len = 1 + (seed >> 60) as usize;
        for _ in 0..len {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s.push_str(alphabet[(seed >> 33) as usize % alphabet.len()]);
        }
        let _ = parse_date(&s, NOW, None);
    }
}
