//! Release-mode budgets: `cargo test --release -p org-view -- --ignored`.
use org_core::{Defaults, Document, Startup};
use org_view::{classify, DisplayOptions, InitialFold, Styler, View};
use std::time::Instant;

fn median_ms(mut f: impl FnMut() -> f64) -> f64 {
    let mut v: Vec<f64> = (0..20).map(|_| f()).collect();
    v.sort_by(f64::total_cmp);
    v[10]
}

fn timed<R>(f: impl FnOnce() -> R) -> (f64, R) {
    let t = Instant::now();
    let r = f();
    (t.elapsed().as_secs_f64() * 1e3, r)
}

const RENDERED: DisplayOptions = DisplayOptions { hide_stars: true, show_markup: false };

fn both() -> [DisplayOptions; 2] {
    [DisplayOptions::default(), RENDERED]
}

struct Fx {
    doc: Document,
    lines: org_view::Lines,
    view: View,
}

fn fx(text: String) -> Fx {
    let doc = Document::parse(text, &Defaults::default());
    let lines = classify(&doc);
    let view = View::new(&doc, &lines, InitialFold::Startup(Startup::ShowAll));
    Fx { doc, lines, view }
}

/// Styles 60 rows from the middle with a fresh (cold) styler.
fn cold_viewport(f: &Fx, o: DisplayOptions) -> f64 {
    let mid = f.view.rows().len() / 2;
    let rows: Vec<_> = f.view.rows()[mid..(mid + 60).min(f.view.rows().len())].to_vec();
    let mut st = Styler::with_options(o);
    timed(|| {
        for r in &rows {
            std::hint::black_box(st.line(&f.doc, &f.lines, r, None));
        }
    })
    .0
}

/// Moves the caret onto `row` (two lines invalidated, then restyled with point), after a styled warm-up.
fn caret_move(f: &Fx, o: DisplayOptions, from: usize, to: usize, rows: std::ops::Range<usize>) -> f64 {
    let mut st = Styler::with_options(o);
    let all = f.view.rows();
    for r in &all[rows.clone()] {
        st.line(&f.doc, &f.lines, r, None);
    }
    let (rf, rt) = (all[from], all[to]);
    let p = f.lines.lines[rt.line].start;
    timed(|| {
        st.invalidate_lines(rf.line..rf.line + 1);
        st.invalidate_lines(rt.line..rt.line + 1);
        std::hint::black_box(st.line(&f.doc, &f.lines, &rf, None));
        std::hint::black_box(st.line(&f.doc, &f.lines, &rt, Some(p)));
    })
    .0
}

#[test]
#[ignore]
fn classify_budget() {
    let doc = Document::parse(org_fixtures::journal(3_500_000, 7), &Defaults::default());
    let m = median_ms(|| timed(|| std::hint::black_box(classify(&doc))).0);
    eprintln!("classify {m:.2} ms");
    assert!(m < 40.0, "classify {m:.2} ms");
}

#[test]
#[ignore]
fn global_cycle_budget() {
    let mut f = fx(org_fixtures::journal(3_500_000, 7));
    let (doc, lines) = (&f.doc, &f.lines);
    let view = &mut f.view;
    let m = median_ms(|| timed(|| std::hint::black_box(view.cycle_global(doc, lines))).0);
    eprintln!("global cycle {m:.2} ms");
    assert!(m < 30.0, "global cycle {m:.2} ms");
}

#[test]
#[ignore]
fn viewport_budget() {
    let f = fx(org_fixtures::journal(3_500_000, 7));
    for o in both() {
        let m = median_ms(|| cold_viewport(&f, o));
        eprintln!("viewport {o:?} {m:.2} ms");
        assert!(m < 8.0, "viewport {o:?} {m:.2} ms");
    }
}

#[test]
#[ignore]
fn huge_section_viewport_budget() {
    let f = fx(org_fixtures::big_section(655_000, 1));
    let n = f.view.rows().len();
    for o in both() {
        let m = median_ms(|| cold_viewport(&f, o));
        eprintln!("huge section viewport {o:?} {m:.2} ms");
        assert!(m < 8.0, "huge section viewport {o:?} {m:.2} ms");
        let mid = n / 2;
        let c = median_ms(|| caret_move(&f, o, mid, mid + 1, mid..(mid + 60).min(n)));
        eprintln!("huge section caret move {o:?} {c:.3} ms");
        assert!(c < 2.0, "huge section caret move {o:?} {c:.3} ms");
    }
}

#[test]
#[ignore]
fn long_line_viewport_budget() {
    let f = fx(org_fixtures::long_line(80_000));
    let n = f.view.rows().len();
    assert!(n >= 2);
    let last = n - 1;
    for o in both() {
        let cold = median_ms(|| {
            let mut st = Styler::with_options(o);
            let r = f.view.rows()[last];
            timed(|| std::hint::black_box(st.line(&f.doc, &f.lines, &r, None))).0
        });
        eprintln!("long line cold {o:?} {cold:.2} ms");
        assert!(cold < 8.0, "long line cold {o:?} {cold:.2} ms");
        let c = median_ms(|| caret_move(&f, o, last, last, last..n));
        eprintln!("long line caret move {o:?} {c:.2} ms");
        assert!(c < 4.0, "long line caret move {o:?} {c:.2} ms");
    }
}

/// `edit` + `Lines::apply` + `View::apply_edit` of `insert` at a body line in the middle, median of 20.
fn apply_edit_ms(insert: &str) -> f64 {
    use org_core::Splice;
    let mut f = fx(org_fixtures::journal(3_500_000, 7));
    let mid = f.lines.lines.len() / 2;
    let at = (mid..).find(|&i| f.lines.lines[i].kind == org_view::LineKind::Text).unwrap();
    let off = f.lines.lines[at].start + 1;
    let defaults = Defaults::default();
    let m = median_ms(|| {
        let s = [Splice { from: off, to: off, insert: insert.to_string() }];
        timed(|| {
            let r = f.doc.edit(&s, &defaults);
            let lc = f.lines.apply(&f.doc, &r);
            std::hint::black_box(f.view.apply_edit(&f.doc, &f.lines, &s, &r, &lc));
        })
        .0
    });
    assert_eq!(f.lines, classify(&f.doc));
    m
}

#[test]
#[ignore]
fn apply_body_char_budget() {
    let m = apply_edit_ms("x");
    eprintln!("apply body char {m:.2} ms");
    assert!(m < 3.0, "apply body char {m:.2} ms");
}

#[test]
#[ignore]
fn apply_enter_budget() {
    let m = apply_edit_ms("\n");
    eprintln!("apply enter {m:.2} ms");
    assert!(m < 5.0, "apply enter {m:.2} ms");
}

#[test]
#[ignore]
fn apply_new_heading_budget() {
    let m = apply_edit_ms("\n* x\n");
    eprintln!("apply new heading {m:.2} ms");
    assert!(m < 10.0, "apply new heading {m:.2} ms");
}
