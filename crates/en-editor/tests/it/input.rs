use en_editor::actions::DocStart;
use en_editor::{EditorEvent, EditorTheme, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, EntityInputHandler as _, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext,
    Window, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};
use std::cell::RefCell;
use std::rc::Rc;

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
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
    }
}

/// The editor under a `preset_emacs` node, as the Workspace's outer node supplies it.
struct Wrap(Entity<OrgEditor>);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context("preset_emacs").size_full().child(self.0.clone())
    }
}

type Events = Rc<RefCell<Vec<EditorEvent>>>;

fn open(cx: &mut TestAppContext, text: &str, s: Startup) -> (AnyWindowHandle, Entity<OrgEditor>, Events, Subscription) {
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
    let ev: Events = Default::default();
    let e2 = ev.clone();
    let sub = cx.update(|cx| cx.subscribe(&ed, move |_, e: &EditorEvent, _| e2.borrow_mut().push(e.clone())));
    (win, ed, ev, sub)
}

fn text(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

fn point_of(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> usize {
    ed.read_with(cx, |e, _| e.point())
}

fn goto(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, p: usize) {
    ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn simulate_input_reaches_editor(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll);
    goto(cx, &ed, 8);
    cx.simulate_input(win, "héllo");
    assert_eq!(text(cx, &ed), "* A\nbodyhéllo\n");
    assert_eq!(point_of(cx, &ed), 8 + "héllo".len());
    assert_eq!("héllo".len(), 6);
}

#[gpui_kit::test]
fn enter_backspace_delete_keys(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll);
    goto(cx, &ed, 6);
    cx.simulate_keystrokes(win, "enter");
    assert_eq!(text(cx, &ed), "* A\nbo\ndy\n");
    assert_eq!(point_of(cx, &ed), 7);
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), "* A\nbody\n");
    assert_eq!(point_of(cx, &ed), 6);
    cx.simulate_keystrokes(win, "delete");
    assert_eq!(text(cx, &ed), "* A\nboy\n");
    assert_eq!(point_of(cx, &ed), 6);
}

#[gpui_kit::test]
fn crlf_enter_and_paste(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\r\nbody\r\n", Startup::ShowAll);
    goto(cx, &ed, 9);
    cx.simulate_keystrokes(win, "enter");
    assert_eq!(text(cx, &ed), "* A\r\nbody\r\n\r\n");
    assert_eq!(point_of(cx, &ed), 11);
    assert!(ed.update(cx, |e, cx| e.insert_at_point("a\nb\r\nc", cx)));
    assert_eq!(text(cx, &ed), "* A\r\nbody\r\na\r\nb\r\nc\r\n");
    assert_eq!(en_editor::normalize_newlines("a\nb\r\nc\rd", "\r\n"), "a\r\nb\r\nc\r\nd");
    assert_eq!(en_editor::normalize_newlines("a\r\nb", "\n"), "a\nb");
}

#[gpui_kit::test]
fn backspace_takes_whole_crlf(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\r\nbody\r\n", Startup::ShowAll);
    goto(cx, &ed, 5);
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), "* Abody\r\n");
    assert_eq!(point_of(cx, &ed), 3);
    // The point never rests between \r and \n.
    goto(cx, &ed, 6);
    assert_eq!(point_of(cx, &ed), 6);
    let (_win, ed2, _ev, _s) = open(cx, "* A\r\nbody\r\n", Startup::ShowAll);
    goto(cx, &ed2, 4);
    assert_eq!(point_of(cx, &ed2), 3);
    // Delete at the end of a line takes the whole pair.
    goto(cx, &ed2, 3);
    cx.simulate_keystrokes(_win, "delete");
    assert_eq!(text(cx, &ed2), "* Abody\r\n");
}

#[gpui_kit::test]
fn bom_never_moves(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "\u{FEFF}* A\n", Startup::ShowAll);
    goto(cx, &ed, 0);
    assert_eq!(point_of(cx, &ed), 3);
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), "\u{FEFF}* A\n");
    assert_eq!(point_of(cx, &ed), 3);
    goto(cx, &ed, 6);
    cx.update_window(win, |_, w, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.dispatch_action(&DocStart, w, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(point_of(cx, &ed), 3);
    cx.simulate_input(win, "x");
    assert_eq!(text(cx, &ed), "\u{FEFF}x* A\n");
}

#[gpui_kit::test]
fn utf16_window_is_the_line(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\na😀b\nz\n", Startup::ShowAll);
    goto(cx, &ed, 4 + 1 + 4 + 1);
    let sel = cx
        .update_window(win, |_, w, cx| ed.update(cx, |e, cx| e.selected_text_range(false, w, cx)))
        .unwrap()
        .expect("selection");
    assert_eq!(sel.range, 4..4);
    let got = cx
        .update_window(win, |_, w, cx| {
            ed.update(cx, |e, cx| {
                let mut adj = None;
                (e.text_for_range(1..3, &mut adj, w, cx), adj)
            })
        })
        .unwrap();
    assert_eq!(got.0.as_deref(), Some("😀"));
    assert_eq!(got.1, Some(1..3));
}

#[gpui_kit::test]
fn delete_backward_respects_guard(cx: &mut TestAppContext) {
    let t = "* A\nbody\n* B\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::Overview);
    goto(cx, &ed, t.find("* B").unwrap());
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), t);
    assert!(ed.read_with(cx, |e, _| e.drawn_rows().iter().any(|r| r.text == "body")));
    assert!(ev
        .borrow()
        .contains(&EditorEvent::Message("Folded text revealed; repeat the edit to apply it".into())));
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), "* A\nbody* B\n");
}
