use org_core::*;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date { year: y, month: m, day }
}
fn iv(n: u32, unit: Unit) -> Interval {
    Interval { n, unit }
}
fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

#[test]
fn parse_basic() {
    let s = "<2026-11-21 Sat>";
    let t = parse_timestamp(s, 0).unwrap();
    assert!(t.active);
    assert_eq!(t.ymd(), d(2026, 11, 21));
    assert_eq!((t.time, t.end_time, t.end_date, t.range.clone()), (None, None, None, 0..16));

    let t = parse_timestamp("[2026-11-21 Sat 14:03]", 10).unwrap();
    assert!(!t.active);
    assert_eq!((t.time, t.range.clone()), (Some((14, 3)), 10..32));

    let t = parse_timestamp("<2026-11-21 Sat 10:00-11:30>", 0).unwrap();
    assert_eq!((t.time, t.end_time), (Some((10, 0)), Some((11, 30))));

    let s = "<2026-11-21 Sat>--<2026-11-23 Mon>";
    let t = parse_timestamp(s, 0).unwrap();
    assert_eq!((t.ymd(), t.end_date, t.range.clone()), (d(2026, 11, 21), Some(d(2026, 11, 23)), 0..s.len()));
}

#[test]
fn parse_repeater_and_warning() {
    let rep = |s: &str| parse_timestamp(s, 0).unwrap().repeat;
    let warn = |s: &str| parse_timestamp(s, 0).unwrap().warn;
    assert_eq!(rep("<2026-11-21 Sat +1w>"), Some(Repeater { kind: RepeatKind::Cumulate, every: iv(1, Unit::Week), upto: None }));
    assert_eq!(rep("<2026-11-21 Sat .+2d>"), Some(Repeater { kind: RepeatKind::Restart, every: iv(2, Unit::Day), upto: None }));
    assert_eq!(rep("<2026-11-21 Sat ++1m>"), Some(Repeater { kind: RepeatKind::CatchUp, every: iv(1, Unit::Month), upto: None }));
    assert_eq!(
        rep("<2026-11-21 Sat +1d/3d>"),
        Some(Repeater { kind: RepeatKind::Cumulate, every: iv(1, Unit::Day), upto: Some(iv(3, Unit::Day)) })
    );
    assert_eq!(warn("<2026-11-21 Sat -3d>"), Some(Warning { first_only: false, by: iv(3, Unit::Day) }));
    assert_eq!(warn("<2026-11-21 Sat --3d>"), Some(Warning { first_only: true, by: iv(3, Unit::Day) }));
    for s in ["<2026-11-21 Sat +1w -2d>", "<2026-11-21 Sat -2d +1w>"] {
        let t = parse_timestamp(s, 0).unwrap();
        assert_eq!(t.repeat.unwrap().every, iv(1, Unit::Week), "{s}");
        assert_eq!(t.warn.unwrap().by, iv(2, Unit::Day), "{s}");
        assert_eq!(t.range, 0..s.len());
    }
    let t = parse_timestamp("<2026-11-21 Sat 09:00 +1y>", 0).unwrap();
    assert_eq!((t.time, t.repeat.unwrap().every), (Some((9, 0)), iv(1, Unit::Year)));
    assert_eq!(parse_timestamp("<2026-11-21 Sat +2h>", 0).unwrap().repeat.unwrap().every, iv(2, Unit::Hour));
    assert_eq!(parse_timestamp("<2026-11-21 Sat>", 0).unwrap().repeat, None);
}

#[test]
fn parse_rejects() {
    for s in ["<2026-13-40>", "<2026-02-30 Mon>", "<foo>", "<%%(diary-float 11 4 2)>", "<2026-11-21", "", "2026-11-21"] {
        assert_eq!(parse_timestamp(s, 0), None, "{s}");
    }
    // a sexp is skipped, never parsed, by timestamps_in
    assert!(timestamps_in("<%%(diary-float 11 4 2)> then <2026-11-21 Sat>", 0).len() == 1);
}

#[test]
fn planning_line() {
    let t = "* TODO a\nSCHEDULED: <2026-11-21 Sat +1w> DEADLINE: <2026-11-30 Mon -3d> CLOSED: [2026-11-20 Fri 10:00]\n";
    let dc = doc(t);
    let p = planning_of(&dc, 0);
    assert_eq!(p.scheduled.as_ref().unwrap().ymd(), d(2026, 11, 21));
    assert_eq!(p.scheduled.as_ref().unwrap().repeat.unwrap().every, iv(1, Unit::Week));
    let dl = p.deadline.as_ref().unwrap();
    assert_eq!((dl.ymd(), dl.warn.unwrap().by), (d(2026, 11, 30), iv(3, Unit::Day)));
    let cl = p.closed.as_ref().unwrap();
    assert!(!cl.active);
    assert_eq!(cl.time, Some((10, 0)));
    assert_eq!(&t[cl.range.clone()], "[2026-11-20 Fri 10:00]");
    assert_eq!(&t[dl.range.clone()], "<2026-11-30 Mon -3d>");

    // any order, any one missing
    let t = "* a\n  CLOSED: [2026-11-20 Fri] SCHEDULED: <2026-11-21 Sat>\n";
    let p = planning_of(&doc(t), 0);
    assert!(p.scheduled.is_some() && p.closed.is_some() && p.deadline.is_none());
    let t = "* a\nDEADLINE: <2026-11-30 Mon>\n";
    let p = planning_of(&doc(t), 0);
    assert!(p.scheduled.is_none() && p.closed.is_none());
    assert_eq!(&t[p.deadline.unwrap().range], "<2026-11-30 Mon>");
    // no planning line
    assert_eq!(planning_of(&doc("* a\nbody\n"), 0), Planning::default());
    // a second heading
    let t = "* a\n** b\nSCHEDULED: <2026-11-21 Sat>\n";
    assert!(planning_of(&doc(t), 1).scheduled.is_some());
    assert!(planning_of(&doc(t), 0).scheduled.is_none());
}

#[test]
fn weekday_and_arithmetic() {
    assert_eq!(d(2026, 11, 21).weekday(), 5); // Saturday, Monday = 0
    assert_eq!(d(2024, 2, 29).weekday(), 3); // Thursday
    assert_eq!(d(2026, 11, 21).add_days(10), d(2026, 12, 1));
    assert_eq!(d(2026, 12, 31).add_days(1), d(2027, 1, 1));
    assert_eq!(d(2024, 2, 28).add_days(1), d(2024, 2, 29));
    assert_eq!(d(2023, 2, 28).add_days(1), d(2023, 3, 1));
    assert_eq!(d(2026, 1, 1).add_days(-1), d(2025, 12, 31));
    assert_eq!(d(2026, 11, 21).days_between(&d(2026, 11, 30)), 9);
    assert_eq!(d(2026, 11, 30).days_between(&d(2026, 11, 21)), -9);
    assert_eq!(d(2026, 1, 31).add(iv(1, Unit::Month)), d(2026, 2, 28));
    assert_eq!(d(2024, 1, 31).add(iv(1, Unit::Month)), d(2024, 2, 29));
    assert_eq!(d(2026, 11, 30).add(iv(3, Unit::Month)), d(2027, 2, 28));
    assert_eq!(d(2024, 2, 29).add(iv(1, Unit::Year)), d(2025, 2, 28));
    assert_eq!(d(2026, 11, 21).add(iv(2, Unit::Week)), d(2026, 12, 5));
    assert_eq!(d(2026, 11, 21).add(iv(3, Unit::Day)), d(2026, 11, 24));
    assert!(d(2026, 11, 21) < d(2026, 12, 1));
}

#[test]
fn timestamps_in_skips_code() {
    let text = "<2026-01-01 Thu>\n#+begin_src org\n<2026-02-02 Mon>\n#+end_src\n#+BEGIN_EXAMPLE\n<2026-03-03 Tue>\n#+END_EXAMPLE\n\
                :PROPERTIES:\n:X: <2026-04-04 Sat>\n:END:\n<%%(diary-float 11 4 2)>\n[2026-05-05 Tue]\n<2026-06-06 Sat +1w>--<2026-06-08 Mon>\n";
    let got: Vec<Date> = timestamps_in(text, 0).iter().map(|t| t.ymd()).collect();
    assert_eq!(got, vec![d(2026, 1, 1), d(2026, 4, 4), d(2026, 6, 6)]);
    // an unclosed block is plain text
    let got = timestamps_in("#+begin_src\n<2026-02-02 Mon>\n", 0);
    assert_eq!(got.len(), 1);
    // `from` is added
    assert_eq!(timestamps_in("x <2026-01-01 Thu>", 100)[0].range, 102..118);
}

#[test]
fn crlf_and_bom_offsets() {
    let text = "\u{feff}* TODO a\r\nSCHEDULED: <2026-11-21 Sat +1w> DEADLINE: <2026-11-30 Mon>\r\nbody <2026-12-01 Tue>\r\n";
    let dc = doc(text);
    let p = planning_of(&dc, 0);
    let s = p.scheduled.unwrap();
    assert_eq!(&text[s.range.clone()], "<2026-11-21 Sat +1w>");
    assert_eq!(&text[p.deadline.unwrap().range], "<2026-11-30 Mon>");
    let all = timestamps_in(text, 0);
    assert_eq!(all.len(), 3);
    for t in &all {
        assert!(text[t.range.clone()].starts_with('<') && text[t.range.clone()].ends_with('>'));
    }
    let body_at = text.find("body ").unwrap() + 5;
    assert_eq!(all[2].range.start, body_at);
    // offset of a slice that starts after the BOM
    let after = &text[3..];
    assert_eq!(timestamps_in(after, 3)[0].range, all[0].range);
}
