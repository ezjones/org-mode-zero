use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    AppContext as _, Bounds, Entity, Hsla, TestAppContext, WindowBounds, WindowOptions, point, px,
    size,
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
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
    }
}

fn open(cx: &mut TestAppContext, text: &str, s: Startup, height: f32) -> Entity<OrgEditor> {
    cx.update(gpui_kit::init);
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(600.), px(height)),
        ))),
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

#[gpui_kit::test]
fn reveal_point_unfolds(cx: &mut TestAppContext) {
    let text = "* A\n** B\nroof\n* C\n";
    let ed = open(cx, text, Startup::Overview, 400.);
    let at = text.find("roof").unwrap();
    ed.update(cx, |e, cx| e.reveal_point(at, 0., cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.point(), at);
        assert!(
            e.drawn_rows().iter().any(|r| r.text == "roof"),
            "{:?}",
            e.drawn_rows()
        );
    });
}

#[gpui_kit::test]
fn reveal_point_a_third_down(cx: &mut TestAppContext) {
    let text: String = (0..300).map(|i| format!("* H{i}\nbody {i}\n")).collect();
    let ed = open(cx, &text, Startup::ShowAll, 600.);
    let at = text.find("body 200\n").unwrap();
    ed.update(cx, |e, cx| e.reveal_point(at, 1. / 3., cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        let row = e
            .drawn_rows()
            .into_iter()
            .find(|r| r.text == "body 200")
            .expect("row drawn");
        let top = f32::from(row.origin.y);
        assert!((top - 200.).abs() <= 20., "top {top}");
    });
}

#[gpui_kit::test]
fn marks_paint(cx: &mut TestAppContext) {
    let text = "* A\nthe roof leaks\n";
    let ed = open(cx, text, Startup::ShowAll, 400.);
    let at = text.find("roof").unwrap();
    ed.update(cx, |e, cx| e.set_marks(vec![at..at + 4], cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.marks(), &[at..at + 4]);
        let rows = e.drawn_rows();
        let ix = rows
            .iter()
            .position(|r| r.text == "the roof leaks")
            .expect("row");
        assert!(
            e.drawn_quads().iter().any(|(r, _)| *r == ix),
            "no quad on row {ix}"
        );
    });
    ed.update(cx, |e, cx| e.set_marks(vec![], cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| assert!(e.drawn_quads().is_empty()));
}

#[gpui_kit::test]
fn restore_view_state_round_trips(cx: &mut TestAppContext) {
    let text: String = (0..300).map(|i| format!("* H{i}\nbody {i}\n")).collect();
    let ed = open(cx, &text, Startup::Overview, 400.);
    let before = ed.read_with(cx, |e, _| {
        (e.point(), e.view().clone(), e.drawn_rows().first().map(|r| r.text.clone()))
    });
    let saved = ed.read_with(cx, |e, cx| e.view_state(cx));
    let at = text.find("body 200\n").unwrap();
    ed.update(cx, |e, cx| e.reveal_point(at, 1. / 3., cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_ne!(e.view(), &before.1);
        assert_eq!(e.point(), at);
    });
    ed.update(cx, |e, cx| e.restore_view_state(saved.clone(), cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.point(), before.0);
        assert_eq!(e.view(), &before.1);
        assert_eq!(e.drawn_rows().first().map(|r| r.text.clone()), before.2);
        assert_eq!(e.view_state(cx), saved);
    });
}
