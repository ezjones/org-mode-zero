use org_core::{Date, Defaults};
use org_index::*;
use std::path::Path;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 }; // Saturday

fn d(y: i32, m: u8, day: u8) -> Date {
    Date { year: y, month: m, day }
}

fn src(files: &[(&str, &str)]) -> AgendaSource {
    let mut s = AgendaSource::default();
    for (rel, text) in files {
        let e = file_entry(Path::new(rel), text, text.len() as u64, (1, 0), &Defaults::default(), true);
        s = s.with_file(&e);
    }
    s
}

fn spec(start: Date, span: Span) -> AgendaSpec {
    AgendaSpec { start, span, warning_days: 14, week_start: 0, plain_stamps: true, grid: None }
}

fn run(s: &AgendaSource, sp: &AgendaSpec) -> Vec<AgendaDay> {
    build_agenda(s, &FileSet::default(), sp, TODAY, (11, 30))
}

fn day(days: &[AgendaDay], date: Date) -> &AgendaDay {
    days.iter().find(|x| x.date == date).unwrap_or_else(|| panic!("no day {date:?}"))
}

fn leads(d: &AgendaDay) -> Vec<(&str, &str)> {
    d.rows.iter().map(|r| (r.lead.as_str(), r.title.as_str())).collect()
}

/// A fortnight from Monday 11-16 to Sunday 11-29: wide enough for every fixture date.
fn week() -> AgendaSpec {
    spec(TODAY, Span::Fortnight)
}

#[test]
fn scheduled_on_its_day() {
    let s = src(&[("a.org", "* TODO x\nSCHEDULED: <2026-11-23 Mon>\n")]);
    let days = run(&s, &week());
    assert_eq!(days.len(), 14);
    assert_eq!(days[0].date, d(2026, 11, 16));
    let with: Vec<_> = days.iter().filter(|x| !x.rows.is_empty()).map(|x| x.date).collect();
    assert_eq!(with, [d(2026, 11, 23)]);
    let r = &day(&days, d(2026, 11, 23)).rows[0];
    assert_eq!((r.kind, r.lead.as_str(), r.title.as_str(), r.keyword.as_deref()), (RowKind::Scheduled, "Scheduled:", "x", Some("TODO")));
    assert_eq!(r.offset, 0);
}

#[test]
fn scheduled_past_shows_today() {
    let s = src(&[("a.org", "* TODO x\nSCHEDULED: <2026-11-18 Wed>\n* DONE y\nSCHEDULED: <2026-11-18 Wed>\n")]);
    let days = run(&s, &week());
    let t = day(&days, TODAY);
    assert_eq!(leads(t), [("Sched. 3x:", "x")]);
    assert_eq!(t.rows[0].kind, RowKind::Overdue);
    // its own day is in the view too: the TODO shows there as Scheduled, the DONE one is shown on its day only
    let own = day(&days, d(2026, 11, 18));
    assert_eq!(leads(own), [("Scheduled:", "x"), ("Scheduled:", "y")]);
    assert_eq!(own.rows[1].kind, RowKind::Done);
}

#[test]
fn deadline_warning_default() {
    let s = src(&[("a.org", "* TODO soon\nDEADLINE: <2026-11-24 Tue>\n* TODO far\nDEADLINE: <2026-12-11 Fri>\n")]);
    let days = run(&s, &week());
    assert_eq!(leads(day(&days, TODAY)), [("In   3 d.:", "soon")]);
    assert_eq!(day(&days, TODAY).rows[0].kind, RowKind::Upcoming);
    assert_eq!(leads(day(&days, d(2026, 11, 24))), [("Deadline:", "soon")]);
    assert_eq!(day(&days, d(2026, 11, 24)).rows[0].kind, RowKind::Deadline);
    for x in [d(2026, 11, 22), d(2026, 11, 23), d(2026, 11, 16)] {
        assert!(day(&days, x).rows.is_empty(), "{x:?}");
    }
    // 20 days away: nothing until within 14 days
    let days = run(&s, &spec(d(2026, 11, 21), Span::Days(1)));
    assert_eq!(leads(&days[0]), [("In   3 d.:", "soon")]);
    let s2 = src(&[("a.org", "* TODO far\nDEADLINE: <2026-12-11 Fri>\n")]);
    assert!(run(&s2, &spec(TODAY, Span::Day))[0].rows.is_empty());
    let s3 = src(&[("a.org", "* TODO far\nDEADLINE: <2026-12-05 Sat>\n")]);
    assert_eq!(leads(&run(&s3, &spec(TODAY, Span::Day))[0]), [("In  14 d.:", "far")]);
}

#[test]
fn deadline_warning_own() {
    let s = src(&[("a.org", "* TODO a\nDEADLINE: <2026-11-30 Mon -3d>\n")]);
    let on = |t: Date| run(&s, &spec(t, Span::Day)).remove(0);
    let now = |t: Date| build_agenda(&s, &FileSet::default(), &spec(t, Span::Day), t, (9, 0)).remove(0);
    assert!(on(TODAY).rows.is_empty());
    assert!(now(d(2026, 11, 26)).rows.is_empty());
    assert_eq!(leads(&now(d(2026, 11, 27))), [("In   3 d.:", "a")]);
    assert_eq!(leads(&now(d(2026, 11, 29))), [("In   1 d.:", "a")]);
}

#[test]
fn deadline_overdue() {
    let s = src(&[("a.org", "* TODO late\nDEADLINE: <2026-11-19 Thu>\n* DONE fin\nDEADLINE: <2026-11-19 Thu>\n")]);
    let days = run(&s, &week());
    assert_eq!(leads(day(&days, TODAY)), [(" 2 d. ago:", "late")]);
    assert_eq!(day(&days, TODAY).rows[0].kind, RowKind::Overdue);
    let own = day(&days, d(2026, 11, 19));
    assert_eq!(leads(own), [("Deadline:", "late"), ("Deadline:", "fin")]);
    assert_eq!(own.rows[1].kind, RowKind::Done);
}

#[test]
fn repeater_expands() {
    let s = src(&[("a.org", "* TODO w\nSCHEDULED: <2026-11-14 Sat +1w>\n")]);
    let days = run(&s, &spec(TODAY, Span::Days(14)));
    let with: Vec<_> = days.iter().filter(|x| !x.rows.is_empty()).map(|x| (x.date, x.rows[0].lead.as_str())).collect();
    assert_eq!(with, [(d(2026, 11, 21), "Sched. 7x:"), (d(2026, 11, 28), "Scheduled:")]);
    for rep in ["++1w", ".+1w"] {
        let s = src(&[("a.org", &format!("* TODO w\nSCHEDULED: <2026-11-14 Sat {rep}>\n"))]);
        let days = run(&s, &spec(TODAY, Span::Days(14)));
        let with: Vec<_> = days.iter().filter(|x| !x.rows.is_empty()).map(|x| x.date).collect();
        assert_eq!(with, [d(2026, 11, 21), d(2026, 11, 28)], "{rep}");
    }
    // a monthly deadline repeater shows on each future occurrence, not on the days between
    let s = src(&[("a.org", "* TODO m\nDEADLINE: <2026-10-30 Fri +1m>\n")]);
    let days = run(&s, &spec(d(2026, 11, 28), Span::Days(14)));
    let with: Vec<_> = days.iter().filter(|x| !x.rows.is_empty()).map(|x| x.date).collect();
    assert_eq!(with, [d(2026, 11, 30)]);
}

#[test]
fn timed_rows_sort_first() {
    let s = src(&[(
        "a.org",
        "* TODO [#A] hot\nSCHEDULED: <2026-11-21 Sat>\n* TODO timed\nSCHEDULED: <2026-11-21 Sat 10:00-11:30>\n* TODO early\nSCHEDULED: <2026-11-21 Sat 08:15>\n",
    )]);
    let days = run(&s, &spec(TODAY, Span::Day));
    let rows = &days[0].rows;
    let titles: Vec<_> = rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["early", "timed", "hot"]);
    assert_eq!((rows[0].time, rows[0].end_time), (Some((8, 15)), None));
    assert_eq!((rows[1].time, rows[1].end_time), (Some((10, 0)), Some((11, 30))));
    assert_eq!((rows[2].time, rows[2].priority), (None, Some('A')));
}

#[test]
fn priority_then_category() {
    let s = src(&[
        ("zeta.org", "* TODO z-none\nSCHEDULED: <2026-11-21 Sat>\n"),
        ("beta.org", "* TODO b-none\nSCHEDULED: <2026-11-21 Sat>\n* TODO [#B] b-b\nSCHEDULED: <2026-11-21 Sat>\n"),
        ("alpha.org", "* TODO [#A] a-a\nSCHEDULED: <2026-11-21 Sat>\n"),
        ("gamma.org", "#+CATEGORY: aaa\n* TODO [#A] g-a\nSCHEDULED: <2026-11-21 Sat>\n"),
    ]);
    let days = run(&s, &spec(TODAY, Span::Day));
    let titles: Vec<_> = days[0].rows.iter().map(|r| (r.title.as_str(), r.category.as_str())).collect();
    assert_eq!(
        titles,
        [("g-a", "aaa"), ("a-a", "alpha"), ("b-none", "beta"), ("b-b", "beta"), ("z-none", "zeta")] // no cookie counts as B, as Emacs
    );
}

#[test]
fn week_starts_monday() {
    let s = AgendaSource::default();
    let wed = d(2026, 11, 18);
    let days = build_agenda(&s, &FileSet::default(), &spec(wed, Span::Week), wed, (9, 0));
    assert_eq!((days.len(), days[0].date, days[6].date), (7, d(2026, 11, 16), d(2026, 11, 22)));
    let days = build_agenda(&s, &FileSet::default(), &spec(wed, Span::Days(3)), wed, (9, 0));
    assert_eq!(days.iter().map(|x| x.date).collect::<Vec<_>>(), [d(2026, 11, 18), d(2026, 11, 19), d(2026, 11, 20)]);
    let days = build_agenda(&s, &FileSet::default(), &spec(wed, Span::Fortnight), wed, (9, 0));
    assert_eq!((days.len(), days[0].date, days[13].date), (14, d(2026, 11, 16), d(2026, 11, 29)));
    let mut sp = spec(wed, Span::Week);
    sp.week_start = 6; // Sunday
    let days = build_agenda(&s, &FileSet::default(), &sp, wed, (9, 0));
    assert_eq!((days[0].date, days[6].date), (d(2026, 11, 15), d(2026, 11, 21)));
    let days = build_agenda(&s, &FileSet::default(), &spec(wed, Span::Day), wed, (9, 0));
    assert_eq!(days.len(), 1);
}

#[test]
fn grid_only_when_timed_today() {
    let grid = TimeGrid {
        hours: vec![800, 1000, 1200],
        only_today: true,
        require_timed: true,
        fill: "┄".into(),
        now_label: "now".into(),
    };
    let mut sp = week();
    sp.grid = Some(grid.clone());
    let s = src(&[("a.org", "* TODO t\nSCHEDULED: <2026-11-21 Sat 10:00>\n* TODO u\nSCHEDULED: <2026-11-22 Sun 09:00>\n")]);
    let days = build_agenda(&s, &FileSet::default(), &sp, TODAY, (11, 30));
    assert_eq!(
        day(&days, TODAY).grid,
        [GridLine::Hour { at: 800 }, GridLine::Hour { at: 1000 }, GridLine::Now { at: (11, 30) }, GridLine::Hour { at: 1200 }]
    );
    assert!(day(&days, d(2026, 11, 22)).grid.is_empty(), "grid only on today");
    // today without a timed row: no grid
    let s = src(&[("a.org", "* TODO t\nSCHEDULED: <2026-11-21 Sat>\n")]);
    let days = build_agenda(&s, &FileSet::default(), &sp, TODAY, (11, 30));
    assert!(day(&days, TODAY).grid.is_empty());
    // not required: grid shown
    sp.grid = Some(TimeGrid { require_timed: false, ..grid });
    let days = build_agenda(&s, &FileSet::default(), &sp, TODAY, (11, 30));
    assert_eq!(day(&days, TODAY).grid.len(), 4);
}

#[test]
fn plain_stamps_rows() {
    let s = src(&[(
        "a.org",
        "* meeting\nsee <2026-11-24 Tue 14:00> there\n* TODO both\nSCHEDULED: <2026-11-24 Tue>\nand <2026-11-24 Tue 09:00>\n",
    )]);
    let days = run(&s, &week());
    let d24 = day(&days, d(2026, 11, 24));
    let got: Vec<_> = d24.rows.iter().map(|r| (r.title.as_str(), r.kind, r.time)).collect();
    assert_eq!(
        got,
        [
            ("both", RowKind::Timestamp, Some((9, 0))),
            ("meeting", RowKind::Timestamp, Some((14, 0))),
            ("both", RowKind::Scheduled, None),
        ]
    );
    assert_eq!(d24.rows[0].lead, "");
    let mut sp = week();
    sp.plain_stamps = false;
    let days = run(&s, &sp);
    assert_eq!(day(&days, d(2026, 11, 24)).rows.len(), 1);
}

#[test]
fn row_keys_stable_and_distinct() {
    let a = "* TODO same\nSCHEDULED: <2026-11-23 Mon>\n* TODO same\nSCHEDULED: <2026-11-23 Mon>\n* TODO other\nSCHEDULED: <2026-11-24 Tue>\n";
    let days = run(&src(&[("a.org", a)]), &week());
    let rows = &day(&days, d(2026, 11, 23)).rows;
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].key, rows[1].key);
    assert_eq!((rows[0].key.nth, rows[1].key.nth), (0, 1));
    let other = day(&days, d(2026, 11, 24)).rows[0].key.clone();
    // an unrelated heading added above shifts offsets, not keys
    let b = format!("* new\n\n{a}");
    let days2 = run(&src(&[("a.org", &b)]), &week());
    let rows2 = &day(&days2, d(2026, 11, 23)).rows;
    assert_eq!((rows2[0].key.clone(), rows2[1].key.clone()), (rows[0].key.clone(), rows[1].key.clone()));
    assert_eq!(day(&days2, d(2026, 11, 24)).rows[0].key, other);
    assert!(rows2[0].offset > rows[0].offset);
}

#[test]
fn month_end_and_year_end() {
    let s = src(&[("a.org", "* TODO ny\nSCHEDULED: <2027-01-01 Fri>\n* TODO ye\nSCHEDULED: <2026-12-31 Thu>\n")]);
    let days = build_agenda(&s, &FileSet::default(), &spec(d(2026, 12, 28), Span::Days(7)), d(2026, 12, 28), (9, 0));
    let dates: Vec<_> = days.iter().map(|x| x.date).collect();
    assert_eq!(dates[3], d(2026, 12, 31));
    assert_eq!(dates[4], d(2027, 1, 1));
    assert_eq!(day(&days, d(2026, 12, 31)).rows[0].title, "ye");
    assert_eq!(day(&days, d(2027, 1, 1)).rows[0].title, "ny");
    // Month: the whole of the start's month
    let days = build_agenda(&s, &FileSet::default(), &spec(d(2026, 2, 10), Span::Month), d(2026, 2, 10), (9, 0));
    assert_eq!((days.len(), days[0].date, days[27].date), (28, d(2026, 2, 1), d(2026, 2, 28)));
    let days = build_agenda(&s, &FileSet::default(), &spec(d(2028, 2, 10), Span::Month), d(2028, 2, 10), (9, 0));
    assert_eq!(days.len(), 29);
    // a fortnight over New Year starting on Monday
    let days = build_agenda(&s, &FileSet::default(), &spec(d(2026, 12, 30), Span::Fortnight), d(2026, 12, 30), (9, 0));
    assert_eq!((days[0].date, days[13].date), (d(2026, 12, 28), d(2027, 1, 10)));
}

#[test]
fn file_set_filters() {
    let s = src(&[
        ("a.org", "* TODO a\nSCHEDULED: <2026-11-21 Sat>\n"),
        ("sub/b.org", "* TODO b\nSCHEDULED: <2026-11-21 Sat>\n"),
    ]);
    let sp = spec(TODAY, Span::Day);
    let titles = |f: FileSet| build_agenda(&s, &f, &sp, TODAY, (9, 0))[0].rows.iter().map(|r| r.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(FileSet::default()), ["a", "b"]);
    assert_eq!(titles(FileSet { include: vec!["sub".into()], exclude: vec![] }), ["b"]);
    assert_eq!(titles(FileSet { include: vec![], exclude: vec!["a.org".into()] }), ["b"]);
}
