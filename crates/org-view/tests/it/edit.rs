use org_core::{apply_splices, Defaults, Document, Splice};
use org_core::Startup;
use org_view::{classify, InitialFold, LineKind, Lines, LinesChange, Row, RowKind, RowsChange, Styler, View};

fn d() -> Defaults {
    Defaults::default()
}

fn parse(t: &str) -> Document {
    Document::parse(t.to_string(), &d())
}

fn sp(from: usize, to: usize, insert: &str) -> Splice {
    Splice { from, to, insert: insert.to_string() }
}

/// One edit through `Document::edit` and `Lines::apply`, checked against `classify`.
fn edit(doc: &mut Document, lines: &mut Lines, s: &[Splice]) -> LinesChange {
    let expect = apply_splices(&doc.text, s);
    let r = doc.edit(s, &d());
    assert_eq!(doc.text, expect);
    let lc = lines.apply(doc, &r);
    assert_eq!(*lines, classify(doc), "edit {s:?}");
    lc
}

#[test]
fn char_in_body_changes_one_line() {
    let mut doc = parse("* A\nbody\n* B\n");
    let mut lines = classify(&doc);
    let lc = edit(&mut doc, &mut lines, &[sp(5, 5, "x")]);
    assert_eq!(lc, LinesChange { old: 0..2, new_len: 2 });
    assert_eq!(lines.lines[2].start, 10);
}

#[test]
fn new_heading_line_is_heading() {
    let mut doc = parse("* A\nbody\n* B\n");
    let mut lines = classify(&doc);
    edit(&mut doc, &mut lines, &[sp(4, 4, "* ")]);
    assert_eq!(lines.lines[1].kind, LineKind::Heading(1));
    assert_eq!(lines.lines[2].kind, LineKind::Heading(2));
}

#[test]
fn block_opened_mid_section() {
    let mut doc = parse("* A\none\ntwo\n#+end_src\n* B\nz\n");
    let mut lines = classify(&doc);
    edit(&mut doc, &mut lines, &[sp(8, 8, "#+begin_src\n")]);
    let k: Vec<LineKind> = lines.lines.iter().map(|l| l.kind).collect();
    use org_view::BlockKind::Src;
    assert_eq!(
        k,
        vec![
            LineKind::Heading(0),
            LineKind::Text,
            LineKind::BlockBegin(Src),
            LineKind::BlockBody(Src),
            LineKind::BlockEnd(Src),
            LineKind::Heading(1),
            LineKind::Text
        ]
    );
}

fn run_oracle(start: String, n: usize, seed: u64) {
    let mut doc = parse(&start);
    let mut lines = classify(&doc);
    let mut state = seed;
    for _ in 0..n {
        let (range, insert) = org_fixtures::random_edit(&doc.text, &mut state);
        let s = [sp(range.start, range.end, &insert)];
        edit(&mut doc, &mut lines, &s);
        if doc.text.len() > 4 * start.len().max(1000) {
            doc = parse(&start);
            lines = classify(&doc);
        }
    }
}

#[test]
fn lines_oracle_random_edits() {
    for (_, text) in org_fixtures::edge_cases() {
        run_oracle(text, 200, 7);
    }
    run_oracle(org_fixtures::journal(60_000, 3), 200, 7);
}

#[test]
#[ignore]
fn lines_oracle_random_edits_long() {
    run_oracle(org_fixtures::journal(400_000, 11), 5_000, 7);
}

#[test]
fn styler_restyles_after_edit() {
    let mut doc = parse("hello\n* B\n");
    let mut lines = classify(&doc);
    let mut styler = Styler::new();
    let row = Row { line: 0, kind: RowKind::Line };
    assert_eq!(styler.line(&doc, &lines, &row, None).text, "hello");
    let r = doc.edit(&[sp(0, 0, "x")], &d());
    let lc = lines.apply(&doc, &r);
    styler.apply_edit(&lc, r.full);
    assert_eq!(styler.line(&doc, &lines, &row, None).text, "xhello");
}

fn show_all(doc: &Document, lines: &Lines) -> View {
    View::new(doc, lines, InitialFold::Startup(Startup::ShowAll))
}

/// One edit through `Document::edit`, `Lines::apply` and `View::apply_edit`, checked against a fresh view.
fn vedit(doc: &mut Document, lines: &mut Lines, view: &mut View, s: &[Splice]) -> (org_core::Reparse, RowsChange) {
    let r = doc.edit(s, &d());
    let lc = lines.apply(doc, &r);
    assert_eq!(*lines, classify(doc), "edit {s:?}");
    let rc = view.apply_edit(doc, lines, s, &r, &lc);
    if view.narrowed().is_none() {
        let fresh = View::new(doc, lines, InitialFold::Remembered(view.remember()));
        assert_eq!(view.rows(), fresh.rows(), "edit {s:?}");
    }
    (r, rc)
}

#[test]
fn char_in_body_rebuilds_one_row() {
    let mut doc = parse("* A\nbody\n* B\n");
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    let (_, rc) = vedit(&mut doc, &mut lines, &mut view, &[sp(5, 5, "x")]);
    // The re-scanned region is the whole section of `* A` (lines 0..2).
    assert_eq!(rc, RowsChange { old: 0..2, new_len: 2 });
    assert_eq!(view.rows().len(), 3);
}

#[test]
fn new_heading_is_shown() {
    let mut doc = parse("* A\nbody\n* B\n");
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    vedit(&mut doc, &mut lines, &mut view, &[sp(4, 4, "* ")]);
    assert_eq!(lines.lines[1].kind, LineKind::Heading(1));
    assert_eq!(view.rows().len(), 3);
    assert_eq!(view.rows()[1], Row { line: 1, kind: RowKind::Line });
}

#[test]
fn folded_heading_keeps_fold_after_title_edit() {
    let mut doc = parse("* A\n* B\nbody\n* C\n");
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    view.cycle_local(&doc, &lines, 4).unwrap();
    assert_eq!(view.rows()[1].kind, RowKind::FoldedHeading);
    vedit(&mut doc, &mut lines, &mut view, &[sp(6, 6, "x")]);
    assert_eq!(view.rows()[1], Row { line: 1, kind: RowKind::FoldedHeading });
}

#[test]
fn open_drawer_shifts() {
    let mut doc = parse("* A\n* B\n:LOGBOOK:\n- x\n:END:\n");
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    view.cycle_local(&doc, &lines, 8).unwrap();
    assert_eq!(view.remember().open_drawers, vec![2]);
    vedit(&mut doc, &mut lines, &mut view, &[sp(3, 3, "\nnew")]);
    assert_eq!(view.remember().open_drawers, vec![3]);
    assert!(view.rows().iter().any(|r| r.line == 4 && r.kind == RowKind::Line));
}

#[test]
fn narrow_follows_root() {
    let mut doc = parse("* A\n* B\nbody\n* C\n");
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    view.narrow_to_subtree(&doc, &lines, 4).unwrap();
    assert_eq!(view.narrowed(), Some(4..13));
    assert_eq!(view.narrow_root(), Some(1));
    vedit(&mut doc, &mut lines, &mut view, &[sp(8, 8, "more\n")]);
    assert_eq!(view.narrowed(), Some(4..18));
    assert_eq!(view.narrow_root(), Some(1));
    vedit(&mut doc, &mut lines, &mut view, &[sp(4, 8, "")]);
    assert_eq!(view.narrowed(), None);
    assert_eq!(view.narrow_root(), None);
    let fresh = View::new(&doc, &lines, InitialFold::Remembered(view.remember()));
    assert_eq!(view.rows(), fresh.rows());
}

#[test]
fn full_reparse_keeps_locals() {
    let mut doc = parse("* A\n* B\nb\n* C\n");
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    view.cycle_local(&doc, &lines, 4).unwrap();
    let before = view.remember().locals;
    let (r, _) = vedit(&mut doc, &mut lines, &mut view, &[sp(0, 0, "#+TODO: X | Y\n")]);
    assert!(r.full);
    assert_eq!(view.remember().locals, before);
}

fn run_view_oracle(start: String, n: usize, seed: u64) {
    let mut doc = parse(&start);
    let mut lines = classify(&doc);
    let mut view = show_all(&doc, &lines);
    let mut state = seed;
    let mut pick = seed ^ 0x9e37_79b9;
    for _ in 0..n {
        pick = pick.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let heads = &doc.outline.headlines;
        if !heads.is_empty() {
            let at = heads[(pick >> 33) as usize % heads.len()].line_start;
            view.cycle_local(&doc, &lines, at);
        }
        let (range, insert) = org_fixtures::random_edit(&doc.text, &mut state);
        let s = [sp(range.start, range.end, &insert)];
        vedit(&mut doc, &mut lines, &mut view, &s);
        if doc.text.len() > 4 * start.len().max(1000) {
            doc = parse(&start);
            lines = classify(&doc);
            view = show_all(&doc, &lines);
        }
    }
}

#[test]
fn view_oracle_random_edits() {
    for (_, text) in org_fixtures::edge_cases() {
        run_view_oracle(text, 200, 7);
    }
    run_view_oracle(org_fixtures::journal(60_000, 3), 200, 7);
}

#[test]
#[ignore]
fn view_oracle_random_edits_long() {
    run_view_oracle(org_fixtures::journal(400_000, 11), 5_000, 7);
}
