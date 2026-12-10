use en_app::filter::Filter;
use en_app::sidebar_drag::*;
use en_app::sidebar_rows::{Row, RowKind};
use std::path::PathBuf;

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}
fn folder(rel: &str, depth: usize) -> Row {
    Row { key: format!("dir:{rel}"), kind: RowKind::Folder { rel: p(rel), top: depth == 0 }, depth, label: rel.into(), has_children: true, open: true, count: None, style: None }
}
fn file(rel: &str, depth: usize) -> Row {
    Row { key: format!("file:{rel}"), kind: RowKind::File { rel: p(rel) }, depth, label: rel.into(), has_children: true, open: true, count: None, style: None }
}
fn head(rel: &str, offset: usize, level: usize, depth: usize) -> Row {
    Row { key: format!("h:{rel}:{offset}"), kind: RowKind::Heading { rel: p(rel), offset, level, todo: None }, depth, label: "h".into(), has_children: false, open: false, count: None, style: None }
}
fn at(index: usize, frac: f32) -> Pointer {
    Pointer::Row { index, frac }
}

// 0 a.org
// 1   * A (0)
// 2     ** A1 (10)
// 3     ** A2 (20)
// 4   * B (30)
// 5 b.org
// 6   * C (0)
fn rows() -> Vec<Row> {
    vec![
        file("a.org", 0),
        head("a.org", 0, 1, 1),
        head("a.org", 10, 2, 2),
        head("a.org", 20, 2, 2),
        head("a.org", 30, 1, 1),
        file("b.org", 0),
        head("b.org", 0, 1, 1),
    ]
}

fn plan(rel: &str, offset: usize, to: HeadingDrop, mark: Mark) -> Option<DropPlan> {
    Some(DropPlan { action: DropAction::MoveHeading { rel: p(rel), offset, to }, mark })
}

#[test]
fn heading_top_middle_bottom() {
    let r = rows();
    let from = "h:a.org:30"; // B
    // Another file's heading C (row 6).
    assert_eq!(resolve(&r, from, at(6, 0.1)), plan("a.org", 30, HeadingDrop::Before { rel: p("b.org"), offset: 0 }, Mark::Line { boundary: 6, depth: 1 }));
    assert_eq!(resolve(&r, from, at(6, 0.5)), plan("a.org", 30, HeadingDrop::Into { rel: p("b.org"), offset: 0 }, Mark::Into { row: 6 }));
    assert_eq!(resolve(&r, from, at(6, 0.9)), plan("a.org", 30, HeadingDrop::After { rel: p("b.org"), offset: 0 }, Mark::Line { boundary: 7, depth: 1 }));
    // Same file: A (row 1) has a visible subtree of rows 2 and 3, so After sits at boundary 4.
    assert_eq!(resolve(&r, from, at(1, 0.1)), plan("a.org", 30, HeadingDrop::Before { rel: p("a.org"), offset: 0 }, Mark::Line { boundary: 1, depth: 1 }));
    assert_eq!(resolve(&r, from, at(1, 0.5)), plan("a.org", 30, HeadingDrop::Into { rel: p("a.org"), offset: 0 }, Mark::Into { row: 1 }));
    assert_eq!(resolve(&r, from, at(1, 0.9)), plan("a.org", 30, HeadingDrop::After { rel: p("a.org"), offset: 0 }, Mark::Line { boundary: 4, depth: 1 }));
    // Zone edges: 0.25 and 0.75 are middle.
    assert!(matches!(resolve(&r, from, at(6, 0.25)).unwrap().mark, Mark::Into { .. }));
    assert!(matches!(resolve(&r, from, at(6, 0.75)).unwrap().mark, Mark::Into { .. }));
    // A deeper row's line is indented to its depth.
    assert_eq!(resolve(&r, from, at(2, 0.1)).unwrap().mark, Mark::Line { boundary: 2, depth: 2 });
}

#[test]
fn heading_on_itself_or_descendant_is_none() {
    let r = rows();
    for frac in [0.1, 0.5, 0.9] {
        assert_eq!(resolve(&r, "h:a.org:0", at(1, frac)), None);
        assert_eq!(resolve(&r, "h:a.org:0", at(2, frac)), None);
        assert_eq!(resolve(&r, "h:a.org:0", at(3, frac)), None);
    }
    assert!(resolve(&r, "h:a.org:0", at(4, 0.5)).is_some());
    assert_eq!(resolve(&r, "h:a.org:0", Pointer::Nothing), None);
    assert_eq!(resolve(&r, "h:a.org:0", Pointer::Below), None);
    assert_eq!(resolve(&r, "h:gone:0", at(4, 0.5)), None);
}

#[test]
fn heading_on_file_row_is_file_top() {
    let r = rows();
    for frac in [0.1, 0.5, 0.9] {
        assert_eq!(resolve(&r, "h:a.org:30", at(5, frac)), plan("a.org", 30, HeadingDrop::FileTop { rel: p("b.org") }, Mark::Into { row: 5 }));
    }
}

#[test]
fn heading_on_folder_row_is_none() {
    let mut r = vec![folder("d", 0)];
    r.extend(rows().into_iter().map(|mut x| {
        x.depth += 1;
        x
    }));
    for frac in [0.1, 0.5, 0.9] {
        assert_eq!(resolve(&r, "h:a.org:30", at(0, frac)), None);
    }
}

#[test]
fn file_on_folder_is_move_file() {
    let r = vec![folder("d", 0), file("d/x.org", 1), folder("e", 0), file("e/y.org", 1), file("top.org", 0)];
    for frac in [0.1, 0.5, 0.9] {
        assert_eq!(
            resolve(&r, "file:d/x.org", at(2, frac)),
            Some(DropPlan { action: DropAction::MoveFile { rel: p("d/x.org"), to_dir: p("e") }, mark: Mark::Into { row: 2 } })
        );
        assert_eq!(
            resolve(&r, "file:top.org", at(0, frac)),
            Some(DropPlan { action: DropAction::MoveFile { rel: p("top.org"), to_dir: p("d") }, mark: Mark::Into { row: 0 } })
        );
        // Its own folder.
        assert_eq!(resolve(&r, "file:d/x.org", at(0, frac)), None);
    }
}

#[test]
fn file_below_rows_is_root() {
    let r = vec![folder("d", 0), file("d/x.org", 1), file("top.org", 0)];
    assert_eq!(
        resolve(&r, "file:d/x.org", Pointer::Below),
        Some(DropPlan { action: DropAction::MoveFile { rel: p("d/x.org"), to_dir: PathBuf::new() }, mark: Mark::Line { boundary: 3, depth: 0 } })
    );
    assert_eq!(resolve(&r, "file:top.org", Pointer::Below), None);
    assert_eq!(resolve(&r, "file:d/x.org", Pointer::Nothing), None);
}

#[test]
fn file_on_file_row_is_none() {
    let r = vec![file("a.org", 0), head("a.org", 0, 1, 1), file("b.org", 0)];
    for frac in [0.1, 0.5, 0.9] {
        assert_eq!(resolve(&r, "file:a.org", at(2, frac)), None);
        assert_eq!(resolve(&r, "file:a.org", at(1, frac)), None);
    }
}

#[test]
fn folders_not_draggable() {
    let r = vec![folder("d", 0), file("d/x.org", 1), head("d/x.org", 0, 1, 2)];
    let f = Filter::default();
    assert!(!can_drag(&r, "dir:d", &f));
    assert!(can_drag(&r, "file:d/x.org", &f));
    assert!(can_drag(&r, "h:d/x.org:0", &f));
    assert!(!can_drag(&r, "file:gone.org", &f));
    assert_eq!(resolve(&r, "dir:d", Pointer::Below), None);
}

#[test]
fn filter_disables_drag() {
    let r = rows();
    let mut f = Filter::default();
    f.text = "a".into();
    assert!(!can_drag(&r, "h:a.org:30", &f));
    let mut f = Filter::default();
    f.chips.insert("TODO".into());
    assert!(!can_drag(&r, "file:a.org", &f));
}
