use en_editor::{EditorEvent, EditorTheme, OrgEditor};
use gpui_kit::{
    div, ClipboardItem, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla,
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


const EM: &str = "preset_emacs";
const WIN: &str = "preset_windows";

fn clip(cx: &TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|i| i.text())
}

fn ring(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> Vec<String> {
    ed.read_with(cx, |e, _| e.kill_ring().entries().into_iter().map(String::from).collect())
}

fn msgs(ev: &Events) -> Vec<String> {
    ev.borrow().iter().filter_map(|e| if let EditorEvent::Message(m) = e { Some(m.clone()) } else { None }).collect()
}

#[gpui_kit::test]
fn ctrl_k_twice_appends(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "ab\ncd\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-k ctrl-k");
    assert_eq!(text(cx, &ed), "cd\n");
    assert_eq!(ring(cx, &ed)[0], "ab\n");
    assert_eq!(clip(cx).as_deref(), Some("ab\n"));
}

#[gpui_kit::test]
fn ctrl_y_yanks_last_kill(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "ab\ncd\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-k ctrl-e ctrl-y");
    assert_eq!(text(cx, &ed), "ab\ncd\n");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 2);
}

#[gpui_kit::test]
fn alt_y_cycles(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "one\ntwo\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-k ctrl-f ctrl-k");
    assert_eq!(text(cx, &ed), "\n\n");
    cx.simulate_keystrokes(win, "ctrl-y");
    assert_eq!(text(cx, &ed), "\ntwo\n");
    cx.simulate_keystrokes(win, "alt-y");
    assert_eq!(text(cx, &ed), "\none\n");
    cx.simulate_keystrokes(win, "alt-y");
    assert_eq!(text(cx, &ed), "\ntwo\n");
}

#[gpui_kit::test]
fn alt_y_not_after_yank(cx: &mut TestAppContext) {
    let (win, ed, ev, _s) = open(cx, "ab\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-k alt-y");
    assert!(msgs(&ev).contains(&"Previous command was not a yank".to_string()));
    assert_eq!(text(cx, &ed), "\n");
}

#[gpui_kit::test]
fn yank_takes_external_clipboard(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "ab\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.write_to_clipboard(ClipboardItem::new_string("ext".into()));
    cx.simulate_keystrokes(win, "ctrl-y");
    assert_eq!(text(cx, &ed), "extab\n");
    assert_eq!(ring(cx, &ed)[0], "ext");
}

#[gpui_kit::test]
fn kill_region_across_fold_takes_hidden_bytes(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n* B\n", Startup::Overview, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-space");
    goto(cx, &ed, 9);
    cx.simulate_keystrokes(win, "ctrl-w");
    assert_eq!(clip(cx).as_deref(), Some("* A\nbody\n"));
    assert!(text(cx, &ed).starts_with("* B"));
}

#[gpui_kit::test]
fn copy_of_concealed_link_is_raw(cx: &mut TestAppContext) {
    let t = "[[https://x.org][X]]\n";
    let (win, ed, _ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-space");
    goto(cx, &ed, t.len() - 1);
    cx.simulate_keystrokes(win, "alt-w");
    assert_eq!(clip(cx).as_deref(), Some("[[https://x.org][X]]"));
    assert_eq!(ed.read_with(cx, |e, _| e.mark()), None);
    assert_eq!(text(cx, &ed), t);
}

#[gpui_kit::test]
fn cut_and_copy_need_region(cx: &mut TestAppContext) {
    let (win, ed, ev, _s) = open(cx, "ab\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-w alt-w");
    let n = msgs(&ev).iter().filter(|m| *m == "The mark is not active").count();
    assert_eq!(n, 2);
    assert_eq!(text(cx, &ed), "ab\n");
}

#[gpui_kit::test]
fn paste_converts_newlines_crlf(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "a\r\nb\r\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.write_to_clipboard(ClipboardItem::new_string("x\ny".into()));
    cx.simulate_keystrokes(win, "ctrl-y");
    assert_eq!(text(cx, &ed), "x\r\nya\r\nb\r\n");
}

#[gpui_kit::test]
fn windows_cut_copy_paste(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll, WIN);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "shift-right shift-right shift-right shift-right ctrl-c");
    assert_eq!(clip(cx).as_deref(), Some("body"));
    assert_eq!(text(cx, &ed), "* A\nbody\n");
    cx.simulate_keystrokes(win, "shift-left shift-left shift-left shift-left ctrl-x");
    assert_eq!(text(cx, &ed), "* A\n\n");
    assert_eq!(clip(cx).as_deref(), Some("body"));
    cx.simulate_keystrokes(win, "ctrl-v");
    assert_eq!(text(cx, &ed), "* A\nbody\n");
}

#[gpui_kit::test]
fn kill_ring_keeps_120(cx: &mut TestAppContext) {
    let t: String = (0..130).map(|i| format!("x{i}\n")).collect();
    let (win, ed, _ev, _s) = open(cx, &t, Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    for _ in 0..130 {
        cx.simulate_keystrokes(win, "ctrl-k ctrl-f");
    }
    let r = ring(cx, &ed);
    assert_eq!(r.len(), 120);
    assert_eq!(r[0], "x129");
    assert_eq!(r[119], "x10");
}

#[gpui_kit::test]
fn open_line_keeps_point(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "abcd\n", Startup::ShowAll, EM);
    goto(cx, &ed, 2);
    cx.simulate_keystrokes(win, "ctrl-o");
    assert_eq!(text(cx, &ed), "ab\ncd\n");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 2);
}

#[gpui_kit::test]
fn kill_word_and_backward_kill_word(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "one two three\n", Startup::ShowAll, EM);
    goto(cx, &ed, 3);
    cx.simulate_keystrokes(win, "alt-d");
    assert_eq!(text(cx, &ed), "one three\n");
    assert_eq!(ring(cx, &ed)[0], " two");
    cx.simulate_keystrokes(win, "alt-backspace");
    assert_eq!(text(cx, &ed), " three\n");
    // consecutive: backward kill prepends
    assert_eq!(ring(cx, &ed)[0], "one two");
}

#[gpui_kit::test]
fn kill_line_on_folded_heading_end_reveals(cx: &mut TestAppContext) {
    let (win, ed, ev, _s) = open(cx, "* A\nbody\n* B\n", Startup::Overview, EM);
    goto(cx, &ed, 3);
    cx.simulate_keystrokes(win, "ctrl-k");
    assert_eq!(text(cx, &ed), "* A\nbody\n* B\n");
    assert!(ed.read_with(cx, |e, _| e.drawn_rows().iter().any(|r| r.text == "body")));
    assert!(msgs(&ev).iter().any(|m| m.starts_with("Folded text revealed")));
    assert!(ring(cx, &ed).is_empty());
}

#[gpui_kit::test]
fn each_kill_and_yank_is_one_undo_step(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "ab\ncd\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-k ctrl-k ctrl-y");
    assert_eq!(text(cx, &ed), "ab\ncd\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), "cd\n");
}
