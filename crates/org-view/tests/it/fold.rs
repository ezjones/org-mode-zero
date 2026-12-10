use org_core::{Defaults, Document, Startup};
use org_view::{classify, InitialFold, Lines, RowKind, RowsChange, View};

const D: &str = "pre\n* A\na body\n:LOGBOOK:\nx\n:END:\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n";

fn setup(text: &str, s: Startup) -> (Document, Lines, View) {
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let lines = classify(&doc);
    let view = View::new(&doc, &lines, InitialFold::Startup(s));
    (doc, lines, view)
}

fn shown(doc: &Document, lines: &Lines, view: &View) -> Vec<String> {
    view.rows()
        .iter()
        .map(|r| {
            let l = &lines.lines[r.line];
            let mut s = doc.text[l.start..l.end].to_string();
            match r.kind {
                RowKind::Line => {}
                RowKind::FoldedHeading => s.push_str(" …"),
                RowKind::FoldedDrawer { entries } => s.push_str(&format!(" [{entries}]")),
            }
            s
        })
        .collect()
}

fn at(doc: &Document, needle: &str) -> usize {
    doc.text.find(needle).unwrap()
}

#[test]
fn overview_initial() {
    let (d, l, v) = setup(D, Startup::Overview);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
}

#[test]
fn tab_children() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1 …", "** A2", "* B …"]
    );
}

#[test]
fn tab_subtree_on_repeat() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1", "a1 body", "*** A1a", "** A2", "* B …"]
    );
}

#[test]
fn tab_folds_when_not_repeated() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    v.note_other_command();
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
}

#[test]
fn no_children_goes_to_subtree() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* B"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B", "b body"]);
}

#[test]
fn empty_entry_no_change() {
    let (d, l, mut v) = setup("* A\n* B\n", Startup::Overview);
    let before = v.clone();
    assert_eq!(v.cycle_local(&d, &l, 0), None);
    assert_eq!(v, before);
}

#[test]
fn global_cycle() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "** A1 …", "*** A1a", "** A2", "* B …"]);
    v.cycle_global(&d, &l);
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1", "a1 body", "*** A1a", "** A2", "* B", "b body"]
    );
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
}

#[test]
fn global_restarts_after_other_command() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    v.cycle_global(&d, &l);
    v.cycle_global(&d, &l);
    v.note_other_command();
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
}

#[test]
fn startup_variants() {
    let (d, l, v) = setup(D, Startup::ShowLevels(2));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "** A1 …", "** A2", "* B …"]);
    let (d, l, v) = setup(D, Startup::ShowEverything);
    assert!(shown(&d, &l, &v).contains(&"x".to_string()));
    let (d, l, v) = setup(D, Startup::Content);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "** A1 …", "*** A1a", "** A2", "* B …"]);
}

#[test]
fn drawer_toggle() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    v.cycle_local(&d, &l, at(&d, ":LOGBOOK:"));
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK:", "x", ":END:", "** A1 …", "** A2", "* B …"]
    );
    v.cycle_local(&d, &l, at(&d, ":LOGBOOK:"));
    assert!(shown(&d, &l, &v).contains(&":LOGBOOK: [1]".to_string()));
}

#[test]
fn caret_lifts_out_of_fold() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    let p = at(&d, "a1 body");
    assert_eq!(v.visible_point(&l, p), p);
    v.cycle_global(&d, &l);
    assert_eq!(v.visible_point(&l, p), at(&d, "* A"));
    assert_eq!(v.row_of_point(&l, p), 1);
}

#[test]
fn narrow_and_widen() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    let before = v.rows().to_vec();
    assert!(v.narrow_to_subtree(&d, &l, at(&d, "a1 body")).is_some());
    assert_eq!(shown(&d, &l, &v), ["** A1", "a1 body", "*** A1a"]);
    assert_eq!(v.narrowed(), Some(at(&d, "** A1")..at(&d, "** A2")));
    assert!(v.widen(&d, &l).is_some());
    assert_eq!(v.rows(), &before[..]);
    assert_eq!(v.narrowed(), None);
    assert_eq!(v.widen(&d, &l), None);
}

#[test]
fn global_cycle_respects_narrowing() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    v.narrow_to_subtree(&d, &l, at(&d, "* A"));
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["* A …"]);
}

#[test]
fn overview_inside_deep_narrowing() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    v.narrow_to_subtree(&d, &l, at(&d, "a1 body"));
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["** A1 …"]);
}

#[test]
fn folds_inside_narrowing_survive_widen() {
    let (d, l, mut v) = setup(D, Startup::ShowAll);
    v.narrow_to_subtree(&d, &l, at(&d, "* A"));
    v.cycle_global(&d, &l);
    v.widen(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B", "b body"]);
}

#[test]
fn reveal_opens_drawer() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    assert!(v.reveal(&d, &l, at(&d, "x\n")).is_some());
    let s = shown(&d, &l, &v);
    assert!(s.contains(&"x".to_string()), "{s:?}");
    assert_eq!(v.reveal(&d, &l, at(&d, "x\n")), None);
}

#[test]
fn rows_change_is_local() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    let ch = v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(ch, Some(RowsChange { old: 1..2, new_len: 5 }));
}

#[test]
fn reveal_unfolds_ancestors() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.reveal(&d, &l, at(&d, "*** A1a"));
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1", "a1 body", "*** A1a", "** A2", "* B …"]
    );
}

#[test]
fn remember_round_trip() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    v.cycle_local(&d, &l, at(&d, ":LOGBOOK:"));
    let w = View::new(&d, &l, InitialFold::Remembered(v.remember()));
    assert_eq!(w.rows(), v.rows());
}

#[test]
fn crlf_and_bom_rows() {
    let (d, l, mut v) = setup("\u{feff}* A\r\nbody\r\n** B\r\n", Startup::Overview);
    assert_eq!(shown(&d, &l, &v), ["* A …"]);
    v.cycle_local(&d, &l, 3);
    assert_eq!(shown(&d, &l, &v), ["* A", "body", "** B"]);
}

#[test]
fn no_headings() {
    let (d, l, mut v) = setup("a\nb\n", Startup::Overview);
    assert_eq!(shown(&d, &l, &v), ["a", "b"]);
    assert_eq!(v.cycle_local(&d, &l, 0), None);
    assert_eq!(v.narrow_to_subtree(&d, &l, 0), None);
    v.cycle_global(&d, &l);
    assert_eq!(shown(&d, &l, &v), ["a", "b"]);
}

#[test]
fn point_on_hidden_line() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    let p = at(&d, "a body");
    assert_eq!(v.row_of_point(&l, p), 1);
    assert_eq!(v.visible_point(&l, p), at(&d, "* A"));
    assert_eq!(v.cycle_local(&d, &l, p), None);
    // after the end of the file
    assert_eq!(v.row_of_point(&l, d.text.len()), 2);
}

use org_view::TabFold;

fn toggled(text: &str, s: Startup) -> (Document, Lines, View) {
    let (d, l, mut v) = setup(text, s);
    v.set_tab_fold(TabFold::Toggle);
    (d, l, v)
}

#[test]
fn toggle_opens_one_level_then_closes() {
    let (d, l, mut v) = toggled(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1 …", "** A2", "* B …"]);
    // A second Tab folds again (org mode would show the subtree).
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
}

#[test]
fn toggle_reopen_keeps_a_childs_open_state() {
    let (d, l, mut v) = toggled(D, Startup::Overview);
    v.cycle_local(&d, &l, at(&d, "* A"));
    v.cycle_local(&d, &l, at(&d, "** A1"));
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1", "a1 body", "*** A1a", "** A2", "* B …"]
    );
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(
        shown(&d, &l, &v),
        ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1", "a1 body", "*** A1a", "** A2", "* B …"]
    );
}

#[test]
fn toggle_on_a_heading_without_body_does_nothing() {
    let (d, l, mut v) = toggled("* E\n* F\nf body\n", Startup::Overview);
    let before = shown(&d, &l, &v);
    assert_eq!(v.cycle_local(&d, &l, at(&d, "* E")), None);
    assert_eq!(shown(&d, &l, &v), before);
}

#[test]
fn toggle_from_contents_closes_then_reopens() {
    let (d, l, mut v) = toggled(D, Startup::Content);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v)[..3], ["pre", "* A", "a body"]);
}

#[test]
fn org_mode_still_cycles_three_states() {
    let (d, l, mut v) = setup(D, Startup::Overview);
    v.set_tab_fold(TabFold::Org);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1 …", "** A2", "* B …"]);
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert!(shown(&d, &l, &v).contains(&"a1 body".to_string()));
    v.cycle_local(&d, &l, at(&d, "* A"));
    assert_eq!(shown(&d, &l, &v), ["pre", "* A …", "* B …"]);
}

#[test]
fn tab_fold_ids_round_trip() {
    assert_eq!(TabFold::default(), TabFold::Toggle);
    for t in [TabFold::Toggle, TabFold::Org] {
        assert_eq!(TabFold::from_id(t.id()), Some(t));
    }
    assert_eq!(TabFold::from_id("x"), None);
}
