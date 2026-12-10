use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    div, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Hsla, Modifiers, TestAppContext,
    VisualTestContext, WindowBounds, WindowOptions,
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

/// The editor under a `preset_emacs` node, as the Workspace's outer node supplies it.
struct Wrap(Entity<OrgEditor>);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context("preset_emacs").size_full().child(self.0.clone())
    }
}

/// Opens through `gpui_kit::open_window` (so `Root`, with its own tab bindings, is present) and focuses the editor.
fn open(cx: &mut TestAppContext, text: &str, s: Startup) -> (AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        en_editor::bind_keys(cx);
    });
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))))),
        ..Default::default()
    };
    let (win, wrap) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                let ed = cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx));
                cx.new(|_| Wrap(ed))
            })
        })
        .expect("open window");
    let ed = wrap.read_with(cx, |w, _| w.0.clone());
    cx.update_window(win, |_, w, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(w, cx);
    })
    .unwrap();
    cx.run_until_parked();
    (win, ed)
}

fn at(needle: &str) -> usize {
    D.find(needle).unwrap()
}

fn goto(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, p: usize) {
    ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

fn texts(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> Vec<String> {
    ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|r| r.text).collect())
}

fn headings(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> Vec<String> {
    texts(cx, ed).into_iter().filter(|t| t.starts_with('*')).collect()
}

fn point_of(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> usize {
    ed.read_with(cx, |e, _| e.point())
}

#[gpui_kit::test]
fn tab_cycles_at_point(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::Overview);
    goto(cx, &ed, at("* A"));
    cx.simulate_keystrokes(win, "tab");
    assert_eq!(headings(cx, &ed), ["* A", "** A1 …", "** A2", "* B …"]);
    cx.simulate_keystrokes(win, "tab");
    assert_eq!(headings(cx, &ed), ["* A", "** A1", "*** A1a", "** A2", "* B …"]);
    assert!(texts(cx, &ed).contains(&"a1 body".to_string()));
}

#[gpui_kit::test]
fn tab_then_move_then_tab_folds(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::Overview);
    goto(cx, &ed, at("* A"));
    cx.simulate_keystrokes(win, "tab");
    assert_eq!(headings(cx, &ed), ["* A", "** A1 …", "** A2", "* B …"]);
    cx.simulate_keystrokes(win, "down up tab");
    assert_eq!(point_of(cx, &ed), at("* A"));
    assert_eq!(texts(cx, &ed), ["pre", "* A …", "* B …"]);
}

#[gpui_kit::test]
fn tab_then_shift_tab_then_tab(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::Overview);
    goto(cx, &ed, at("* A"));
    cx.simulate_keystrokes(win, "tab shift-tab tab");
    assert_eq!(headings(cx, &ed), ["* A", "** A1 …", "** A2", "* B …"]);
}

#[gpui_kit::test]
fn shift_tab_cycles_global(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::ShowAll);
    cx.simulate_keystrokes(win, "shift-tab");
    assert_eq!(headings(cx, &ed), ["* A …", "* B …"]);
    cx.simulate_keystrokes(win, "shift-tab");
    assert_eq!(headings(cx, &ed), ["* A …", "** A1 …", "*** A1a", "** A2", "* B …"]);
    cx.simulate_keystrokes(win, "shift-tab");
    assert_eq!(headings(cx, &ed), ["* A", "** A1", "*** A1a", "** A2", "* B"]);
    cx.simulate_keystrokes(win, "shift-tab");
    assert_eq!(texts(cx, &ed), ["pre", "* A …", "* B …"]);
}

#[gpui_kit::test]
fn narrow_keys(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::ShowAll);
    let before = texts(cx, &ed);
    goto(cx, &ed, at("** A1"));
    cx.simulate_keystrokes(win, "ctrl-x n s");
    assert_eq!(texts(cx, &ed), ["** A1", "a1 body", "*** A1a"]);
    cx.simulate_keystrokes(win, "ctrl-x n w");
    assert_eq!(texts(cx, &ed), before);
}

#[gpui_kit::test]
fn point_lifts_on_fold(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::ShowAll);
    goto(cx, &ed, at("a body"));
    cx.simulate_keystrokes(win, "shift-tab");
    assert_eq!(point_of(cx, &ed), at("* A"));
}

#[gpui_kit::test]
fn down_skips_hidden_lines(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, D, Startup::Overview);
    goto(cx, &ed, at("* A"));
    cx.simulate_keystrokes(win, "down");
    assert_eq!(point_of(cx, &ed), at("* B"));
}

const LINK: &str = "see [[https://x.org][site]] now\n";

#[gpui_kit::test]
fn click_sets_point_through_conceal(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, LINK, Startup::ShowAll);
    let row = ed.read_with(cx, |e, _| e.drawn_rows()[0].clone());
    assert_eq!(row.text, "see site now");
    let pos = point(row.origin.x + px(5.25 * 0.6 * 16.), row.origin.y + px(10.));
    let mut vcx = VisualTestContext::from_window(win, cx);
    vcx.simulate_click(pos, Modifiers::none());
    assert_eq!(point_of(cx, &ed), 22);
}

#[gpui_kit::test]
fn reveal_follows_point(cx: &mut TestAppContext) {
    let (_win, ed) = open(cx, LINK, Startup::ShowAll);
    goto(cx, &ed, 22);
    assert_eq!(texts(cx, &ed), ["see [[https://x.org][site]] now"]);
}

#[gpui_kit::test]
fn jump_to_heading_unfolds(cx: &mut TestAppContext) {
    let (_win, ed) = open(cx, D, Startup::Overview);
    let idx = ed.read_with(cx, |e, cx| {
        let d = e.document(cx);
        d.outline.headlines.iter().position(|h| d.text[h.line_start..].starts_with("*** A1a")).unwrap()
    });
    ed.update(cx, |e, cx| e.jump_to_heading(idx, cx));
    cx.run_until_parked();
    assert!(texts(cx, &ed).contains(&"*** A1a".to_string()), "{:?}", texts(cx, &ed));
    assert_eq!(point_of(cx, &ed), at("*** A1a"));
}
