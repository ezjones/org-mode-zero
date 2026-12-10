use en_editor::{DatePurpose, EditorEvent, EditorTheme, MotionEvent, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext, Window, WindowBounds,
    WindowOptions,
};
use org_core::{DateAnswer, Defaults, Document, Startup};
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
    todos: Rc<RefCell<Vec<usize>>>,
    asks: Rc<RefCell<Vec<EditorEvent>>>,
    _s: Vec<Subscription>,
}

fn file() -> PathBuf {
    PathBuf::from("/tmp/emacsnext-date-cmds-test/a.org")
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
    let todos: Rc<RefCell<Vec<usize>>> = Default::default();
    let asks: Rc<RefCell<Vec<EditorEvent>>> = Default::default();
    let (m, e, td, ak) = (motions.clone(), echoes.clone(), todos.clone(), asks.clone());
    let s1 = cx.update(|cx| cx.subscribe(&ed, move |_, ev: &MotionEvent, _| m.borrow_mut().push(ev.clone())));
    let s2 = cx.update(|cx| {
        cx.subscribe(&ed, move |_, ev: &EditorEvent, _| {
            match ev {
                EditorEvent::Message(t) => e.borrow_mut().push(t.clone()),
                EditorEvent::Todo { heading, .. } => td.borrow_mut().push(*heading),
                EditorEvent::AskDate { .. } | EditorEvent::AskPriority { .. } => ak.borrow_mut().push(ev.clone()),
                _ => {}
            }
        })
    });
    Rig { win, ed, motions, echoes, todos, asks, _s: vec![s1, s2] }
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


fn sel(cx: &TestAppContext, r: &Rig) -> Option<std::ops::Range<usize>> {
    r.ed.read_with(cx, |e, _| e.selection())
}

const TS: &str = "<2026-11-21 Sat 10:30>";

#[gpui_kit::test]
fn shift_up_on_timestamp_changes_field(cx: &mut TestAppContext) {
    let r = open(cx, &format!("* H\n{TS}\n"));
    goto(cx, &r, 4 + 7); // on the month
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r), "* H\n<2026-12-21 Mon 10:30>\n");
    goto(cx, &r, 4 + 18); // on the hour
    keys(cx, &r, "shift-down");
    assert_eq!(text(cx, &r), "* H\n<2026-12-21 Mon 09:30>\n");
    assert!(sel(cx, &r).is_none());
}

#[gpui_kit::test]
fn shift_right_on_timestamp_changes_day(cx: &mut TestAppContext) {
    let r = open(cx, &format!("* H\n{TS}\n"));
    goto(cx, &r, 4 + 18); // on the hour: still the day
    keys(cx, &r, "shift-right");
    assert_eq!(text(cx, &r), "* H\n<2026-11-22 Sun 10:30>\n");
    keys(cx, &r, "shift-left");
    keys(cx, &r, "shift-left");
    assert_eq!(text(cx, &r), "* H\n<2026-11-20 Fri 10:30>\n");
}

#[gpui_kit::test]
fn shift_keeps_caret_on_field(cx: &mut TestAppContext) {
    let r = open(cx, &format!("* H\n{TS}\n"));
    goto(cx, &r, 4 + 7);
    keys(cx, &r, "shift-up");
    assert_eq!(point_of(cx, &r), 4 + 7);
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r), "* H\n<2027-01-21 Thu 10:30>\n");
    assert_eq!(point_of(cx, &r), 4 + 7);
}

#[gpui_kit::test]
fn shift_up_on_timestamp_in_heading_changes_stamp_not_priority(cx: &mut TestAppContext) {
    let r = open(cx, "* [#B] H <2026-11-21 Sat>\n");
    goto(cx, &r, 15); // on the month
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r), "* [#B] H <2026-12-21 Mon>\n");
}

#[gpui_kit::test]
fn shift_up_on_heading_changes_priority(cx: &mut TestAppContext) {
    let r = open(cx, "* [#B] H\n");
    goto(cx, &r, 3);
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r), "* [#A] H\n");
    keys(cx, &r, "shift-down");
    keys(cx, &r, "shift-down");
    assert_eq!(text(cx, &r), "* [#C] H\n");
    assert!(sel(cx, &r).is_none());
}

#[gpui_kit::test]
fn shift_left_on_heading_still_cycles_todo(cx: &mut TestAppContext) {
    let r = open(cx, "* TODO H\n");
    goto(cx, &r, 3);
    keys(cx, &r, "shift-right");
    keys(cx, &r, "shift-left");
    assert_eq!(*r.todos.borrow(), vec![0, 0]);
    assert_eq!(text(cx, &r), "* TODO H\n");
}

#[gpui_kit::test]
fn shift_right_on_item_cycles_bullet(cx: &mut TestAppContext) {
    let r = open(cx, "- a\n- b\n");
    goto(cx, &r, 1);
    keys(cx, &r, "shift-right");
    assert_eq!(text(cx, &r), "+ a\n+ b\n");
    assert!(sel(cx, &r).is_none());
    assert!(r.motions.borrow().is_empty());
}

#[gpui_kit::test]
fn shift_right_on_item_continuation_selects(cx: &mut TestAppContext) {
    let r = open(cx, "- a\n  more\n- b\n");
    goto(cx, &r, 6);
    keys(cx, &r, "shift-right");
    assert_eq!(text(cx, &r), "- a\n  more\n- b\n");
    assert_eq!(sel(cx, &r), Some(6..7));
}

#[gpui_kit::test]
fn shift_up_on_text_selects(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nabc\ndef\n");
    goto(cx, &r, 9);
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r), "* H\nabc\ndef\n");
    assert_eq!(sel(cx, &r), Some(5..9));
    assert!(r.echoes.borrow().is_empty());
}

#[gpui_kit::test]
fn shift_with_selection_selects(cx: &mut TestAppContext) {
    let r = open(cx, &format!("* H\n{TS}\n"));
    goto(cx, &r, 4 + 6);
    keys(cx, &r, "shift-left"); // on the stamp: changes the day, no selection
    assert!(sel(cx, &r).is_none());
    let before = text(cx, &r);
    // With a region active, Shift selects even on a stamp.
    goto(cx, &r, 4 + 7);
    keys(cx, &r, "ctrl-space");
    keys(cx, &r, "shift-right");
    assert_eq!(text(cx, &r), before);
    assert!(sel(cx, &r).is_some());
}

#[gpui_kit::test]
fn shift_in_other_heading_inside_narrow(cx: &mut TestAppContext) {
    let t = "* A\n<2026-11-21 Sat>\n* B\n<2026-11-22 Sun>\n";
    let r = open(cx, t);
    r.ed.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    goto(cx, &r, 31); // month of B's stamp
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r), "* A\n<2026-11-21 Sat>\n* B\n<2026-12-22 Tue>\n");
    keys(cx, &r, "shift-right");
    assert_eq!(text(cx, &r), "* A\n<2026-11-21 Sat>\n* B\n<2026-12-23 Wed>\n");
}

#[gpui_kit::test]
fn each_shift_is_one_undo_step(cx: &mut TestAppContext) {
    let t = format!("* [#B] H\n{TS}\n- a\n");
    let r = open(cx, &t);
    goto(cx, &r, 9 + 7);
    keys(cx, &r, "shift-up");
    let one = text(cx, &r);
    keys(cx, &r, "shift-right");
    assert_ne!(text(cx, &r), one);
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), one);
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), t);
    assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
    // priority and bullet likewise
    goto(cx, &r, 3);
    keys(cx, &r, "shift-up");
    assert_eq!(text(cx, &r).lines().next(), Some("* [#A] H"));
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), t);
    let n = text(cx, &r).len();
    goto(cx, &r, n - 3);
    keys(cx, &r, "shift-right");
    assert!(text(cx, &r).ends_with("+ a\n"));
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), t);
    assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn windows_ctrl_alt_arrows_dispatch(cx: &mut TestAppContext) {
    let r = open_in(cx, &format!("* H\n{TS}\n"), Startup::ShowAll, "preset_windows");
    goto(cx, &r, 4 + 7);
    keys(cx, &r, "ctrl-alt-up");
    assert_eq!(text(cx, &r), "* H\n<2026-12-21 Mon 10:30>\n");
    keys(cx, &r, "ctrl-alt-right");
    assert_eq!(text(cx, &r), "* H\n<2026-12-22 Tue 10:30>\n");
    let r = open_in(cx, "* [#B] H\n", Startup::ShowAll, "preset_windows");
    goto(cx, &r, 3);
    keys(cx, &r, "ctrl-alt-up");
    assert_eq!(text(cx, &r), "* [#A] H\n");
}

fn ans(date: (i32, u8, u8), time: Option<(u8, u8)>) -> DateAnswer {
    DateAnswer { date, time, end_time: None, repeater: None, warning: None }
}

fn version(cx: &TestAppContext, r: &Rig) -> u64 {
    r.ed.read_with(cx, |e, cx| e.version(cx))
}

fn last_ask(r: &Rig) -> EditorEvent {
    r.asks.borrow().last().cloned().expect("an ask was emitted")
}

fn answer(cx: &mut TestAppContext, r: &Rig, a: DateAnswer) {
    let (purpose, v) = match last_ask(r) {
        EditorEvent::AskDate { purpose, version, .. } => (purpose, version),
        e => panic!("not a date ask: {e:?}"),
    };
    r.ed.update(cx, |e, cx| e.apply_date(a, purpose, v, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn insert_timestamp_at_caret(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nab\n");
    goto(cx, &r, 5);
    keys(cx, &r, "ctrl-c .");
    match last_ask(&r) {
        EditorEvent::AskDate { purpose, at, version: v } => {
            assert_eq!(purpose, DatePurpose::Insert { active: true });
            assert_eq!(at, 5);
            assert_eq!(v, version(cx, &r));
        }
        e => panic!("{e:?}"),
    }
    assert_eq!(text(cx, &r), "* H\nab\n");
    answer(cx, &r, ans((2026, 11, 21), None));
    assert_eq!(text(cx, &r), "* H\na<2026-11-21 Sat>b\n");
    assert_eq!(point_of(cx, &r), 5 + 16);
    keys(cx, &r, "ctrl-c !");
    assert!(matches!(last_ask(&r), EditorEvent::AskDate { purpose: DatePurpose::Insert { active: false }, .. }));
    answer(cx, &r, ans((2026, 11, 22), Some((9, 5))));
    assert!(text(cx, &r).contains("[2026-11-22 Sun 09:05]"));
}

#[gpui_kit::test]
fn insert_timestamp_on_stamp_edits_it(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n<2026-11-21 Sat +1w> x\n");
    goto(cx, &r, 4 + 8);
    keys(cx, &r, "ctrl-c .");
    let EditorEvent::AskDate { at, .. } = last_ask(&r) else { panic!() };
    assert_eq!(at, 4 + 8);
    answer(cx, &r, ans((2026, 12, 1), None));
    assert_eq!(text(cx, &r), "* H\n<2026-12-01 Tue +1w> x\n");
}

#[gpui_kit::test]
fn schedule_writes_planning_line(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nbody\n");
    goto(cx, &r, 1);
    keys(cx, &r, "ctrl-c ctrl-s");
    assert!(matches!(last_ask(&r), EditorEvent::AskDate { purpose: DatePurpose::Schedule, .. }));
    answer(cx, &r, ans((2026, 11, 21), None));
    assert_eq!(text(cx, &r), "* H\nSCHEDULED: <2026-11-21 Sat>\nbody\n");
    keys(cx, &r, "ctrl-c ctrl-d");
    assert!(matches!(last_ask(&r), EditorEvent::AskDate { purpose: DatePurpose::Deadline, .. }));
    answer(cx, &r, ans((2026, 11, 30), None));
    assert_eq!(text(cx, &r), "* H\nDEADLINE: <2026-11-30 Mon> SCHEDULED: <2026-11-21 Sat>\nbody\n");
}

#[gpui_kit::test]
fn schedule_from_body_line_uses_owning_heading(cx: &mut TestAppContext) {
    let r = open(cx, "* A\n** B\nbody\nmore\n");
    goto(cx, &r, 15);
    keys(cx, &r, "ctrl-c ctrl-s");
    answer(cx, &r, ans((2026, 11, 21), None));
    assert_eq!(text(cx, &r), "* A\n** B\nSCHEDULED: <2026-11-21 Sat>\nbody\nmore\n");
    // before the first heading: refused
    let r = open(cx, "pre\n* A\n");
    goto(cx, &r, 1);
    keys(cx, &r, "ctrl-c ctrl-s");
    assert_eq!(*r.echoes.borrow(), vec!["Not on a heading".to_string()]);
    assert!(r.asks.borrow().is_empty());
}

#[gpui_kit::test]
fn remove_schedule_deletes_empty_line(cx: &mut TestAppContext) {
    let t = "* H\nSCHEDULED: <2026-11-21 Sat>\nbody\n";
    let r = open(cx, t);
    goto(cx, &r, 1);
    r.ed.update(cx, |e, cx| e.remove_schedule(cx));
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "* H\nbody\n");
    assert!(r.asks.borrow().is_empty());
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), t);
    let t = "* H\nSCHEDULED: <2026-11-21 Sat> DEADLINE: <2026-11-30 Mon>\n";
    let r = open(cx, t);
    goto(cx, &r, 1);
    r.ed.update(cx, |e, cx| e.remove_deadline(cx));
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "* H\nSCHEDULED: <2026-11-21 Sat>\n");
}

#[gpui_kit::test]
fn apply_date_is_one_undo_step(cx: &mut TestAppContext) {
    let t = "* H\nSCHEDULED: <2026-11-21 Sat> CLOSED: [2026-11-20 Fri]\n";
    let r = open(cx, t);
    goto(cx, &r, 1);
    keys(cx, &r, "ctrl-c ctrl-s");
    answer(cx, &r, ans((2026, 12, 5), None));
    assert_ne!(text(cx, &r), t);
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), t);
    assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn date_answer_for_stale_version_refused(cx: &mut TestAppContext) {
    let r = open(cx, "* H\nab\n");
    goto(cx, &r, 5);
    keys(cx, &r, "ctrl-c .");
    let EditorEvent::AskDate { purpose, version: v, .. } = last_ask(&r) else { panic!() };
    keys(cx, &r, "x");
    let before = text(cx, &r);
    r.ed.update(cx, |e, cx| e.apply_date(ans((2026, 11, 21), None), purpose, v, cx));
    assert_eq!(text(cx, &r), before);
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Buffer changed while the prompt was open"));
    keys(cx, &r, "ctrl-c ,");
    let EditorEvent::AskPriority { version: pv, .. } = last_ask(&r) else { panic!() };
    keys(cx, &r, "y");
    let before = text(cx, &r);
    r.ed.update(cx, |e, cx| e.apply_priority('A', pv, cx));
    assert_eq!(text(cx, &r), before);
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Buffer changed while the prompt was open"));
}

#[gpui_kit::test]
fn priority_letter_and_space(cx: &mut TestAppContext) {
    let r = open(cx, "* TODO H\nbody\n");
    goto(cx, &r, 10);
    keys(cx, &r, "ctrl-c ,");
    let EditorEvent::AskPriority { heading, version: v } = last_ask(&r) else { panic!() };
    assert_eq!(heading, 0);
    r.ed.update(cx, |e, cx| e.apply_priority('b', v, cx));
    assert_eq!(text(cx, &r), "* TODO [#B] H\nbody\n");
    let v = version(cx, &r);
    r.ed.update(cx, |e, cx| e.apply_priority(' ', v, cx));
    assert_eq!(text(cx, &r), "* TODO H\nbody\n");
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r), "* TODO [#B] H\nbody\n");
}

#[gpui_kit::test]
fn invalid_priority_message_names_range(cx: &mut TestAppContext) {
    let r = open(cx, "* H\n");
    goto(cx, &r, 1);
    keys(cx, &r, "ctrl-c ,");
    let v = version(cx, &r);
    r.ed.update(cx, |e, cx| e.apply_priority('F', v, cx));
    assert_eq!(text(cx, &r), "* H\n");
    assert_eq!(r.echoes.borrow().last().map(String::as_str), Some("Priority must be between `A' and `C'"));
}
