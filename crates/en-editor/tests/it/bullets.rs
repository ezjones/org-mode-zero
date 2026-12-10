use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Hsla, Modifiers, TestAppContext, VisualTestContext, WindowBounds,
    WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{DisplayOptions, Face, InitialFold};

const D: &str = "pre\n* A\na body\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n";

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

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<OrgEditor>) {
    open_text(cx, D)
}

fn open_text(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<OrgEditor>) {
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

/// Row of the heading whose text starts with `label` (rows are lines here: nothing is folded).
fn row_of(cx: &TestAppContext, ed: &Entity<OrgEditor>, label: &str) -> usize {
    ed.read_with(cx, |e, _| e.drawn_rows().iter().position(|r| r.text.contains(label)))
        .unwrap_or_else(|| panic!("{label} drawn"))
}

fn hover(vcx: &mut VisualTestContext, ed: &Entity<OrgEditor>, row: usize) {
    let o = ed.read_with(vcx, |e, _| e.drawn_rows()[row].origin);
    vcx.simulate_mouse_move(point(o.x + px(8.), o.y + px(6.)), None, Modifiers::none());
    vcx.run_until_parked();
}

fn selector(row: usize) -> &'static str {
    Box::leak(format!("heading-bullet-{row}").into_boxed_str())
}

#[gpui_kit::test]
fn bullet_hidden_until_hover(cx: &mut TestAppContext) {
    let (win, ed) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let a = row_of(&vcx, &ed, "* A");
    assert!(!ed.read_with(&vcx, |e, cx| e.bullet_visible(a, cx)));
    assert!(vcx.debug_bounds(selector(a)).is_none());
    hover(&mut vcx, &ed, a);
    assert!(ed.read_with(&vcx, |e, cx| e.bullet_visible(a, cx)));
    assert!(vcx.debug_bounds(selector(a)).is_some());
    // A body line has no bullet; hovering it hides the heading's.
    let body = row_of(&vcx, &ed, "a body");
    hover(&mut vcx, &ed, body);
    assert!(!ed.read_with(&vcx, |e, cx| e.bullet_visible(a, cx)));
    assert!(vcx.debug_bounds(selector(a)).is_none());
    assert!(!ed.read_with(&vcx, |e, cx| e.bullet_visible(body, cx)));
}

#[gpui_kit::test]
fn bullet_does_not_shift_text(cx: &mut TestAppContext) {
    let (win, ed) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let a = row_of(&vcx, &ed, "* A");
    let before = ed.read_with(&vcx, |e, _| e.drawn_rows()[a].origin);
    hover(&mut vcx, &ed, a);
    assert!(vcx.debug_bounds(selector(a)).is_some());
    let after = ed.read_with(&vcx, |e, _| e.drawn_rows()[a].origin);
    assert_eq!(before.x, after.x);
    // The bullet sits left of the text.
    let b = vcx.debug_bounds(selector(a)).unwrap();
    assert!(b.right() <= after.x, "bullet {b:?} text at {after:?}");
}

#[gpui_kit::test]
fn bullet_click_narrows_and_top_bullet_widens(cx: &mut TestAppContext) {
    let (win, ed) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let a1 = row_of(&vcx, &ed, "** A1");
    hover(&mut vcx, &ed, a1);
    let b = vcx.debug_bounds(selector(a1)).expect("bullet drawn");
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
    let a1_range = D.find("** A1").unwrap()..D.find("** A2").unwrap();
    assert_eq!(ed.read_with(&vcx, |e, _| e.view().narrowed()), Some(a1_range));
    // The top heading is row 0 and its bullet is drawn without hover (the mouse is elsewhere).
    let o = ed.read_with(&vcx, |e, _| e.drawn_rows()[0].origin);
    vcx.simulate_mouse_move(point(o.x + px(300.), o.y + px(400.)), None, Modifiers::none());
    vcx.run_until_parked();
    assert!(ed.read_with(&vcx, |e, cx| e.bullet_visible(0, cx)));
    // Another heading's bullet inside the narrowed view narrows to it.
    let a1a = row_of(&vcx, &ed, "*** A1a");
    hover(&mut vcx, &ed, a1a);
    let b = vcx.debug_bounds(selector(a1a)).expect("inner bullet drawn");
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
    let inner = D.find("*** A1a").unwrap()..D.find("** A2").unwrap();
    assert_eq!(ed.read_with(&vcx, |e, _| e.view().narrowed()), Some(inner));
    // The top bullet widens.
    let b = vcx.debug_bounds(selector(0)).expect("top bullet drawn");
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(ed.read_with(&vcx, |e, _| e.view().narrowed()), None);
}

/// Hovers the heading labelled `label` with stars hidden (headings drawn scaled) and returns its bullet box height.
fn scaled_bullet_height(cx: &mut TestAppContext, text: &str, label: &str) -> f32 {
    let (win, ed) = open_text(cx, text);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let row = row_of(&vcx, &ed, label);
    ed.update(&mut vcx, |e, cx| e.set_display(DisplayOptions { hide_stars: true, show_markup: false }, cx));
    vcx.run_until_parked();
    hover(&mut vcx, &ed, row);
    f32::from(vcx.debug_bounds(selector(row)).expect("bullet drawn").size.height)
}

#[gpui_kit::test]
fn bullet_box_is_a_large_headings_line_height(cx: &mut TestAppContext) {
    let got = scaled_bullet_height(cx, D, "* A");
    let want = f32::from(theme().line_height) * theme().heading(1).0;
    assert!((got - want).abs() < 0.5, "bullet box height {got}, heading line height {want}");
}

#[gpui_kit::test]
fn bullet_box_of_a_body_size_heading_is_the_body_line_height(cx: &mut TestAppContext) {
    let got = scaled_bullet_height(cx, "* A\n***** E\ne body\n", "***** E");
    let want = f32::from(theme().line_height);
    assert!((got - want).abs() < 0.5, "bullet box height {got}, body line height {want}");
}
