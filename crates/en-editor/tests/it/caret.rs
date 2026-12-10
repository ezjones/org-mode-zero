use en_editor::{caret_rect, caret_shape, CaretBlink, CaretStyle, EditorTheme, OrgEditor};
use gpui_kit::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, FontWeight, Hsla, TestAppContext, WindowBounds,
    WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};

fn faces(_: Face) -> (Hsla, Option<Hsla>, FontWeight, bool) {
    (gpui_kit::black(), None, FontWeight::NORMAL, false)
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
        heading_weights: [FontWeight::BOLD, FontWeight::SEMIBOLD],
    }
}

fn open(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(gpui_kit::init);
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))))),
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

fn redraw(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
}

#[test]
fn ids_round_trip() {
    for s in CaretStyle::ALL {
        assert_eq!(CaretStyle::from_id(s.id()), Some(s));
    }
    assert_eq!(CaretStyle::default(), CaretStyle::Bar);
    assert_eq!(CaretStyle::from_id("fancy"), None);
    for b in CaretBlink::ALL {
        assert_eq!(CaretBlink::from_id(b.id()), Some(b));
    }
    assert_eq!(CaretBlink::default(), CaretBlink::Off);
    assert_eq!(CaretBlink::from_id("flash"), None);
    assert_eq!(CaretBlink::ALL.map(|b| b.id()), ["off", "blink", "smooth", "phase", "expand"]);
    assert_eq!(CaretStyle::ALL.map(|b| b.id()), ["bar", "block", "hollow", "underline"]);
}

#[test]
fn shape_follows_style_and_focus() {
    for s in CaretStyle::ALL {
        assert_eq!(caret_shape(s, true), s);
        assert_eq!(caret_shape(s, false), CaretStyle::Hollow, "{s:?} unfocused is a hollow box");
    }
}

#[test]
fn rect_per_shape() {
    let (x, y, adv, lh) = (px(10.), px(40.), px(9.), px(20.));
    let r = |s| caret_rect(s, x, y, adv, lh);
    assert_eq!(r(CaretStyle::Bar), Bounds::new(point(x, y), size(px(2.), lh)));
    assert_eq!(r(CaretStyle::Block), Bounds::new(point(x, y), size(adv, lh)));
    assert_eq!(r(CaretStyle::Hollow), Bounds::new(point(x, y), size(adv, lh)));
    assert_eq!(r(CaretStyle::Underline), Bounds::new(point(x, y + lh - px(2.)), size(adv, px(2.))));
}

#[gpui_kit::test]
fn editor_draws_the_chosen_style(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "one\ntwo words\n");
    assert_eq!(ed.read_with(cx, |e, _| e.caret_style()), CaretStyle::Bar);
    ed.update(cx, |e, cx| e.set_point(8, cx));
    redraw(cx);
    let (shape, b) = ed.read_with(cx, |e, _| (e.drawn_caret_shape(), e.drawn_carets()[0].1));
    assert_eq!(shape, Some(CaretStyle::Bar));
    assert!((f32::from(b.size.width) - 2.).abs() < 0.01);
    for style in [CaretStyle::Block, CaretStyle::Hollow, CaretStyle::Underline] {
        ed.update(cx, |e, cx| e.set_caret_style(style, cx));
        redraw(cx);
        let (shape, carets) = ed.read_with(cx, |e, _| (e.drawn_caret_shape(), e.drawn_carets()));
        assert_eq!(shape, Some(style));
        assert_eq!(carets.len(), 1);
        let b = carets[0].1;
        assert!(f32::from(b.size.width) > 4., "{style:?} spans the character: {b:?}");
        if style == CaretStyle::Underline {
            assert!(f32::from(b.size.height) <= 3.);
        } else {
            assert!((f32::from(b.size.height) - 20.).abs() < 0.5);
        }
    }
}

#[gpui_kit::test]
fn block_at_end_of_line_has_width(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "ab\n");
    ed.update(cx, |e, cx| {
        e.set_caret_style(CaretStyle::Block, cx);
        e.set_point(2, cx);
    });
    redraw(cx);
    let b = ed.read_with(cx, |e, _| e.drawn_carets()[0].1);
    assert!(f32::from(b.size.width) > 4., "end of line is a space wide: {b:?}");
}

#[gpui_kit::test]
fn style_change_does_not_remeasure_rows(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "abc\n");
    let before = ed.read_with(cx, |e, _| e.drawn_rows());
    ed.update(cx, |e, cx| e.set_caret_style(CaretStyle::Underline, cx));
    redraw(cx);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_rows()), before);
}

#[gpui_kit::test]
fn inactive_window_draws_hollow(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "abc\n");
    ed.update(cx, |e, cx| e.set_caret_style(CaretStyle::Block, cx));
    redraw(cx);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_caret_shape()), Some(CaretStyle::Block));
    ed.update(cx, |e, cx| e.set_window_active(false, cx));
    redraw(cx);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_caret_shape()), Some(CaretStyle::Hollow));
    ed.update(cx, |e, cx| e.set_window_active(true, cx));
    redraw(cx);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_caret_shape()), Some(CaretStyle::Block));
}
