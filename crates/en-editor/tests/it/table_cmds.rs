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
    asks: Rc<RefCell<Vec<EditorEvent>>>,
    _s: Vec<Subscription>,
}

fn file() -> PathBuf {
    PathBuf::from("/tmp/emacsnext-table-cmds-test/a.org")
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
    let asks: Rc<RefCell<Vec<EditorEvent>>> = Default::default();
    let (m, e, ak) = (motions.clone(), echoes.clone(), asks.clone());
    let s1 = cx.update(|cx| cx.subscribe(&ed, move |_, ev: &MotionEvent, _| m.borrow_mut().push(ev.clone())));
    let s2 = cx.update(|cx| {
        cx.subscribe(&ed, move |_, ev: &EditorEvent, _| {
            match ev {
                EditorEvent::Message(t) => e.borrow_mut().push(t.clone()),
                EditorEvent::AskTableSize { .. } => ak.borrow_mut().push(ev.clone()),
                _ => {}
            }
        })
    });
    Rig { win, ed, motions, echoes, asks, _s: vec![s1, s2] }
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

fn can_undo(cx: &TestAppContext, r: &Rig) -> bool {
    r.ed.read_with(cx, |e, cx| e.can_undo(cx))
}

fn version(cx: &TestAppContext, r: &Rig) -> u64 {
    r.ed.read_with(cx, |e, cx| e.version(cx))
}

fn realigned(first_row: usize, last_row: usize) -> MotionEvent {
    MotionEvent::TableRealigned { file: file(), first_row, last_row }
}

fn heads(cx: &TestAppContext, r: &Rig) -> Vec<String> {
    r.ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|x| x.text).filter(|t| t.starts_with('*')).collect())
}

const T2: &str = "* H\n| a | b |\n| c | d |\n";

#[gpui_kit::test]
fn tab_in_cell_moves_and_realigns(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n|a|b|\n|cc|d|\n");
    goto(cx, &r, 5);
    keys(cx, &r, "tab");
    assert_eq!(text(cx, &r), "* H\n| a  | b |\n| cc | d |\n");
    assert_eq!(point_of(cx, &r), 11);
}

#[gpui_kit::test]
fn shift_tab_in_table_goes_to_previous_cell(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 10);
    keys(cx, &r, "shift-tab");
    assert_eq!(text(cx, &r), T2);
    assert_eq!(point_of(cx, &r), 6);
}

#[gpui_kit::test]
fn tab_on_text_still_cycles(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nbody\n");
    goto(cx, &r, 6);
    keys(cx, &r, "tab");
    assert_eq!(text(cx, &r), "* H\nbody\n");
    assert_eq!(point_of(cx, &r), 6);
    assert!(r.motions.borrow().is_empty());
    assert!(r.echoes.borrow().is_empty());
}

#[gpui_kit::test]
fn tab_on_heading_still_cycles(cx: &mut TestAppContext) {
    let r = open(cx, "* A\n** B\nbody\n* C\n");
    goto(cx, &r, 1);
    keys(cx, &r, "tab");
    assert_eq!(heads(cx, &r), ["* A …", "* C"]);
    assert_eq!(text(cx, &r), "* A\n** B\nbody\n* C\n");
}

#[gpui_kit::test]
fn ret_in_table_next_row(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 10);
    keys(cx, &r, "enter");
    assert_eq!(text(cx, &r), T2);
    assert_eq!(point_of(cx, &r), 20);
}

#[gpui_kit::test]
fn ret_on_text_still_newline(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nabc\n");
    goto(cx, &r, 5);
    keys(cx, &r, "enter");
    assert_eq!(text(cx, &r), "* H\na\nbc\n");
}

#[gpui_kit::test]
fn meta_down_in_table_moves_row_not_heading(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n| a |\n| b |\n* K\n");
    goto(cx, &r, 6);
    keys(cx, &r, "alt-down");
    assert_eq!(text(cx, &r), "* H\n| b |\n| a |\n* K\n");
    assert_eq!(heads(cx, &r), ["* H", "* K"]);
}

#[gpui_kit::test]
fn meta_left_in_table_moves_column_not_word(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 10);
    keys(cx, &r, "alt-left");
    assert_eq!(text(cx, &r), "* H\n| b | a |\n| d | c |\n");
}

#[gpui_kit::test]
fn meta_shift_right_inserts_column(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "alt-shift-right");
    let t = text(cx, &r);
    let rows: Vec<&str> = t.lines().skip(1).collect();
    assert_eq!(rows.len(), 2);
    for (row, old) in rows.iter().zip(["| a | b |", "| c | d |"]) {
        assert_eq!(row.matches('|').count(), 4, "{row}");
        assert!(row.ends_with(old), "{row}");
    }
}

#[gpui_kit::test]
fn meta_shift_left_deletes_column(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "alt-shift-left");
    assert_eq!(text(cx, &r), "* H\n| b |\n| d |\n");
}

#[gpui_kit::test]
fn ctrl_c_minus_in_table_is_hline(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c -");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n|---+---|\n| c | d |\n");
    assert_eq!(point_of(cx, &r), 6);
}

#[gpui_kit::test]
fn ctrl_c_ctrl_c_in_table_realigns(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n|a|b|\n|cc|d|\n");
    goto(cx, &r, 5);
    keys(cx, &r, "ctrl-c ctrl-c");
    assert_eq!(text(cx, &r), "* H\n| a  | b |\n| cc | d |\n");
}

#[gpui_kit::test]
fn ctrl_c_pipe_with_region_converts(cx: &mut TestAppContext) {
    let r = open(cx, "* H\na b\nc d\n");
    goto(cx, &r, 4);
    keys(cx, &r, "ctrl-space");
    keys(cx, &r, "down end");
    keys(cx, &r, "ctrl-c |");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n| c | d |\n");
    assert!(r.asks.borrow().is_empty());
}

#[gpui_kit::test]
fn ctrl_c_pipe_without_region_asks_for_a_size(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n\n");
    goto(cx, &r, 4);
    keys(cx, &r, "ctrl-c |");
    let v = version(cx, &r);
    assert_eq!(*r.asks.borrow(), [EditorEvent::AskTableSize { version: v, at: 4 }]);
    assert_eq!(text(cx, &r), "* H\n\n");
}

#[gpui_kit::test]
fn each_op_is_one_undo_step(cx: &mut TestAppContext) {
    let src = "* H\n|a|b|\n|cc|d|\n|e|f|\n";
    let r = open(cx, src);
    goto(cx, &r, 5);
    keys(cx, &r, "tab");
    assert_ne!(text(cx, &r), src);
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), src);
    assert!(!can_undo(cx, &r));
    goto(cx, &r, 5);
    keys(cx, &r, "alt-shift-right");
    assert_ne!(text(cx, &r), src);
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), src);
    assert!(!can_undo(cx, &r));
}

#[gpui_kit::test]
fn typing_in_cell_does_not_realign(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 7);
    cx.simulate_input(r.win, "xyz");
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "* H\n| axyz | b |\n| c | d |\n");
    assert!(r.motions.borrow().is_empty());
}

#[gpui_kit::test]
fn realign_event_has_changed_line_starts_only(cx: &mut TestAppContext) {
    // Only the middle row changes.
    let r = open(cx, "* H\n| a | b |\n|c|d|\n| e | f |\n");
    goto(cx, &r, 6);
    keys(cx, &r, "tab");
    assert_eq!(*r.motions.borrow(), [realigned(14, 14)]);
    // The first and last rows change, the middle one does not.
    let r = open(cx, "* H\n|a|b|\n| c | d |\n|e|f|\n");
    goto(cx, &r, 5);
    keys(cx, &r, "tab");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n| c | d |\n| e | f |\n");
    assert_eq!(*r.motions.borrow(), [realigned(4, 24)]);
}

#[gpui_kit::test]
fn aligned_table_emits_no_event(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "tab");
    assert!(r.motions.borrow().is_empty());
    assert_eq!(point_of(cx, &r), 10);
    assert!(!can_undo(cx, &r));
}

#[gpui_kit::test]
fn ctrl_c_ret_in_table_still_inserts_heading(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n| a | b |\n");
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c enter");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n* \n");
}

#[gpui_kit::test]
fn ctrl_c_meta_ret_hline_and_move(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "ctrl-c alt-enter");
    assert_eq!(text(cx, &r), "* H\n| a | b |\n|---+---|\n| c | d |\n");
    assert_eq!(point_of(cx, &r), 26);
    let r = open(cx, "* H\ntext\n");
    goto(cx, &r, 5);
    keys(cx, &r, "ctrl-c alt-enter");
    assert_eq!(text(cx, &r), "* H\ntext\n");
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Not in a table"));
}

#[gpui_kit::test]
fn shift_meta_down_in_table_inserts_row(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "alt-shift-down");
    let t = text(cx, &r);
    let rows: Vec<&str> = t.lines().skip(1).collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].matches('|').count(), 3);
    assert!(rows[0].chars().all(|c| c == '|' || c == ' '), "{}", rows[0]);
    assert_eq!(&rows[1..], ["| a | b |", "| c | d |"]);
}

#[gpui_kit::test]
fn shift_meta_up_in_table_deletes_row(cx: &mut TestAppContext) {
    let r = open(cx, T2);
    goto(cx, &r, 6);
    keys(cx, &r, "alt-shift-up");
    assert_eq!(text(cx, &r), "* H\n| c | d |\n");
}

#[gpui_kit::test]
fn shift_meta_up_on_text_says_not_in_table(cx: &mut TestAppContext) {
    let r = open(cx, "* H\ntext\n");
    goto(cx, &r, 6);
    keys(cx, &r, "alt-shift-up");
    assert_eq!(text(cx, &r), "* H\ntext\n");
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Not in a table"));
}

fn size_ask(r: &Rig) -> u64 {
    match r.asks.borrow().last() {
        Some(EditorEvent::AskTableSize { version, .. }) => *version,
        e => panic!("no table size ask: {e:?}"),
    }
}

#[gpui_kit::test]
fn apply_table_size_creates_table(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n\n");
    goto(cx, &r, 4);
    keys(cx, &r, "ctrl-c |");
    let v = size_ask(&r);
    r.ed.update(cx, |e, cx| e.apply_table_size(3, 2, v, cx));
    cx.run_until_parked();
    let t = text(cx, &r);
    let rows: Vec<&str> = t.lines().skip(1).collect();
    assert!(rows[0].starts_with('|') && rows[0].matches('|').count() == 4, "{t:?}");
    assert_eq!(rows[1], "|---+---+---|");
    assert_eq!(rows[2].matches('|').count(), 4);
    assert!(can_undo(cx, &r));
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), "* H\n\n");
}

#[gpui_kit::test]
fn apply_table_size_stale_version_refused(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n\n");
    goto(cx, &r, 4);
    keys(cx, &r, "ctrl-c |");
    let v = size_ask(&r);
    cx.simulate_input(r.win, "x");
    cx.run_until_parked();
    r.ed.update(cx, |e, cx| e.apply_table_size(3, 2, v, cx));
    assert_eq!(text(cx, &r), "* H\nx\n");
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Buffer changed while the prompt was open"));
}

#[gpui_kit::test]
fn move_row_with_wide_last_char_does_not_panic(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n| a | 日\n| x |\n");
    goto(cx, &r, 6);
    keys(cx, &r, "alt-down");
    assert_eq!(text(cx, &r), "* H\n| x |\n| a | 日\n");
    keys(cx, &r, "alt-up");
    assert_eq!(text(cx, &r), "* H\n| a | 日\n| x |\n");
    let r = open(cx, "* H\n| x |\n| a | 日\n");
    goto(cx, &r, 6);
    keys(cx, &r, "alt-down");
    assert_eq!(text(cx, &r), "* H\n| a | 日\n| x |\n");
    keys(cx, &r, "alt-up");
    assert_eq!(text(cx, &r), "* H\n| x |\n| a | 日\n");
}
