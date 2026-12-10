use en_editor::{EditKind, EditorTheme, HeadingMark, HeadingMarks, OrgEditor};
use gpui_kit::assets::IconName;
use gpui_kit::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Hsla, Modifiers, TestAppContext, VisualTestContext, WindowBounds,
    WindowOptions,
};
use org_core::{Defaults, Document, Splice, Startup};
use org_view::{Face, InitialFold};
use std::rc::Rc;

const D: &str = "* A\n:PROPERTIES:\n:ICON: star\n:END:\nbody\n** A1\n* B\nb body\n";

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
        faces: Rc::new(faces),
        heading_colors: [gpui_kit::black(); 8],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
    }
}

fn red() -> Hsla {
    gpui_kit::red()
}

/// `star` is an icon, `red` a colour; anything else is unknown.
fn marks() -> HeadingMarks {
    Rc::new(|icon: Option<&str>, color: Option<&str>| {
        let icon = (icon == Some("star")).then_some(IconName::Star);
        let color = (color == Some("red")).then(red);
        (icon.is_some() || color.is_some()).then_some(HeadingMark { icon, color })
    })
}

fn open(cx: &mut TestAppContext, with: bool) -> (AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(gpui_kit::init);
    let doc = Document::parse(D.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))))),
        ..Default::default()
    };
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| {
                    let mut e = OrgEditor::new(doc, None, InitialFold::Startup(Startup::ShowAll), theme(), cx);
                    if with {
                        e.set_heading_marks(marks(), cx);
                    }
                    e
                })
            })
        })
        .expect("open window");
    cx.run_until_parked();
    (win, ed)
}

fn row_of(cx: &TestAppContext, ed: &Entity<OrgEditor>, label: &str) -> usize {
    ed.read_with(cx, |e, _| e.drawn_rows().iter().position(|r| r.text.contains(label)))
        .unwrap_or_else(|| panic!("{label} drawn"))
}

fn selector(row: usize) -> &'static str {
    Box::leak(format!("heading-bullet-{row}").into_boxed_str())
}

#[gpui_kit::test]
fn styled_bullet_always_visible(cx: &mut TestAppContext) {
    let (_w, ed) = open(cx, true);
    let (a, b) = (row_of(cx, &ed, "* A"), row_of(cx, &ed, "* B"));
    assert!(ed.read_with(cx, |e, cx| e.bullet_visible(a, cx)));
    assert!(!ed.read_with(cx, |e, cx| e.bullet_visible(b, cx)));
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(a, cx)), Some(HeadingMark { icon: Some(IconName::Star), color: None }));
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(b, cx)), None);
}

#[gpui_kit::test]
fn heading_mark_reads_live_doc(cx: &mut TestAppContext) {
    let (_w, ed) = open(cx, true);
    let b = row_of(cx, &ed, "* B");
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(b, cx)), None);
    let at = D.find("* B\n").unwrap() + "* B\n".len();
    let ins = ":PROPERTIES:\n:COLOR: red\n:END:\n".to_string();
    ed.update(cx, |e, cx| {
        e.apply(vec![Splice { from: at, to: at, insert: ins }], at, EditKind::Op, cx);
    });
    cx.run_until_parked();
    let b = row_of(cx, &ed, "* B");
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(b, cx)), Some(HeadingMark { icon: None, color: Some(red()) }));
    ed.update(cx, |e, cx| e.undo(cx));
    cx.run_until_parked();
    let b = row_of(cx, &ed, "* B");
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(b, cx)), None);
}

#[gpui_kit::test]
fn no_resolver_no_mark(cx: &mut TestAppContext) {
    let (_w, ed) = open(cx, false);
    let a = row_of(cx, &ed, "* A");
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(a, cx)), None);
    // Row 0 may be hovered by the test window's pointer; `* B` never is.
    let b = row_of(cx, &ed, "* B");
    assert!(!ed.read_with(cx, |e, cx| e.bullet_visible(b, cx)));
}

#[gpui_kit::test]
fn styled_bullet_still_narrows(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, true);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let a = row_of(&vcx, &ed, "* A");
    assert!(vcx.debug_bounds(selector(a)).is_some());
    assert!(vcx.debug_bounds(Box::leak(format!("heading-icon-{a}").into_boxed_str())).is_some());
    let bounds = vcx.debug_bounds(selector(a)).unwrap();
    vcx.simulate_click(bounds.center(), Modifiers::none());
    vcx.run_until_parked();
    let range = 0..D.find("* B").unwrap();
    assert_eq!(ed.read_with(&vcx, |e, _| e.view().narrowed()), Some(range));
    // The narrowed top bullet widens (#116).
    let bounds = vcx.debug_bounds(selector(0)).expect("top bullet drawn");
    vcx.simulate_click(bounds.center(), Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(ed.read_with(&vcx, |e, _| e.view().narrowed()), None);
}
