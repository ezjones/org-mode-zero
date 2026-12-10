use en_editor::find::{case_sensitive, count, find_in};
use en_editor::{EditorTheme, FindStatus, MarkKind, OrgEditor};
use gpui_kit::{
    AppContext as _, Bounds, Entity, Hsla, TestAppContext, WindowBounds, WindowOptions, point, px, size,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};

fn faces(_: Face) -> (Hsla, Option<Hsla>, gpui_kit::FontWeight, bool) {
    (gpui_kit::black(), None, gpui_kit::FontWeight::NORMAL, false)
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
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
    }
}

fn open(cx: &mut TestAppContext, text: &str, s: Startup) -> Entity<OrgEditor> {
    cx.update(gpui_kit::init);
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(400.))))),
        ..Default::default()
    };
    let (_, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx))
            })
        })
        .expect("open window");
    cx.run_until_parked();
    ed
}

const THREE: &str = "* A\nroof one\nroof two\nroof three\n";

fn st(current: Option<usize>, total: usize, wrapped: bool, failing: bool) -> FindStatus {
    FindStatus { current, total, wrapped, failing }
}

#[test]
fn smart_case() {
    assert!(!case_sensitive("abc"));
    assert!(case_sensitive("aBc"));
    assert_eq!(find_in("x ROOF roof", "roof", 0, true), Some(2..6));
    assert_eq!(find_in("x ROOF roof", "Roof", 0, true), None);
    assert_eq!(count("roof Roof roof", "roof", 0), (Some(1), 3));
}

#[gpui_kit::test]
fn find_update_moves_and_counts(cx: &mut TestAppContext) {
    let ed = open(cx, THREE, Startup::ShowAll);
    let first = THREE.find("roof").unwrap();
    ed.update(cx, |e, cx| {
        e.find_begin(true, cx);
        assert_eq!(e.find_update("roof", cx), st(Some(1), 3, false, false));
    });
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.point(), first + 4);
        assert_eq!(e.marks().len(), 3);
    });
}

#[gpui_kit::test]
fn step_and_wrap(cx: &mut TestAppContext) {
    let ed = open(cx, THREE, Startup::ShowAll);
    ed.update(cx, |e, cx| {
        e.find_begin(true, cx);
        assert_eq!(e.find_update("roof", cx).current, Some(1));
        assert_eq!(e.find_step(true, cx).current, Some(2));
        let s = e.find_step(true, cx);
        assert_eq!(s, st(Some(3), 3, false, false));
        let p = e.point();
        let s = e.find_step(true, cx);
        assert!(s.failing && !s.wrapped);
        assert_eq!(e.point(), p);
        assert_eq!(e.find_step(true, cx), st(Some(1), 3, true, false));
        assert_eq!(e.point(), THREE.find("roof").unwrap() + 4);
    });
}

#[gpui_kit::test]
fn backward(cx: &mut TestAppContext) {
    let ed = open(cx, THREE, Startup::ShowAll);
    ed.update(cx, |e, cx| {
        e.set_point(THREE.len(), cx);
        e.find_begin(false, cx);
        let s = e.find_update("roof", cx);
        assert_eq!(s.current, Some(3));
        assert_eq!(e.point(), THREE.rfind("roof").unwrap());
        assert_eq!(e.find_step(false, cx).current, Some(2));
    });
}

#[gpui_kit::test]
fn reveals_folded_match(cx: &mut TestAppContext) {
    let text = "* A\n** B\nhidden roof\n* C\n";
    let ed = open(cx, text, Startup::Overview);
    ed.read_with(cx, |e, _| assert!(!e.drawn_rows().iter().any(|r| r.text == "hidden roof")));
    ed.update(cx, |e, cx| {
        e.find_begin(true, cx);
        assert_eq!(e.find_update("roof", cx).current, Some(1));
    });
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert!(e.drawn_rows().iter().any(|r| r.text == "hidden roof"), "{:?}", e.drawn_rows());
        assert!(!e.drawn_quads().is_empty(), "matches not painted");
    });
}

#[gpui_kit::test]
fn cancel_restores(cx: &mut TestAppContext) {
    let text = "* A\n** B\nhidden roof\n* C\n";
    let ed = open(cx, text, Startup::Overview);
    let (p0, v0) = ed.read_with(cx, |e, _| (e.point(), e.view().clone()));
    ed.update(cx, |e, cx| {
        e.find_begin(true, cx);
        e.find_update("roof", cx);
    });
    cx.run_until_parked();
    ed.read_with(cx, |e, _| assert_ne!(e.view(), &v0));
    ed.update(cx, |e, cx| e.find_end(false, cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.point(), p0);
        assert_eq!(e.view(), &v0);
        assert!(e.marks().is_empty());
    });
}

#[gpui_kit::test]
fn accept_keeps_place_and_mark(cx: &mut TestAppContext) {
    let text = "* A\n** B\nhidden roof\n* C\n";
    let ed = open(cx, text, Startup::Overview);
    let p0 = ed.read_with(cx, |e, _| e.point());
    ed.update(cx, |e, cx| {
        e.find_begin(true, cx);
        e.find_update("roof", cx);
        e.find_end(true, cx);
    });
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.point(), text.find("roof").unwrap() + 4);
        assert!(e.drawn_rows().iter().any(|r| r.text == "hidden roof"));
        assert_eq!(e.mark(), Some((p0, MarkKind::Command)));
        assert_eq!(e.selection(), None, "the mark must not be active");
        assert!(e.marks().is_empty());
    });
}

#[test]
fn utf8_boundaries() {
    let t = "café é";
    let r = find_in(t, "é", 0, true).unwrap();
    assert_eq!(&t[r.clone()], "é");
    assert_eq!(r, 3..5);
    // Starting inside the first "é" (byte 4) must not match at a non-boundary.
    assert_eq!(find_in(t, "é", 4, true), Some(6..8));
    assert_eq!(find_in(t, "é", t.len(), false), Some(6..8));
    assert_eq!(find_in(t, "é", 6, false), Some(3..5));
    assert_eq!(count(t, "é", 6), (Some(2), 2));
    assert_eq!(find_in("CAFÉ", "café", 0, true), Some(0..5));
}
