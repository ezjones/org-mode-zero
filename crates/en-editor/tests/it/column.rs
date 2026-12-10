use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    point, px, size, AppContext as _, Bounds, Entity, Hsla, Modifiers, TestAppContext, VisualTestContext,
    WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};

const D: &str = "pre\nsecond line\n#+begin_src rust\nlet x = 1;\n#+end_src\n";

fn faces(f: Face) -> (Hsla, Option<Hsla>, gpui_kit::FontWeight, bool) {
    let bg = (f == Face::Block).then(gpui_kit::black);
    (gpui_kit::black(), bg, gpui_kit::FontWeight::NORMAL, false)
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

fn open(cx: &mut TestAppContext, width: f32) -> (gpui_kit::AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(gpui_kit::init);
    let doc = Document::parse(D.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(width), px(800.))))),
        ..Default::default()
    };
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(Startup::ShowAll), theme(), cx))
            })
        })
        .expect("open window");
    cx.run_until_parked();
    (win, ed)
}

#[gpui_kit::test]
fn column_is_centred_in_a_wide_pane(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, 1400.);
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    assert!(!rows.is_empty());
    for r in &rows {
        assert_eq!(r.origin.x, px((1400. - 667.) / 2.), "row {:?}", r.text);
    }
    assert_eq!(rows[0].origin.y, px(8.), "8 px top padding");
    let quads = ed.read_with(cx, |e, _| e.drawn_quads());
    let bg = quads.first().expect("a block background").1;
    assert_eq!(bg.origin.x, px((1400. - 667.) / 2.));
    assert_eq!(bg.size.width, px(667.));
}

#[gpui_kit::test]
fn narrow_pane_keeps_min_margin(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, 500.);
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    assert!(!rows.is_empty());
    for r in &rows {
        assert_eq!(r.origin.x, px(34.));
    }
    let quads = ed.read_with(cx, |e, _| e.drawn_quads());
    assert_eq!(quads.first().expect("a block background").1.size.width, px(432.));
}

#[gpui_kit::test]
fn measure_is_settable(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, 1400.);
    ed.update(cx, |e, cx| e.set_measure(500., cx));
    cx.run_until_parked();
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    assert_eq!(rows[0].origin.x, px(450.));
}

#[gpui_kit::test]
fn click_in_the_column_lands_on_the_raw_byte(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, 1400.);
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    let o = rows[1].origin;
    let mut vcx = VisualTestContext::from_window(win, cx);
    // Far right of the column on the second row: end of "second line".
    vcx.simulate_click(point(o.x + px(600.), o.y + px(5.)), Modifiers::default());
    vcx.run_until_parked();
    assert_eq!(ed.read_with(&vcx, |e, _| e.point()), "pre\nsecond line".len());
    // Left of the column (in the margin) does nothing.
    vcx.simulate_click(point(px(10.), o.y + px(5.)), Modifiers::default());
    vcx.run_until_parked();
    assert_eq!(ed.read_with(&vcx, |e, _| e.point()), "pre\nsecond line".len());
}
