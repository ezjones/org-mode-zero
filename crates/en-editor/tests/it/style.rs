use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    hsla, point, px, size, AppContext as _, Bounds, Entity, FontWeight, Hsla, TestAppContext, WindowBounds,
    WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{DisplayOptions, Face, InitialFold};

const CHIP: Hsla = Hsla { h: 0.5, s: 0.5, l: 0.5, a: 1. };

fn faces(f: Face) -> (Hsla, Option<Hsla>, FontWeight, bool) {
    let chip = matches!(f, Face::Todo | Face::Priority | Face::Tag | Face::Block | Face::Table);
    (gpui_kit::black(), chip.then_some(CHIP), FontWeight::NORMAL, matches!(f, Face::Block | Face::Table))
}

fn theme() -> EditorTheme {
    EditorTheme {
        text_font: "Test".into(),
        mono_font: "Test".into(),
        size: px(16.),
        line_height: px(20.),
        fg: gpui_kit::black(),
        bg: gpui_kit::white(),
        faces: std::rc::Rc::new(faces),
        heading_colors: [gpui_kit::black(); 8],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
    }
}

fn open(cx: &mut TestAppContext, text: &str) -> Entity<OrgEditor> {
    cx.update(gpui_kit::init);
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))))),
        ..Default::default()
    };
    let (_, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(Startup::ShowAll), theme(), cx))
            })
        })
        .expect("open window");
    cx.run_until_parked();
    ed
}

#[gpui_kit::test]
fn heading_chips_are_painted(cx: &mut TestAppContext) {
    let ed = open(cx, "** TODO [#A] Title :x:y:\n");
    let (quads, rows) = ed.read_with(cx, |e, _| (e.drawn_quads(), e.drawn_rows()));
    let on0: Vec<_> = quads.iter().filter(|q| q.0 == 0).collect();
    assert_eq!(on0.len(), 4, "{quads:?}");
    let x0 = rows[0].origin.x;
    let todo = on0.iter().map(|q| q.1).min_by(|a, b| a.origin.x.partial_cmp(&b.origin.x).unwrap()).unwrap();
    let want = 0.6 * 16. * 3.;
    assert!((f32::from(todo.origin.x - x0) - want).abs() < 0.5, "todo at {:?}, want {want}", todo.origin.x - x0);
}

#[gpui_kit::test]
fn block_rows_have_background(cx: &mut TestAppContext) {
    let ed = open(cx, "#+BEGIN_SRC rust\nlet x = 1;\n#+END_SRC\n");
    let (quads, rows) = ed.read_with(cx, |e, _| (e.drawn_quads(), e.drawn_rows()));
    assert_eq!(rows.len(), 3);
    for r in 0..3 {
        let q: Vec<_> = quads.iter().filter(|q| q.0 == r).collect();
        assert_eq!(q.len(), 1, "row {r}: {quads:?}");
        assert!((f32::from(q[0].1.size.width) - 532.).abs() < 0.5, "row {r} not column width: {:?}", q[0].1);
        assert!((f32::from(q[0].1.origin.x) - 34.).abs() < 0.5);
    }
}

#[gpui_kit::test]
fn caret_is_painted_on_point_row(cx: &mut TestAppContext) {
    let ed = open(cx, "one\ntwo words\nthree\n");
    // Put point at "words": raw offset 4 + 4.
    ed.update(cx, |e, cx| e.set_point(8, cx));
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
    let (carets, rows) = ed.read_with(cx, |e, _| (e.drawn_carets(), e.drawn_rows()));
    assert_eq!(carets.len(), 1, "{carets:?}");
    let (row, b) = carets[0];
    assert_eq!(row, 1);
    assert!((f32::from(b.size.width) - 2.).abs() < 0.01);
    let want = f32::from(rows[1].origin.x) + 0.6 * 16. * 4.;
    assert!((f32::from(b.origin.x) - want).abs() < 0.5, "caret x {:?}, want {want}", b.origin.x);
    assert!(f32::from(b.origin.y - rows[1].origin.y).abs() < 0.5);
    let _ = hsla;
}

#[gpui_kit::test]
fn heading_rows_scale_by_level(cx: &mut TestAppContext) {
    let ed = open(cx, "* A\na body\n** A1\nx\n");
    let rendered = DisplayOptions { hide_stars: true, show_markup: false };
    ed.update(cx, |e, cx| e.set_display(rendered, cx));
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
    let ys = |cx: &TestAppContext| -> Vec<f32> {
        let rows = ed.read_with(cx, |e, _| e.drawn_rows());
        assert_eq!(rows.len(), 4, "{rows:?}");
        rows.windows(2).map(|w| f32::from(w[1].origin.y - w[0].origin.y)).collect()
    };
    let d = ys(cx);
    let want = [1.6 * 20., 20., 1.35 * 20.];
    for (g, w) in d.iter().zip(want) {
        assert!((g - w).abs() < 0.5, "deltas {d:?}, want {want:?}");
    }
    let markup = DisplayOptions { hide_stars: false, show_markup: true };
    ed.update(cx, |e, cx| e.set_display(markup, cx));
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
    let d = ys(cx);
    assert!(d.iter().all(|g| (g - 20.).abs() < 0.5), "show markup keeps body size: {d:?}");
}

#[gpui_kit::test]
fn caret_on_rendered_heading_does_not_shift_text(cx: &mut TestAppContext) {
    let ed = open(cx, "* A1\nbody\n");
    let rendered = DisplayOptions { hide_stars: true, show_markup: false };
    ed.update(cx, |e, cx| e.set_display(rendered, cx));
    ed.update(cx, |e, cx| e.set_point(7, cx)); // in the body
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
    let before = ed.read_with(cx, |e, _| e.drawn_rows()[0].clone());
    assert!(before.text.starts_with("A1"), "{:?}", before.text);
    // Onto the heading: line start, inside the stars, title start, line end.
    for p in [0, 1, 2, 4] {
        ed.update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
        cx.update(|cx| cx.refresh_windows());
        cx.run_until_parked();
        let (row, carets) = ed.read_with(cx, |e, _| (e.drawn_rows()[0].clone(), e.drawn_carets()));
        assert_eq!(row.text, before.text, "p={p}");
        assert_eq!(row.origin.x, before.origin.x, "p={p}");
        assert_eq!(carets.len(), 1, "p={p} {carets:?}");
        if p <= 2 {
            // Hidden raw offsets draw at display 0: the caret sits at the row origin.
            assert!((f32::from(carets[0].1.origin.x - row.origin.x)).abs() < 0.5, "p={p} {carets:?}");
        }
    }
}

#[gpui_kit::test]
fn set_theme_restyles(cx: &mut TestAppContext) {
    let ed = open(cx, "** TODO [#A] Title :x:y:\n");
    let before = ed.read_with(cx, |e, _| e.drawn_quads().iter().filter(|q| q.0 == 0).count());
    assert_eq!(before, 4);
    // A theme whose faces carry no chip backgrounds, with a taller line.
    let mut t = theme();
    t.faces = std::rc::Rc::new(|_| (gpui_kit::black(), None, FontWeight::NORMAL, false));
    t.line_height = px(40.);
    ed.update(cx, |e, cx| e.set_theme(t, cx));
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
    let quads = ed.read_with(cx, |e, _| e.drawn_quads());
    assert_eq!(quads.iter().filter(|q| q.0 == 0).count(), 0, "{quads:?}");
}

#[test]
fn heading_colours_cycle_after_eight() {
    use gpui_kit::hsla;
    let mut t = theme();
    t.heading_colors = std::array::from_fn(|i| hsla(i as f32 / 10., 1., 0.5, 1.));
    assert_eq!(t.heading(9).1, t.heading(1).1);
    assert_eq!(t.heading(8).1, t.heading_colors[7]);
    assert_eq!(t.heading(0).1, t.heading_colors[0]);
}
