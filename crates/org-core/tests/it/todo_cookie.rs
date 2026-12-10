use org_core::*;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 10, minute: 0 };

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
fn to(t: &str, idx: usize, kw: Option<&str>) -> String {
    let d = doc(t);
    let how = TodoHow::To(kw.map(str::to_string));
    let r = set_todo(&d, idx, kw, &how, &NOW, None).unwrap();
    apply_splices(t, &r.splices)
}

#[test]
fn todo_change_updates_parent_cookie() {
    let t = "* P [0/2]\n** TODO a\n** TODO b\n";
    assert_eq!(to(t, 1, Some("DONE")), "* P [1/2]\n** DONE a\n** TODO b\n");
    let t = "* P [0%]\n** TODO a\n** TODO b\n";
    assert_eq!(to(t, 1, Some("DONE")), "* P [50%]\n** DONE a\n** TODO b\n");
}

#[test]
fn cycle_updates_parent_cookie() {
    let t = "* P [0/1]\n** TODO a\n";
    let d = doc(t);
    let idx = 1;
    let c = d.outline.headlines[idx].line_start + 3;
    let r = cycle_todo(&d, c).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "* P [1/1]\n** DONE a\n");
}

#[test]
fn done_to_todo_reverts() {
    let t = "* P [1/2]\n** DONE a\n** TODO b\n";
    assert_eq!(to(t, 1, Some("TODO")), "* P [0/2]\n** TODO a\n** TODO b\n");
}

#[test]
fn no_cookie_no_change() {
    let t = "* P\n** TODO a\n** TODO b\n";
    assert_eq!(to(t, 1, Some("DONE")), "* P\n** DONE a\n** TODO b\n");
    let d = doc(t);
    assert_eq!(set_todo(&d, 1, Some("DONE"), &TodoHow::To(Some("DONE".into())), &NOW, None).unwrap().splices.len(), 1);
}

#[test]
fn top_level_heading_has_no_parent() {
    let t = "* TODO a [0/1]\n** TODO b\n";
    assert_eq!(to(t, 0, Some("DONE")), "* DONE a [0/1]\n** TODO b\n");
}

#[test]
fn only_the_parent_not_the_grandparent() {
    let t = "* A [0/1]\n** B [0/1]\n*** TODO c\n";
    assert_eq!(to(t, 2, Some("DONE")), "* A [0/1]\n** B [1/1]\n*** DONE c\n");
}

/// Plan 7 task 6 changes this plan 4 test on purpose: a repeating child marked DONE goes back to TODO (Org's
/// `todo_done_repeating_child` golden), so the parent's count does not move.
#[test]
fn repeater_done_child_goes_back_to_todo() {
    let t = "* P [0/1]\n** TODO c\n   SCHEDULED: <2026-11-14 Sat +1w>\n";
    let out = to(t, 1, Some("DONE"));
    assert!(out.starts_with("* P [0/1]\n** TODO c\n   SCHEDULED: <2026-11-21 Sat +1w>\n"), "{out}");
}

#[test]
fn clearing_the_keyword_drops_the_child_from_the_count() {
    let t = "* P [1/2]\n** DONE a\n** TODO b\n";
    assert_eq!(to(t, 1, None), "* P [0/1]\n** a\n** TODO b\n");
}

#[test]
fn parent_cookie_is_before_the_child_splices() {
    let t = "* P [0/1]\n** TODO a\n";
    let d = doc(t);
    let r = set_todo(&d, 1, Some("DONE"), &TodoHow::To(Some("DONE".into())), &NOW, None).unwrap();
    let cookie = r.splices.iter().find(|s| s.insert.starts_with("[1/1")).expect("cookie splice");
    assert!(cookie.to <= d.outline.headlines[0].line_end);
    assert!(r.splices.iter().filter(|s| *s != cookie).all(|s| s.from >= cookie.to));
}

#[test]
fn cookie_outside_a_later_narrowed_range_has_right_offsets() {
    let t = "pre\n* P [0/1]\n** TODO a\n** TODO b\n";
    let d = doc(t);
    let a = d.outline.headlines.iter().position(|h| t[h.line_start..].starts_with("** TODO a")).unwrap();
    let r = set_todo(&d, a, Some("DONE"), &TodoHow::To(Some("DONE".into())), &NOW, None).unwrap();
    let c = r.splices.iter().find(|s| s.insert == "[1/2]").expect("cookie");
    assert_eq!(&t[c.from..c.to], "[0/1]");
    assert_eq!(c.from, 4 + 4);
    let narrowed = d.outline.headlines[a].line_start..t.len();
    assert!(c.from < narrowed.start, "the cookie lies outside the narrowed subtree");
}

fn caret_case(t: &str, idx: usize, kw: &str) {
    let d = doc(t);
    let r = set_todo(&d, idx, Some(kw), &TodoHow::To(Some(kw.into())), &NOW, None).unwrap();
    let out = apply_splices(t, &r.splices);
    let want = doc(&out).outline.headlines[idx].line_start;
    assert_eq!(r.caret, want, "{out:?}");
}

#[test]
fn caret_follows_growing_cookie() {
    caret_case("* P [0%]\n** TODO a\n** TODO b\n", 1, "DONE");
}

#[test]
fn caret_follows_shrinking_cookie() {
    caret_case("* P [100%]\n** DONE a\n** DONE b\n", 1, "TODO");
}

#[test]
fn caret_follows_cookie_on_crlf() {
    caret_case("* P [0%]\r\n** TODO a\r\n** TODO b\r\n", 1, "DONE");
    caret_case("* P [9/10]\r\n** DONE a\r\n", 1, "TODO");
}

#[test]
fn cycle_caret_follows_growing_cookie() {
    let t = "* P [0%]\n** TODO a\n** TODO b\n";
    let d = doc(t);
    let r = cycle_todo(&d, d.outline.headlines[1].line_start).unwrap();
    let out = apply_splices(t, &r.splices);
    assert_eq!(r.caret, doc(&out).outline.headlines[1].line_start);
}
