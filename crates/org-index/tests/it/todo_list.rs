//! The global TODO list, the tag/property match and the agenda filter (plan 7 task 5).
use org_core::{Date, Defaults};
use org_index::*;
use std::path::Path;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 }; // Saturday

fn src(files: &[(&str, &str)]) -> AgendaSource {
    let mut s = AgendaSource::default();
    for (rel, text) in files {
        let e = file_entry(Path::new(rel), text, text.len() as u64, (1, 0), &Defaults::default(), true);
        s = s.with_file(&e);
    }
    s
}

fn filter() -> Filter {
    Filter { only_todo: true, ..Filter::default() }
}

fn titles(rows: &[TodoRow]) -> Vec<&str> {
    rows.iter().map(|r| r.title.as_str()).collect()
}

fn all(s: &AgendaSource, f: &Filter) -> Vec<TodoRow> {
    todo_list(s, &FileSet::default(), f)
}

fn matching(s: &AgendaSource, m: &str) -> Vec<TodoRow> {
    match_list(s, &FileSet::default(), &parse_match(m).unwrap_or_else(|e| panic!("{m:?}: {e}")))
}

#[test]
fn list_all_todos() {
    let s = src(&[
        ("a.org", "#+CATEGORY: zeta\n#+TODO: TODO NEXT | DONE\n* TODO t1\n* NEXT [#A] t2\n* DONE d1\n"),
        ("b.org", "#+CATEGORY: alpha\n* TODO b1\n* TODO [#C] b2\n"),
        ("c.org", "#+CATEGORY: alpha\n* TODO c1\n"),
    ]);
    // priority down (no cookie is Org's default, B), then category, then file order
    let rows = all(&s, &filter());
    assert_eq!(titles(&rows), ["t2", "b1", "c1", "t1", "b2"]);
    assert_eq!(rows[0].keyword, "NEXT");
    assert_eq!(rows[0].priority, Some('A'));
    assert_eq!(rows[0].category, "zeta");
    assert_eq!(rows[0].rel, Path::new("a.org"));
    assert_eq!(rows[0].offset, "#+CATEGORY: zeta\n#+TODO: TODO NEXT | DONE\n* TODO t1\n".len());
    assert_eq!(rows[0].olpath, ["t2"]);
    let f = Filter { include_done: true, ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["t2", "b1", "c1", "t1", "d1", "b2"]);
}

#[test]
fn list_carries_planning_dates() {
    let s = src(&[("a.org", "* TODO x\nSCHEDULED: <2026-11-23 Mon> DEADLINE: <2026-11-30 Mon>\n* TODO y\n")]);
    let rows = all(&s, &filter());
    assert_eq!(rows[0].scheduled, Some(Date { year: 2026, month: 11, day: 23 }));
    assert_eq!(rows[0].deadline, Some(Date { year: 2026, month: 11, day: 30 }));
    assert_eq!((rows[1].scheduled, rows[1].deadline), (None, None));
}

#[test]
fn filter_by_tag_inherited() {
    let s = src(&[("a.org", "#+FILETAGS: :ft:\n* TODO P :work:\n** TODO child\n* TODO other :home:\n")]);
    assert_eq!(titles(&matching(&s, "+work")), ["P", "child"]);
    assert_eq!(titles(&matching(&s, "-work")), ["other"]);
    assert_eq!(titles(&matching(&s, "ft")), ["P", "child", "other"]);
    let f = Filter { tags: Some(parse_match("+work").unwrap()), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["P", "child"]);
    let f = Filter { tags: Some(parse_match("-work").unwrap()), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["other"]);
    assert_eq!(matching(&s, "ft")[1].tags, ["ft", "work"]);
}

#[test]
fn match_syntax() {
    let s = src(&[(
        "a.org",
        "#+TODO: TODO NEXT | DONE\n* TODO a :work:urgent:\n* NEXT [#A] b :work:home:\n* DONE c :work:\n* d :home:\n",
    )]);
    for ok in ["+work-home", "work|home", "work&urgent", "TODO=\"NEXT\"", "PRIORITY=\"A\"", "work+TODO=\"TODO\"", "-work"] {
        assert!(parse_match(ok).is_ok(), "{ok}");
    }
    assert_eq!(titles(&matching(&s, "+work-home")), ["a", "c"]);
    assert_eq!(titles(&matching(&s, "work|home")), ["a", "b", "c", "d"]);
    assert_eq!(titles(&matching(&s, "work&urgent")), ["a"]);
    assert_eq!(titles(&matching(&s, "TODO=\"NEXT\"")), ["b"]);
    assert_eq!(titles(&matching(&s, "PRIORITY=\"A\"")), ["b"]);
    assert_eq!(titles(&matching(&s, "work+TODO=\"TODO\"")), ["a"]);
    // the match view lists any heading, done and keyword-less included
    assert_eq!(matching(&s, "-work")[0].keyword, "");
    assert_eq!(matching(&s, "TODO=\"DONE\"")[0].title, "c");
    // Emacs reads `+` as "everything" and `TODO=` as "nothing" and gives no error; this editor refuses both
    // (a product choice, see KNOWN_DIFFS in match_matches_org), with a message that names the problem.
    for bad in ["+", "TODO=", "", "work|", "PRIORITY=\"\""] {
        let e = parse_match(bad).expect_err(bad);
        assert!(!e.is_empty(), "{bad}");
    }
}

/// Match strings where Emacs is lenient and the editor deliberately is not (user-visible error instead of a silent empty or full list).
const KNOWN_DIFFS: &[&str] = &["+", "TODO="];

#[test]
fn match_matches_org() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/match");
    let text = std::fs::read_to_string(dir.join("basic.org")).unwrap();
    let s = src(&[("basic.org", &text)]);
    let golden = std::fs::read_to_string(dir.join("basic.golden")).unwrap();
    let mut n = 0;
    for line in golden.lines() {
        let (m, found) = line.split_once('\t').unwrap();
        if KNOWN_DIFFS.contains(&m) {
            assert!(parse_match(m).is_err(), "{m}");
            continue;
        }
        let mut want: Vec<&str> = found.split(" | ").filter(|t| !t.is_empty()).collect();
        let rows = matching(&s, m);
        let mut got = titles(&rows);
        want.sort();
        got.sort();
        assert_eq!(got, want, "match {m:?} differs from Emacs");
        n += 1;
    }
    assert!(n >= 9, "goldens missing");
}

#[test]
fn filter_text_and_keyword() {
    let s = src(&[(
        "a.org",
        "#+TODO: TODO NEXT | DONE\n* TODO Write Report\n* NEXT [#A] call BOB\n* TODO [#C] Report taxes\n* NEXT plain\n",
    )]);
    let f = Filter { text: "rEpOrT".into(), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["Write Report", "Report taxes"]);
    let f = Filter { keywords: vec!["NEXT".into()], ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["call BOB", "plain"]);
    let f = Filter { keywords: vec!["NEXT".into(), "DONE".into()], text: "bob".into(), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["call BOB"]);
    let f = Filter { priority: Some(('A', 'A')), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["call BOB"]);
    // an explicit DONE keyword is listed without include_done
    let s2 = src(&[("a.org", "* TODO x\n* DONE y\n")]);
    let f = Filter { keywords: vec!["DONE".into()], ..filter() };
    assert_eq!(titles(&all(&s2, &f)), ["y"]);
}

#[test]
fn filter_agenda_keeps_days() {
    let s = src(&[(
        "a.org",
        "#+TODO: TODO NEXT | DONE\n* TODO a :x:\nSCHEDULED: <2026-11-23 Mon>\n* NEXT b\nSCHEDULED: <2026-11-23 Mon>\n* TODO c\nSCHEDULED: <2026-11-24 Tue>\n* plain\n<2026-11-25 Wed>\n",
    )]);
    let spec = AgendaSpec { start: TODAY, span: Span::Fortnight, warning_days: 14, week_start: 0, plain_stamps: true, grid: None };
    let days = build_agenda(&s, &FileSet::default(), &spec, TODAY, (11, 30));
    assert_eq!(days.len(), 14);
    let f = Filter { keywords: vec!["NEXT".into()], ..filter() };
    let out = filter_agenda(&days, &f);
    assert_eq!(out.len(), 14);
    assert_eq!(out.iter().map(|d| d.date).collect::<Vec<_>>(), days.iter().map(|d| d.date).collect::<Vec<_>>());
    let rows: Vec<(Date, &str)> = out.iter().flat_map(|d| d.rows.iter().map(move |r| (d.date, r.title.as_str()))).collect();
    assert_eq!(rows, [(Date { year: 2026, month: 11, day: 23 }, "b")]);
    // only_todo drops the plain timestamp row; a tag match uses inherited tags
    let f = Filter { tags: Some(parse_match("x").unwrap()), ..filter() };
    let out = filter_agenda(&days, &f);
    assert_eq!(out.len(), 14);
    assert_eq!(out.iter().flat_map(|d| d.rows.iter()).map(|r| r.title.as_str()).collect::<Vec<_>>(), ["a"]);
    let f = Filter { only_todo: true, ..filter() };
    let n: usize = filter_agenda(&days, &f).iter().map(|d| d.rows.len()).sum();
    let all_rows: usize = days.iter().map(|d| d.rows.len()).sum();
    assert!(n < all_rows);
    // an empty filter with only_todo off changes nothing
    let f = Filter { only_todo: false, include_done: true, ..filter() };
    assert_eq!(filter_agenda(&days, &f), days);
}

#[test]
fn done_flag_per_file() {
    let s = src(&[
        ("a.org", "#+TODO: TODO | DONE CANCELLED\n* CANCELLED x\n* TODO ax\n"),
        ("b.org", "* CANCELLED y\n* TODO by\n"),
        ("c.org", "#+TODO: TODO CANCELLED | DONE\n* CANCELLED z\n"),
    ]);
    // done in a (hidden), not a keyword in b (a plain heading), active in c
    assert_eq!(titles(&all(&s, &filter())), ["ax", "by", "z"]);
    let f = Filter { include_done: true, ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["x", "ax", "by", "z"]);
    let rows = all(&s, &f);
    assert_eq!(rows[0].keyword, "CANCELLED");
}

fn view_src() -> AgendaSource {
    src(&[
        (
            "a.org",
            "#+TODO: TODO NEXT WAITING | DONE\n* TODO a :work:urgent:\nDEADLINE: <2026-11-20 Fri>\n* NEXT b :work:someday:\n* DONE c :work:\n* TODO d :home:\nSCHEDULED: <2026-11-21 Sat>\n",
        ),
        ("b.org", "#+TODO: TODO NEXT WAITING | DONE\n* TODO e :work:home:\n* WAITING f\n"),
    ])
}

#[test]
fn state_and_tag_filter_narrows() {
    let s = view_src();
    let f = Filter { keywords: vec!["TODO".into()], all_tags: vec!["work".into()], ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["a", "e"]);
    let f = Filter { keywords: vec!["TODO".into(), "NEXT".into()], all_tags: vec!["work".into(), "home".into()], ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["e"]);
}

#[test]
fn text_takes_org_match_syntax() {
    let s = view_src();
    let f = Filter { text: "+work -someday".into(), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["a", "e"]);
    assert_eq!(titles(&matching(&s, "+work-someday")), ["a", "c", "e"]);
    let f = Filter { text: "+work e".into(), ..filter() };
    assert_eq!(titles(&all(&s, &f)), ["e"]);
}

#[test]
fn group_by_tag_two_tag_item_in_both() {
    let s = view_src();
    let rows = all(&s, &filter());
    let g = group_rows(&rows, GroupBy::Tag);
    let names: Vec<&str> = g.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["home", "someday", "untagged", "urgent", "work"]);
    let in_group = |n: &str| -> Vec<String> { g.iter().find(|(k, _)| k == n).unwrap().1.iter().map(|r| r.title.clone()).collect() };
    assert!(in_group("work").contains(&"e".to_string()) && in_group("home").contains(&"e".to_string()));
    assert_eq!(in_group("untagged"), ["f"]);
    let c = facet_counts(&rows);
    assert_eq!(c.tags["work"], 3);
    assert_eq!(c.states["TODO"], 3);
}

#[test]
fn done_hidden_unless_shown() {
    let s = view_src();
    let hide = Filter { only_todo: false, ..Filter::default() };
    assert!(!titles(&all(&s, &hide)).contains(&"c"));
    let show = Filter { only_todo: false, include_done: true, ..Filter::default() };
    assert!(titles(&all(&s, &show)).contains(&"c"));
    let rows = all(&s, &show);
    assert_eq!(saved_view_count(&rows, SavedViewKind::Someday), 1);
    assert_eq!(saved_view_count(&rows, SavedViewKind::NextUp), 1);
    assert_eq!(saved_view_count(&rows, SavedViewKind::Waiting), 1);
}

#[test]
fn when_overdue_today_and_no_date() {
    let s = view_src();
    let w = |when| Filter { when, today: TODAY, ..filter() };
    assert_eq!(titles(&all(&s, &w(When::Overdue))), ["a"]);
    assert_eq!(titles(&all(&s, &w(When::Today))), ["d"]);
    assert_eq!(titles(&all(&s, &w(When::NoDate))), ["b", "e", "f"]);
    let rows = all(&s, &filter());
    assert_eq!(saved_view_count(&rows, SavedViewKind::Unscheduled), 1);
}
