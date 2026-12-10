use en_editor::{EditorEvent, EditorTheme, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext,
    Window, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Dest, Document, Startup};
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



const EM: &str = "preset_emacs";
const WIN: &str = "preset_windows";
const MAC: &str = "preset_macos";
const NOSIB: &str = "Cannot move past superior level or boundary";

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

fn at(cx: &TestAppContext, ed: &Entity<OrgEditor>, needle: &str) -> usize {
    text(cx, ed).find(needle).unwrap()
}

fn msgs(ev: &Events) -> Vec<String> {
    ev.borrow().iter().filter_map(|e| if let EditorEvent::Message(m) = e { Some(m.clone()) } else { None }).collect()
}

fn folds(cx: &TestAppContext, ed: &Entity<OrgEditor>, n: usize) -> Vec<org_view::Local> {
    ed.read_with(cx, |e, _| e.view().head_folds(0..n).into_iter().map(|f| f.local).collect())
}

fn row_texts(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> Vec<String> {
    ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|r| r.text).collect())
}

#[gpui_kit::test]
fn promote_demote_heading_only(cx: &mut TestAppContext) {
    let t = "* a\n** b\n*** c\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "alt-right");
    assert_eq!(text(cx, &ed), "* a\n*** b\n*** c\n");
    assert_eq!(point_of(cx, &ed), 4);
    cx.simulate_keystrokes(win, "alt-left");
    assert_eq!(text(cx, &ed), t);
    assert!(ev.borrow().contains(&EditorEvent::OutlineChanged));
}

#[gpui_kit::test]
fn subtree_relevel(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* a\n** b\n*** c\n", Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "alt-shift-right");
    assert_eq!(text(cx, &ed), "* a\n*** b\n**** c\n");
    cx.simulate_keystrokes(win, "alt-shift-left");
    assert_eq!(text(cx, &ed), "* a\n** b\n*** c\n");
}

#[gpui_kit::test]
fn body_line_alt_left_is_word_motion(cx: &mut TestAppContext) {
    let t = "* a\nhello world\n";
    let (win, ed, _ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, t.len() - 1);
    cx.simulate_keystrokes(win, "alt-left");
    assert_eq!(point_of(cx, &ed), 10);
    assert_eq!(text(cx, &ed), t);
}

#[gpui_kit::test]
fn move_keeps_folds(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\nx\n* B\ny\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "shift-tab shift-tab");
    cx.simulate_keystrokes(win, "shift-tab");
    ed.update(cx, |e, cx| e.fold_heads(0..1, cx));
    ed.update(cx, |e, cx| e.set_point(0, cx));
    let before = folds(cx, &ed, 2);
    assert_eq!(before[0], org_view::Local::Folded);
    assert_ne!(before[1], org_view::Local::Folded);
    cx.simulate_keystrokes(win, "alt-down");
    assert_eq!(text(cx, &ed), "* B\ny\n* A\nx\n");
    assert_eq!(folds(cx, &ed, 2), vec![before[1], before[0]]);
    assert_eq!(point_of(cx, &ed), at(cx, &ed, "* A"));
}

#[gpui_kit::test]
fn promote_keeps_folds(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\n** B\nx\n** C\ny\n", Startup::ShowAll, EM);
    ed.update(cx, |e, cx| e.fold_heads(1..2, cx));
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "alt-left");
    assert_eq!(text(cx, &ed), "* A\n* B\nx\n** C\ny\n");
    assert_eq!(folds(cx, &ed, 3)[1], org_view::Local::Folded);
    assert_ne!(folds(cx, &ed, 3)[2], org_view::Local::Folded);
}

#[gpui_kit::test]
fn move_down_deep_is_no_sibling(cx: &mut TestAppContext) {
    let t = "* A\n*** deep\n** mid\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "alt-down");
    assert_eq!(msgs(&ev), [NOSIB]);
    assert_eq!(text(cx, &ed), t);
}

#[gpui_kit::test]
fn move_on_body_line_not_on_heading(cx: &mut TestAppContext) {
    let t = "* A\nbody\n* B\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, 5);
    cx.simulate_keystrokes(win, "alt-down");
    assert_eq!(msgs(&ev), ["Not on a heading"]);
    cx.simulate_keystrokes(win, "alt-shift-right");
    assert_eq!(msgs(&ev), ["Not on a heading", "Not on a heading"]);
    assert_eq!(text(cx, &ed), t);
}

#[gpui_kit::test]
fn undo_move_is_one_step(cx: &mut TestAppContext) {
    let t = "* A\nx\n** A1\n* B\ny\n";
    let (win, ed, _ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "alt-down");
    assert_ne!(text(cx, &ed), t);
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx)));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), t);
    assert!(!ed.read_with(cx, |e, cx| e.is_dirty(cx)));
    assert!(row_texts(cx, &ed).iter().any(|r| r.contains("* A")));
}

#[gpui_kit::test]
fn narrowed_root_move_refused(cx: &mut TestAppContext) {
    let t = "* A\n** a1\n** a2\n* B\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-x n s");
    assert!(ed.read_with(cx, |e, _| e.view().narrowed().is_some()));
    cx.simulate_keystrokes(win, "alt-down");
    assert_eq!(msgs(&ev), ["Narrowed to A", NOSIB]); // main (#116) echoes the narrow
    assert_eq!(text(cx, &ed), t);
    goto(cx, &ed, 4);
    cx.simulate_keystrokes(win, "alt-down");
    assert_eq!(text(cx, &ed), "* A\n** a2\n** a1\n* B\n");
    assert!(ed.read_with(cx, |e, _| e.view().narrowed().is_some()));
    // A new heading at the narrowed root's level would land outside it.
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-enter");
    assert_eq!(msgs(&ev), ["Narrowed to A", NOSIB, NOSIB]);
    assert_eq!(text(cx, &ed), "* A\n** a2\n** a1\n* B\n");
}

#[gpui_kit::test]
fn insert_heading_ctrl_enter(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "* A\n** c\nbody\n* B\n", Startup::ShowAll, EM);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "shift-tab shift-tab shift-tab");
    ed.update(cx, |e, cx| e.fold_heads(0..1, cx));
    ed.update(cx, |e, cx| e.set_point(0, cx));
    cx.simulate_keystrokes(win, "ctrl-enter");
    let t = text(cx, &ed);
    assert_eq!(t, "* A\n** c\nbody\n* \n* B\n");
    assert_eq!(point_of(cx, &ed), t.find("* \n").unwrap() + 2);
    assert!(row_texts(cx, &ed).iter().any(|r| r.trim() == "*" || r.starts_with("* ") && r.trim().len() <= 2), "{:?}", row_texts(cx, &ed));
}

#[gpui_kit::test]
fn insert_heading_crlf_and_bom(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "\u{FEFF}* A\r\nx\r\n", Startup::ShowAll, EM);
    goto(cx, &ed, 3);
    cx.simulate_keystrokes(win, "ctrl-enter");
    let t = text(cx, &ed);
    assert!(t.starts_with("\u{FEFF}* A\r\nx\r\n* "), "{t:?}");
    assert!(!t.replace("\r\n", "").contains('\n'), "{t:?}");
    assert_eq!(t.matches('\u{FEFF}').count(), 1);
}

#[gpui_kit::test]
fn insert_todo_heading_keys(cx: &mut TestAppContext) {
    for keys in ["ctrl-shift-enter", "alt-shift-enter"] {
        let (win, ed, _ev, _s) = open(cx, "* A\n", Startup::ShowAll, EM);
        goto(cx, &ed, 0);
        cx.simulate_keystrokes(win, keys);
        assert_eq!(text(cx, &ed), "* A\n* TODO \n", "{keys}");
    }
}

#[gpui_kit::test]
fn read_only_refuses(cx: &mut TestAppContext) {
    let t = "* A\n* B\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::ShowAll, EM);
    ed.update(cx, |e, cx| e.set_read_only(true, cx));
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "alt-down");
    assert_eq!(msgs(&ev), ["Buffer is read-only"]);
    assert_eq!(text(cx, &ed), t);
}

#[gpui_kit::test]
fn keys_per_preset(cx: &mut TestAppContext) {
    let t = "* A\n* B\n";
    let moved = "* B\n* A\n";
    let (win, ed, _ev, _s) = open(cx, t, Startup::ShowAll, WIN);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "alt-shift-down");
    assert_eq!(text(cx, &ed), moved);
    cx.simulate_keystrokes(win, "alt-shift-up");
    assert_eq!(text(cx, &ed), t);
    cx.simulate_keystrokes(win, "ctrl-enter");
    assert_eq!(text(cx, &ed), "* A\n* \n* B\n");
    let (win, ed, _ev, _s) = open(cx, t, Startup::ShowAll, MAC);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "ctrl-cmd-down");
    assert_eq!(text(cx, &ed), moved);
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "cmd-enter");
    assert_eq!(text(cx, &ed), "* B\n* \n* A\n");
}

#[gpui_kit::test]
fn arrival_undo_is_one_step(cx: &mut TestAppContext) {
    let t = "* T\n";
    let (win, ed, ev, _s) = open(cx, t, Startup::ShowAll, EM);
    let doc = ed.read_with(cx, |e, cx| e.document(cx).clone());
    let ins = org_core::insert_at(&doc, Dest::Into(0), "* X\nbody\n", 1).unwrap();
    let inserted: String = ins.splices.iter().map(|s| s.insert.clone()).collect();
    assert!(ed.update(cx, |e, cx| e.apply_arrival(ins, "NOTE".into(), cx)));
    let after = text(cx, &ed);
    assert_ne!(after, t);
    ed.update(cx, |e, cx| e.set_point(0, cx));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), t, "one undo restores the bytes");
    assert_eq!(ed.read_with(cx, |e, _| e.kill_ring().entries()[0].to_string()), inserted);
    assert_eq!(msgs(&ev).last().map(String::as_str), Some("NOTE"));
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()), Some(inserted));
    ed.update(cx, |e, cx| e.redo(cx));
    assert_eq!(text(cx, &ed), after, "redo re-applies it");
}

#[gpui_kit::test]
fn shifted_punctuation_both_forms(cx: &mut TestAppContext) {
    // Both spellings of a shifted key reach the same command; `C-c !` asks for a date, `C-c |` asks for a table size.
    for form in ["!", "shift-1"] {
        let (win, ed, ev, _s) = open(cx, "* A\n", Startup::ShowAll, EM);
        goto(cx, &ed, 0);
        cx.simulate_keystrokes(win, &format!("ctrl-c {form}"));
        assert!(ev.borrow().iter().any(|e| matches!(e, EditorEvent::AskDate { .. })), "{form}");
    }
    for (cmd, forms) in [("ctrl-c", ["|", "shift-\\"])] {
        for form in forms {
            let (win, ed, ev, _s) = open(cx, "* A\n", Startup::ShowAll, EM);
            goto(cx, &ed, 0);
            cx.simulate_keystrokes(win, &format!("{cmd} {}", form.trim()));
            assert!(ev.borrow().iter().any(|e| matches!(e, EditorEvent::AskTableSize { .. })), "{form}");
        }
    }
}

#[gpui_kit::test]
fn link_hover_emits_only_on_change(cx: &mut TestAppContext) {
    const TEXT: &str = "see [[file:b.org][bee]] end\n";
    let (_win, ed, events, _sub) = open(cx, TEXT, Startup::ShowAll, "preset_emacs");
    let link = TEXT.find("bee").unwrap();
    let at = point(px(1.), px(2.));
    let hover = |cx: &mut TestAppContext, offset: Option<usize>| {
        ed.update(cx, |e, cx| e.hover_link_at(offset, |_| at, cx));
        cx.run_until_parked();
    };
    let seen = || -> Vec<Option<String>> {
        events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                EditorEvent::LinkHover { target, .. } => Some(target.clone()),
                _ => None,
            })
            .collect()
    };
    let on = Some("file:b.org".to_string());
    hover(cx, Some(0));
    assert!(seen().is_empty(), "no link, nothing said");
    hover(cx, Some(link));
    hover(cx, Some(link + 1));
    assert_eq!(seen(), [on.clone()]);
    hover(cx, Some(0));
    hover(cx, None);
    assert_eq!(seen(), [on.clone(), None]);
    hover(cx, Some(link));
    ed.update(cx, |e, cx| e.set_point(TEXT.len() - 1, cx));
    cx.run_until_parked();
    assert_eq!(seen(), [on.clone(), None, on.clone(), None], "a caret move drops it");
    hover(cx, Some(link));
    assert_eq!(seen().last(), Some(&on), "and the same link can show again");
}
