use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    AppContext as _, Bounds, Entity, Hsla, TestAppContext, WindowBounds, WindowOptions, point, px, size,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};

/// Viewport of 20 rows (400 px at 20 px a row).
const N: usize = 20;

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
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(600.), px(400.)),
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

/// 500 one-row headings; row i is `* H{i}`.
fn flat() -> String {
    (0..500).map(|i| format!("* H{i}\n")).collect()
}

fn goto(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, text: &str, needle: &str) -> usize {
    let at = text.find(needle).unwrap();
    ed.update(cx, |e, cx| e.set_point(at, cx));
    cx.run_until_parked();
    at
}

fn recenter(cx: &mut TestAppContext, ed: &Entity<OrgEditor>) {
    ed.update(cx, |e, cx| e.recenter(cx));
    cx.run_until_parked();
}

fn top(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> usize {
    ed.read_with(cx, |e, _| e.scroll_top_row())
}

#[gpui_kit::test]
fn cycles_middle_top_bottom_middle(cx: &mut TestAppContext) {
    let text = flat();
    let ed = open(cx, &text, Startup::ShowAll);
    let at = goto(cx, &ed, &text, "* H200\n");
    for want in [200 - N / 2, 200, 200 - (N - 1), 200 - N / 2] {
        recenter(cx, &ed);
        assert_eq!(top(cx, &ed), want);
    }
    ed.read_with(cx, |e, _| assert_eq!(e.point(), at, "caret never moves"));
}

#[gpui_kit::test]
fn a_caret_move_resets_the_cycle(cx: &mut TestAppContext) {
    let text = flat();
    let ed = open(cx, &text, Startup::ShowAll);
    goto(cx, &ed, &text, "* H200\n");
    recenter(cx, &ed);
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 200);
    goto(cx, &ed, &text, "* H300\n");
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 300 - N / 2, "back to middle, not bottom");
}

#[gpui_kit::test]
fn the_key_runs_it_and_another_key_resets(cx: &mut TestAppContext) {
    let text = flat();
    let ed = open(cx, &text, Startup::ShowAll);
    goto(cx, &ed, &text, "* H200\n");
    ed.update(cx, |e, cx| e.recenter(cx));
    ed.update(cx, |e, cx| e.recenter(cx));
    cx.run_until_parked();
    assert_eq!(top(cx, &ed), 200);
    // `widen` is a no-op for the caret but still another command.
    ed.update(cx, |e, cx| e.widen_view(cx));
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 200 - N / 2);
}

#[gpui_kit::test]
fn clamps_at_the_first_row(cx: &mut TestAppContext) {
    let text = flat();
    let ed = open(cx, &text, Startup::ShowAll);
    goto(cx, &ed, &text, "* H2\n");
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 0);
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 2);
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 0);
}

#[gpui_kit::test]
fn folded_rows_do_not_count(cx: &mut TestAppContext) {
    // Overview: one row per heading although the text has 1000 lines.
    let text: String = (0..500).map(|i| format!("* H{i}\nbody {i}\n")).collect();
    let ed = open(cx, &text, Startup::Overview);
    goto(cx, &ed, &text, "* H200\n");
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 200 - N / 2);
    // Unfolded, the same caret sits on row 400.
    let ed = open(cx, &text, Startup::ShowAll);
    goto(cx, &ed, &text, "* H200\n");
    recenter(cx, &ed);
    assert_eq!(top(cx, &ed), 400 - N / 2);
}

#[gpui_kit::test]
fn end_of_file_has_no_overscroll(cx: &mut TestAppContext) {
    let text = flat();
    let ed = open(cx, &text, Startup::ShowAll);
    goto(cx, &ed, &text, "* H499\n");
    recenter(cx, &ed);
    // The list cannot scroll past its last row, so the last row stays on screen.
    assert_eq!(top(cx, &ed), 500 - N, "clamped: the last row is at the bottom, nothing below it");
    ed.read_with(cx, |e, _| {
        assert!(e.drawn_rows().iter().any(|r| r.text == "* H499"), "{:?}", e.drawn_rows());
    });
}

/// The scrollbar: the thumb sits at the share of rows above the top row, and moving it moves the rows.
#[gpui_kit::test]
fn scrollbar_follows_and_moves_the_rows(cx: &mut TestAppContext) {
    use gpui_kit::component::scroll::ScrollbarHandle as _;
    assert_eq!(en_editor::scroll::row_for_offset(-400., 20., 480.), Some(20));
    assert_eq!(en_editor::scroll::row_for_offset(-9_600., 20., 480.), None, "the bottom of the track is the list's end");
    let ed = open(cx, &flat(), Startup::ShowAll);
    let bar = ed.read_with(cx, |e, _| e.scroll_handle());
    let redraw = |cx: &mut TestAppContext| {
        ed.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    };
    let reach = bar.content_size().height - bar.viewport_bounds().size.height;
    assert_eq!((bar.offset().y, reach), (px(0.), px(20. * (500 - N) as f32)));
    bar.set_offset(point(px(0.), -reach / 2.));
    redraw(cx);
    assert_eq!(top(cx, &ed), (500 - N) / 2);
    assert_eq!(bar.offset().y, -reach / 2.);
    bar.set_offset(point(px(0.), -reach));
    redraw(cx);
    assert_eq!(top(cx, &ed), 500 - N);
    assert_eq!(bar.offset().y, -reach);
}
