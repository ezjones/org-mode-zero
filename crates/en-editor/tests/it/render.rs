use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    point, px, size, AppContext as _, Bounds, Entity, Hsla, TestAppContext, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};

const D: &str = "pre\n* A\na body\n:LOGBOOK:\nx\n:END:\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n";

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
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(height))))),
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
fn draws_overview_rows(cx: &mut TestAppContext) {
    let ed = open(cx, D, Startup::Overview, 800.);
    let (n, texts) = ed.read_with(cx, |e, _| {
        (e.view().rows().len(), e.drawn_rows().into_iter().map(|r| r.text).collect::<Vec<_>>())
    });
    assert_eq!(n, 3);
    assert_eq!(texts, ["pre", "* A …", "* B …"]);
}

#[gpui_kit::test]
fn big_file_draws_only_visible_rows(cx: &mut TestAppContext) {
    let text = org_fixtures::journal(3_500_000, 7);
    let ed = open(cx, &text, Startup::ShowAll, 800.);
    let (rows, drawn) = ed.read_with(cx, |e, _| (e.view().rows().len(), e.drawn_rows().len()));
    assert!(rows > 1000);
    assert!(drawn > 0, "nothing was drawn");
    assert!(drawn <= (800 + 400usize).div_ceil(20) + 2, "drew {drawn} rows");
}
