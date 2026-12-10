use en_editor::{EditorEvent, EditorTheme, MarkKind, OrgEditor};
use gpui_kit::{
    div, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla,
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
        selection: gpui_kit::hsla(0.6, 0.8, 0.5, 0.4),
        keyword_colors: Default::default(),
    }
}

/// The editor under a `preset_emacs` node, tagged with a preset as the Workspace's outer node does.
struct Wrap(Entity<OrgEditor>, &'static str);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context(self.1).size_full().child(self.0.clone())
    }
}

type Events = Rc<RefCell<Vec<EditorEvent>>>;

fn open(cx: &mut TestAppContext, text: &str, s: Startup, tag: &'static str) -> (AnyWindowHandle, Entity<OrgEditor>, Events, Subscription) {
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
                cx.new(|_| Wrap(ed, tag))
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

fn goto(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, p: usize) {
    ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

fn sel(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> Option<std::ops::Range<usize>> {
    ed.read_with(cx, |e, _| e.selection())
}

const EM: &str = "preset_emacs";
const WIN: &str = "preset_windows";

#[gpui_kit::test]
fn ctrl_space_then_motion_extends(cx: &mut TestAppContext) {
    let (win, ed, ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "ctrl-space");
    assert!(ev.borrow().contains(&EditorEvent::Message("Mark set".into())));
    assert_eq!(sel(cx, &ed), None);
    cx.simulate_keystrokes(win, "ctrl-f ctrl-f ctrl-f");
    assert_eq!(sel(cx, &ed), Some(4..7));
    assert_eq!(ed.read_with(cx, |e, _| e.mark()), Some((4, MarkKind::Command)));
    cx.simulate_keystrokes(win, "ctrl-g");
    assert_eq!(sel(cx, &ed), None);
    assert!(ev.borrow().contains(&EditorEvent::Message("Quit".into())));
}

#[gpui_kit::test]
fn ctrl_space_twice_deactivates(cx: &mut TestAppContext) {
    let (win, ed, ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "ctrl-space ctrl-space");
    assert_eq!(ed.read_with(cx, |e, _| e.mark()), None);
    assert!(ev.borrow().contains(&EditorEvent::Message("Mark deactivated".into())));
}

#[gpui_kit::test]
fn shift_select_and_unshifted_clear(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, WIN);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "shift-right shift-right");
    assert_eq!(sel(cx, &ed), Some(4..6));
    assert_eq!(ed.read_with(cx, |e, _| e.mark()), Some((4, MarkKind::Shift)));
    cx.simulate_keystrokes(win, "right");
    assert_eq!(sel(cx, &ed), None);
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 7);
}

#[gpui_kit::test]
fn emacs_shift_right_off_heading_selects(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, EM);
    goto(cx, &ed, 5);
    cx.simulate_keystrokes(win, "shift-right");
    assert_eq!(sel(cx, &ed), Some(5..6));
}

#[gpui_kit::test]
fn typing_replaces_selection(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "ctrl-space ctrl-f ctrl-f ctrl-f ctrl-f");
    assert_eq!(sel(cx, &ed), Some(4..8));
    cx.simulate_input(win, "X");
    assert_eq!(text(cx, &ed), "* A\nX\n");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 5);
    assert_eq!(sel(cx, &ed), None);
    assert_eq!(ed.read_with(cx, |e, _| e.mark()), None);
}

#[gpui_kit::test]
fn backspace_deletes_selection(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "ctrl-space ctrl-f ctrl-f");
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), "* A\ndy\n");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 4);
    // Delete does the same, and a reversed selection works.
    cx.simulate_keystrokes(win, "ctrl-space ctrl-f");
    cx.simulate_keystrokes(win, "delete");
    assert_eq!(text(cx, &ed), "* A\ny\n");
}

#[gpui_kit::test]
fn select_all_delete_keeps_bom(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "\u{FEFF}* A\nx\n", Startup::ShowAll, EM);
    cx.simulate_keystrokes(win, "ctrl-x h");
    assert_eq!(sel(cx, &ed), Some(3..9));
    cx.simulate_keystrokes(win, "backspace");
    assert_eq!(text(cx, &ed), "\u{FEFF}");
}

#[gpui_kit::test]
fn word_motion(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "one two-three", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    let p = |cx: &TestAppContext| ed.read_with(cx, |e, _| e.point());
    cx.simulate_keystrokes(win, "alt-f");
    assert_eq!(p(cx), 3);
    cx.simulate_keystrokes(win, "alt-f");
    assert_eq!(p(cx), 7);
    cx.simulate_keystrokes(win, "alt-f");
    assert_eq!(p(cx), 13);
    cx.simulate_keystrokes(win, "alt-b");
    assert_eq!(p(cx), 8);
}

#[gpui_kit::test]
fn exchange_point_and_mark(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "ctrl-space ctrl-f ctrl-f");
    cx.simulate_keystrokes(win, "ctrl-x ctrl-x");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 4);
    assert_eq!(ed.read_with(cx, |e, _| e.mark()), Some((6, MarkKind::Command)));
    assert_eq!(sel(cx, &ed), Some(4..6));
}

#[gpui_kit::test]
fn selection_spans_fold(cx: &mut TestAppContext) {
    let t = "* A\nbody\nmore\n* B\nb\n";
    let (win, ed, _ev, _s) = open(cx, t, Startup::Overview, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-space down");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), t.find("* B").unwrap());
    assert_eq!(sel(cx, &ed), Some(0..t.find("* B").unwrap()));
    assert!(ed.read_with(cx, |e, _| !e.drawn_rows().iter().any(|r| r.text == "body")));
}

/// Pixel position `chars` characters into `row` (the test font is 0.6 em wide, 16 px).
fn at_row(cx: &TestAppContext, ed: &Entity<OrgEditor>, row: usize, chars: usize) -> gpui_kit::Point<gpui_kit::Pixels> {
    let r = ed.read_with(cx, |e, _| e.drawn_rows()[row].clone());
    point(r.origin.x + px(chars as f32 * 0.6 * 16. + 1.), r.origin.y + px(10.))
}

#[gpui_kit::test]
fn drag_selects(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\nmore text\n", Startup::ShowAll, EM);
    let (from, to) = (at_row(cx, &ed, 1, 0), at_row(cx, &ed, 1, 4));
    let mut vcx = VisualTestContext::from_window(win, cx);
    vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert_eq!(sel(&vcx, &ed), Some(4..8));
    assert_eq!(ed.read_with(&vcx, |e, _| e.mark()), Some((4, MarkKind::Shift)));
    assert_eq!(ed.read_with(&vcx, |e, _| e.point()), 8);
    // A plain press afterwards clears the selection and places the point.
    vcx.simulate_click(at_row(&vcx, &ed, 2, 2), Modifiers::none());
    assert_eq!(sel(&vcx, &ed), None);
    assert_eq!(ed.read_with(&vcx, |e, _| e.point()), 11);
    // A move without the button down selects nothing.
    vcx.simulate_mouse_move(at_row(&vcx, &ed, 1, 3), None, Modifiers::none());
    assert_eq!(sel(&vcx, &ed), None);
}

#[gpui_kit::test]
fn shift_press_extends(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\nmore text\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    let pos = at_row(cx, &ed, 2, 3);
    let mut vcx = VisualTestContext::from_window(win, cx);
    vcx.simulate_click(pos, Modifiers::shift());
    assert_eq!(sel(&vcx, &ed), Some(4..12));
    assert_eq!(ed.read_with(&vcx, |e, _| e.mark()), Some((4, MarkKind::Shift)));
    // A second Shift+press keeps the anchor.
    vcx.simulate_click(at_row(&vcx, &ed, 1, 2), Modifiers::shift());
    assert_eq!(sel(&vcx, &ed), Some(4..6));
}

#[gpui_kit::test]
fn double_click_selects_word(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\nmore text\n", Startup::ShowAll, EM);
    let pos = at_row(cx, &ed, 2, 6);
    let mut vcx = VisualTestContext::from_window(win, cx);
    vcx.simulate_click(pos, Modifiers::none());
    vcx.simulate_event(MouseDownEvent { position: pos, modifiers: Modifiers::none(), button: MouseButton::Left, click_count: 2, first_mouse: false });
    vcx.simulate_event(MouseUpEvent { position: pos, modifiers: Modifiers::none(), button: MouseButton::Left, click_count: 2 });
    assert_eq!(sel(&vcx, &ed), Some(14..18));
}

#[gpui_kit::test]
fn selection_painted_on_drawn_rows(cx: &mut TestAppContext) {
    let mut t = String::from("* A\n");
    for i in 0..300 {
        t.push_str(&format!("line {i}\n"));
    }
    let (win, ed, _ev, _s) = open(cx, &t, Startup::ShowAll, EM);
    let rows_with_quads = |cx: &TestAppContext| -> Vec<usize> {
        let mut v: Vec<usize> = ed.read_with(cx, |e, _| e.drawn_quads().iter().map(|q| q.0).collect());
        v.sort();
        v.dedup();
        v
    };
    assert!(rows_with_quads(cx).is_empty());
    // Select from the start of line 1 to line 250, far outside the viewport.
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "ctrl-space");
    goto(cx, &ed, t.find("line 250").unwrap());
    assert!(sel(cx, &ed).is_some());
    cx.run_until_parked();
    let drawn = ed.read_with(cx, |e, _| e.drawn_rows().len());
    let rows = rows_with_quads(cx);
    assert!(drawn > 5 && drawn < 100, "drawn {drawn}");
    // Every drawn row after the heading is covered; nothing is painted for rows outside the viewport.
    assert_eq!(rows, (1..drawn).collect::<Vec<_>>());
}
