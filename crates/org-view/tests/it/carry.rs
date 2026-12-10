use org_core::{Defaults, Document};
use org_view::{carry_folds, carry_point, classify, InitialFold, Local, Remembered, View};

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

#[test]
fn carry_folds_by_path() {
    let old = doc("* A\n** A1\n* B\n");
    let ol = classify(&old);
    let ov = View::new(
        &old,
        &ol,
        InitialFold::Remembered(Remembered {
            locals: vec![Local::Subtree, Local::Subtree, Local::Folded],
            open_drawers: vec![],
        }),
    );
    let new = doc("* Z\n* A\n** A1\n* B\n");
    let nl = classify(&new);
    let InitialFold::Remembered(r) = carry_folds(&old, &ov, &new, &nl) else { panic!("not remembered") };
    assert_eq!(r.locals, [Local::Folded, Local::Subtree, Local::Subtree, Local::Folded]);
    assert!(r.open_drawers.is_empty());
}

#[test]
fn carry_point_by_heading() {
    let old = doc("* A\n* B\nbody\n");
    let p = old.text.find("* B").unwrap() + 2;
    let new = doc("* Z\n* A\n* B\nbody\n");
    assert_eq!(carry_point(&old, p, &new), new.text.find("* B").unwrap() + 2);
    // `* B` gone: clamped to the new text.
    let gone = doc("* A\n");
    assert_eq!(carry_point(&old, p, &gone), gone.text.len());
}

#[test]
fn carry_point_char_boundary() {
    let old = doc("* Q\nabc\n");
    let new = doc("\u{e9}\u{20ac}\u{e9}\n"); // bytes: e9 0..2, euro 2..5, e9 5..7
    assert_eq!(carry_point(&old, 3, &new), 2); // 3 is inside the euro sign
    assert_eq!(carry_point(&old, 100, &new), new.text.len());
}
