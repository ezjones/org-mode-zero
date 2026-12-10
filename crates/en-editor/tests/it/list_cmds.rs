use en_editor::{EditorEvent, EditorTheme, MotionEvent, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext, Window, WindowBounds,
    WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};
use std::cell::RefCell;
use std::path::PathBuf;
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

struct Wrap(Entity<OrgEditor>, &'static str);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context(self.1).size_full().child(self.0.clone())
    }
}

struct Rig {
    win: AnyWindowHandle,
    ed: Entity<OrgEditor>,
    motions: Rc<RefCell<Vec<MotionEvent>>>,
    echoes: Rc<RefCell<Vec<String>>>,
    _s: Vec<Subscription>,
}

fn file() -> PathBuf {
    PathBuf::from("/tmp/emacsnext-list-cmds-test/a.org")
}

fn open_in(cx: &mut TestAppContext, text: &str, s: Startup, preset: &'static str) -> Rig {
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
                let ed = cx.new(|cx| OrgEditor::new(doc, Some(file()), InitialFold::Startup(s), theme(), cx));
                cx.new(|_| Wrap(ed, preset))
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
    let motions: Rc<RefCell<Vec<MotionEvent>>> = Default::default();
    let echoes: Rc<RefCell<Vec<String>>> = Default::default();
    let (m, e) = (motions.clone(), echoes.clone());
    let s1 = cx.update(|cx| cx.subscribe(&ed, move |_, ev: &MotionEvent, _| m.borrow_mut().push(ev.clone())));
    let s2 = cx.update(|cx| {
        cx.subscribe(&ed, move |_, ev: &EditorEvent, _| {
            if let EditorEvent::Message(t) = ev {
                e.borrow_mut().push(t.clone())
            }
        })
    });
    Rig { win, ed, motions, echoes, _s: vec![s1, s2] }
}

fn open(cx: &mut TestAppContext, text: &str) -> Rig {
    open_in(cx, text, Startup::ShowAll, "preset_emacs")
}

fn text(cx: &TestAppContext, r: &Rig) -> String {
    r.ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

fn point_of(cx: &TestAppContext, r: &Rig) -> usize {
    r.ed.read_with(cx, |e, _| e.point())
}

fn goto(cx: &mut TestAppContext, r: &Rig, p: usize) {
    r.ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

fn keys(cx: &mut TestAppContext, r: &Rig, k: &str) {
    cx.simulate_keystrokes(r.win, k);
    cx.run_until_parked();
}

fn toggled(offset: usize, checked: bool) -> MotionEvent {
    MotionEvent::CheckboxToggled { file: file(), offset, checked }
}

fn finished(offset: usize) -> MotionEvent {
    MotionEvent::ListFinished { file: file(), offset, from_user: true }
}

#[gpui_kit::test]
fn ctrl_ret_on_item_inserts_item(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n- a\n- b\n");
    goto(cx, &r, 7);
    keys(cx, &r, "ctrl-enter");
    assert_eq!(text(cx, &r), "* H\n- a\n- \n- b\n");
    assert_eq!(point_of(cx, &r), 10);
}

#[gpui_kit::test]
fn ctrl_c_ret_on_item_inserts_heading(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n- a\n- b\n");
    goto(cx, &r, 7);
    keys(cx, &r, "ctrl-c enter");
    assert_eq!(text(cx, &r), "* H\n- a\n- b\n* \n");
}

#[gpui_kit::test]
fn ctrl_c_ret_in_table_inserts_heading(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n| a | b |\n");
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c enter");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n* \n");
}

#[test]
fn mx_insert_heading_respect_content_is_the_heading_command() {
    // M-x org-insert-heading-respect-content must not share the item-aware C-RET command id.
    let c = en_ext::command_by_name("org-insert-heading-respect-content").unwrap();
    let ctrl_ret = en_ext::bindings(en_ext::Preset::Emacs)
        .into_iter()
        .find(|b| b.keys == "ctrl-enter")
        .unwrap();
    assert_ne!(c.id, ctrl_ret.command);
    let cc = en_ext::bindings(en_ext::Preset::Emacs).into_iter().find(|b| b.keys == "ctrl-c enter").unwrap();
    assert_eq!(c.id, cc.command);
}

#[gpui_kit::test]
fn ctrl_ret_on_heading_still_inserts_heading(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n- a\n");
    goto(cx, &r, 2);
    keys(cx, &r, "ctrl-enter");
    let t = text(cx, &r);
    assert!(t.ends_with("\n* \n"), "{t:?}");
    assert!(t.starts_with("* H\n- a\n"), "{t:?}");
}

#[gpui_kit::test]
fn ctrl_shift_ret_adds_checkbox(cx: &mut TestAppContext) {
    let r = open(cx, "- a\n");
    goto(cx, &r, 3);
    keys(cx, &r, "ctrl-shift-enter");
    assert_eq!(text(cx, &r), "- a\n- [ ] \n");
    // On a heading the same key is plan 5's TODO heading.
    let h = open(cx, "* H\n");
    goto(cx, &h, 2);
    keys(cx, &h, "ctrl-shift-enter");
    assert!(text(cx, &h).contains("* TODO "), "{:?}", text(cx, &h));
}

#[gpui_kit::test]
fn ctrl_ret_on_item_with_caret_on_timestamp_inserts_item(cx: &mut TestAppContext) {
    let r = open(cx, "- call <2026-11-21 Sat>\n- z\n");
    goto(cx, &r, 12);
    keys(cx, &r, "ctrl-enter");
    assert_eq!(text(cx, &r), "- call <2026-11-21 Sat>\n- \n- z\n");
}

#[gpui_kit::test]
fn meta_arrows_on_item_vs_heading(cx: &mut TestAppContext) {
    // Emacs preset keys: M-Up moves the item, M-Right indents it alone.
    let r = open(cx, "- a\n- b\n");
    goto(cx, &r, 5);
    keys(cx, &r, "alt-up");
    assert_eq!(text(cx, &r), "- b\n- a\n");
    let r = open(cx, "- a\n- b\n");
    goto(cx, &r, 5);
    keys(cx, &r, "alt-right");
    assert_eq!(text(cx, &r), "- a\n  - b\n");
    keys(cx, &r, "alt-left");
    assert_eq!(text(cx, &r), "- a\n- b\n");
    // M-S-Right takes the children along; M-Left on the first item cannot move alone.
    let r = open(cx, "- a\n- b\n  - c\n");
    goto(cx, &r, 5);
    keys(cx, &r, "alt-shift-right");
    assert_eq!(text(cx, &r), "- a\n  - b\n    - c\n");
    // Headings keep plan 5's behaviour.
    let r = open(cx, "* a\n* b\n");
    goto(cx, &r, 5);
    keys(cx, &r, "alt-up");
    assert_eq!(text(cx, &r), "* b\n* a\n");
    // Windows keys act by the same command ids: M-S-Up is move_subtree_up, M-S-Left promote_subtree.
    let w = open_in(cx, "- a\n- b\n", Startup::ShowAll, "preset_windows");
    goto(cx, &w, 5);
    keys(cx, &w, "alt-shift-up");
    assert_eq!(text(cx, &w), "- b\n- a\n");
    let w = open_in(cx, "- a\n  - b\n    - c\n", Startup::ShowAll, "preset_windows");
    goto(cx, &w, 6);
    keys(cx, &w, "alt-shift-left");
    assert_eq!(text(cx, &w), "- a\n- b\n  - c\n");
}

#[gpui_kit::test]
fn meta_arrows_on_text_keep_plan5(cx: &mut TestAppContext) {
    let r = open(cx, "* A\ntext\n");
    goto(cx, &r, 6);
    keys(cx, &r, "alt-right");
    assert_eq!(text(cx, &r), "* A\ntext\n");
    assert_eq!(r.motions.borrow().len(), 0);
}

#[gpui_kit::test]
fn tick_is_one_undo_step(cx: &mut TestAppContext) {
    let t = "* H [0/2]\n- [ ] a\n- [ ] b\n";
    let r = open(cx, t);
    goto(cx, &r, 14);
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(text(cx, &r), "* H [1/2]\n- [X] a\n- [ ] b\n");
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), t);
    assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn tick_toggle_key_c_c_c_x_c_b(cx: &mut TestAppContext) {
    let r = open(cx, "- [ ] a\n");
    goto(cx, &r, 4);
    keys(cx, &r, "ctrl-c ctrl-x ctrl-b");
    assert_eq!(text(cx, &r), "- [X] a\n");
    keys(cx, &r, "ctrl-c ctrl-x ctrl-b");
    assert_eq!(text(cx, &r), "- [ ] a\n");
}

#[gpui_kit::test]
fn narrowed_tick_updates_inside_only(cx: &mut TestAppContext) {
    let t = "* P [0/1]\n** Q [0/1]\n- [ ] a\n";
    let r = open(cx, t);
    r.ed.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    goto(cx, &r, 26);
    keys(cx, &r, "ctrl-c ctrl-c");
    let got = text(cx, &r);
    assert!(got.starts_with("* P [0/1]\n"), "{got:?}");
    assert!(got.ends_with("** Q [1/1]\n- [X] a\n"), "{got:?}");
}

#[gpui_kit::test]
fn tick_emits_checkbox_then_list_finished(cx: &mut TestAppContext) {
    // The last open box of a list under a heading finishes the heading's list.
    let r = open(cx, "* H\n- [ ] a\n- [X] b\n");
    goto(cx, &r, 9);
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(text(cx, &r), "* H\n- [X] a\n- [X] b\n");
    assert_eq!(*r.motions.borrow(), vec![toggled(6, true), finished(0)]);
    // Unticking finishes nothing.
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(*r.motions.borrow().last().unwrap(), toggled(6, false));
    assert_eq!(r.motions.borrow().len(), 3);
    // A box that leaves another open: one event.
    let r = open(cx, "- [ ] a\n- [ ] b\n");
    goto(cx, &r, 4);
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(*r.motions.borrow(), vec![toggled(2, true)]);
    // A nested last child finishes its parent item; the event names the parent's line.
    let r = open(cx, "- [ ] p\n  - [ ] a\n  - [X] b\n- [ ] q\n");
    goto(cx, &r, 12);
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(text(cx, &r), "- [X] p\n  - [X] a\n  - [X] b\n- [ ] q\n");
    assert_eq!(*r.motions.borrow(), vec![toggled(12, true), finished(0)]);
}

#[gpui_kit::test]
fn fold_revealed_when_tick_inside_fold(cx: &mut TestAppContext) {
    let r = open_in(cx, "* A\n- [ ] a\n", Startup::Overview, "preset_emacs");
    let hidden = r.ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|r| r.text).collect::<Vec<_>>());
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    r.ed.update(cx, |e, cx| e.set_point(9, cx));
    keys(cx, &r, "ctrl-c ctrl-c");
    // The caret cannot sit inside the fold, so the tick has nothing to act on and the fold stays.
    assert_eq!(text(cx, &r), "* A\n- [ ] a\n");
    assert_eq!(point_of(cx, &r), 0);
    assert_eq!(r.ed.read_with(cx, |e, _| e.drawn_rows().len()), 1);
}

#[gpui_kit::test]
fn typing_after_tick_undoes_separately(cx: &mut TestAppContext) {
    let r = open(cx, "- [ ] a\n");
    goto(cx, &r, 7);
    keys(cx, &r, "ctrl-c ctrl-c");
    cx.simulate_input(r.win, "x");
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "- [X] ax\n");
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), "- [X] a\n");
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), "- [ ] a\n");
}

#[gpui_kit::test]
fn ctrl_c_ctrl_c_on_text_echoes_nothing_useful(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nplain\n");
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(text(cx, &r), "* H\nplain\n");
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("`C-c C-c' can do nothing useful here"));
    assert!(r.motions.borrow().is_empty());
}

#[gpui_kit::test]
fn ctrl_c_minus_on_text_makes_item(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nplain\n");
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c -");
    assert_eq!(text(cx, &r), "* H\n- plain\n");
}

#[gpui_kit::test]
fn ctrl_c_minus_cycles_bullet_of_list(cx: &mut TestAppContext) {
    let r = open(cx, "- a\n- b\n");
    goto(cx, &r, 1);
    keys(cx, &r, "ctrl-c -");
    assert_eq!(text(cx, &r), "+ a\n+ b\n");
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), "- a\n- b\n");
    assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn ctrl_c_minus_on_heading_refuses(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n");
    goto(cx, &r, 2);
    keys(cx, &r, "ctrl-c -");
    assert_eq!(text(cx, &r), "* H\n");
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Not on a list item"));
}

#[gpui_kit::test]
fn ctrl_c_minus_on_table_is_hline(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n| a | b |\n");
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c -");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n|---+---|\n");
}
