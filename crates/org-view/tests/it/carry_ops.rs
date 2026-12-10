use org_core::{move_to, Defaults, Dest, Document, Moved};
use org_view::{classify, InitialFold, Lines, Local, RowKind, View};
use org_core::Startup;

fn d() -> Defaults {
    Defaults::default()
}

fn setup(text: &str) -> (Document, Lines, View) {
    let doc = Document::parse(text.to_string(), &d());
    let lines = classify(&doc);
    let view = View::new(&doc, &lines, InitialFold::Startup(Startup::ShowAll));
    (doc, lines, view)
}

fn shown(doc: &Document, lines: &Lines, view: &View) -> Vec<String> {
    view.rows()
        .iter()
        .map(|r| {
            let l = &lines.lines[r.line];
            let mut s = doc.text[l.start..l.end].trim_end().to_string();
            if matches!(r.kind, RowKind::FoldedHeading) {
                s.push_str(" …");
            }
            s
        })
        .collect()
}

/// Apply `move_to(idx, dest)` through the view, carrying fold state with `set_head_folds`.
fn do_move(doc: &mut Document, lines: &mut Lines, view: &mut View, idx: usize, dest: Dest) {
    let mv = move_to(doc, idx, dest).unwrap();
    let saved: Vec<(Moved, Vec<_>)> = mv.moved.iter().map(|m| (m.clone(), view.head_folds(m.from.clone()))).collect();
    let r = doc.edit(&mv.op.splices, &d());
    let lc = lines.apply(doc, &r);
    view.apply_edit(doc, lines, &mv.op.splices, &r, &lc);
    let sets: Vec<(usize, Vec<_>)> = saved.into_iter().map(|(m, f)| (m.to, f)).collect();
    view.set_head_folds(doc, lines, &sets);
}

#[test]
fn swap_carries_folds() {
    let (mut doc, mut lines, mut view) = setup("* A\nx\n* B\ny\n");
    let a_folded = {
        let mut h = view.head_folds(0..1);
        h[0].local = Local::Folded;
        h
    };
    view.set_head_folds(&doc, &lines, &[(0, a_folded)]);
    assert_eq!(shown(&doc, &lines, &view), ["* A …", "* B", "y"]);
    do_move(&mut doc, &mut lines, &mut view, 0, Dest::After(1));
    assert_eq!(doc.text, "* B\ny\n* A\nx\n");
    assert_eq!(shown(&doc, &lines, &view), ["* B", "y", "* A …"]);
}

#[test]
fn set_head_folds_rebuilds_rows() {
    let (doc, lines, mut view) = setup("* A\nx\n* B\ny\n");
    assert_eq!(shown(&doc, &lines, &view), ["* A", "x", "* B", "y"]);
    let mut h = view.head_folds(1..2);
    h[0].local = Local::Folded;
    let ch = view.set_head_folds(&doc, &lines, &[(1, h)]);
    assert_eq!(shown(&doc, &lines, &view), ["* A", "x", "* B …"]);
    assert!(ch.old.len() != ch.new_len || ch.old.start <= 3);
}

#[test]
fn narrow_survives_child_swap() {
    let (mut doc, mut lines, mut view) = setup("* R\n** C1\nx\n** C2\ny\n* Z\n");
    view.narrow_to_subtree(&doc, &lines, 0).unwrap();
    assert_eq!(view.narrowed(), Some(0..doc.text.find("* Z").unwrap()));
    do_move(&mut doc, &mut lines, &mut view, 1, Dest::After(2));
    assert_eq!(doc.text, "* R\n** C2\ny\n** C1\nx\n* Z\n");
    assert_eq!(view.narrowed(), Some(0..doc.text.find("* Z").unwrap()));
    assert_eq!(shown(&doc, &lines, &view), ["* R", "** C2", "y", "** C1", "x"]);
}
