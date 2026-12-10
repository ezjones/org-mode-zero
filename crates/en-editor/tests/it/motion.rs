use en_editor::{EditorTheme, MotionEvent, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext,
    Window, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, OpResult, Splice, Startup};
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

struct Wrap(Entity<OrgEditor>);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context("preset_emacs").size_full().child(self.0.clone())
    }
}

/// Motion events with the editor's text at the moment each was delivered.
type Motions = Rc<RefCell<Vec<(MotionEvent, String)>>>;

struct Rig {
    win: AnyWindowHandle,
    ed: Entity<OrgEditor>,
    motions: Motions,
    _s: Vec<Subscription>,
}

fn file() -> PathBuf {
    PathBuf::from("/tmp/emacsnext-motion-test/a.org")
}

fn open(cx: &mut TestAppContext, text: &str, path: Option<PathBuf>, s: Startup, subscribe: bool) -> Rig {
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
                let ed = cx.new(|cx| OrgEditor::new(doc, path, InitialFold::Startup(s), theme(), cx));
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
    let motions: Motions = Default::default();
    let mut subs = Vec::new();
    if subscribe {
        let m = motions.clone();
        subs.push(cx.update(|cx| {
            cx.subscribe(&ed, move |e: Entity<OrgEditor>, ev: &MotionEvent, cx| {
                m.borrow_mut().push((ev.clone(), e.read(cx).text(cx).to_string()))
            })
        }));
    }
    Rig { win, ed, motions, _s: subs }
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

fn op(cx: &mut TestAppContext, r: &Rig, res: OpResult, ev: Vec<MotionEvent>) -> bool {
    let ok = r.ed.update(cx, |e, cx| e.apply_op(res, ev, cx));
    cx.run_until_parked();
    ok
}

fn sp(from: usize, to: usize, insert: &str) -> Splice {
    Splice { from, to, insert: insert.into() }
}

fn tick(offset: usize, checked: bool) -> MotionEvent {
    MotionEvent::CheckboxToggled { file: file(), offset, checked }
}

const BOX: &str = "- [ ] a\n- [ ] b\n";

fn toggle_first() -> (OpResult, Vec<MotionEvent>) {
    (OpResult { splices: vec![sp(3, 4, "X")], caret: 3 }, vec![tick(2, true)])
}

#[gpui_kit::test]
fn motion_event_does_not_change_text(cx: &mut TestAppContext) {
    let with = open(cx, BOX, Some(file()), Startup::ShowAll, true);
    let (r, ev) = toggle_first();
    assert!(op(cx, &with, r, ev));
    assert_eq!(with.motions.borrow().len(), 1);
    let without = open(cx, BOX, Some(file()), Startup::ShowAll, false);
    let (r, ev) = toggle_first();
    assert!(op(cx, &without, r, ev));
    assert_eq!(text(cx, &with.ed), "- [X] a\n- [ ] b\n");
    assert_eq!(text(cx, &with.ed), text(cx, &without.ed));
    assert_eq!(point_of(cx, &with.ed), point_of(cx, &without.ed));
    assert_eq!(point_of(cx, &with.ed), 3);
    for r in [&with, &without] {
        r.ed.update(cx, |e, cx| e.undo(cx));
        assert_eq!(text(cx, &r.ed), BOX);
        assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
    }
}

#[gpui_kit::test]
fn events_use_plan8_contract(cx: &mut TestAppContext) {
    let r = open(cx, BOX, Some(file()), Startup::ShowAll, true);
    let list = MotionEvent::ListFinished { file: file(), offset: 0, from_user: true };
    let res = OpResult { splices: vec![sp(3, 4, "X"), sp(11, 12, "X")], caret: 3 };
    assert!(op(cx, &r, res, vec![tick(2, true), list.clone()]));
    let got = r.motions.borrow().clone();
    let new = "- [X] a\n- [X] b\n";
    // Offsets are in the new text; the text was already the new text when each event arrived; order kept.
    assert_eq!(got, vec![(tick(2, true), new.to_string()), (list, new.to_string())]);
    assert_eq!(&new[2..3], "[");
}

#[gpui_kit::test]
fn no_path_emits_nothing(cx: &mut TestAppContext) {
    let r = open(cx, BOX, None, Startup::ShowAll, true);
    let (res, ev) = toggle_first();
    assert!(op(cx, &r, res, ev));
    assert_eq!(text(cx, &r.ed), "- [X] a\n- [ ] b\n");
    assert!(r.motions.borrow().is_empty());
}

#[gpui_kit::test]
fn read_only_refuses_and_emits_nothing(cx: &mut TestAppContext) {
    let r = open(cx, BOX, Some(file()), Startup::ShowAll, true);
    r.ed.update(cx, |e, cx| e.set_read_only(true, cx));
    let (res, ev) = toggle_first();
    assert!(!op(cx, &r, res, ev));
    assert_eq!(text(cx, &r.ed), BOX);
    assert!(r.motions.borrow().is_empty());
}

#[gpui_kit::test]
fn undo_redo_emit_nothing(cx: &mut TestAppContext) {
    let r = open(cx, BOX, Some(file()), Startup::ShowAll, true);
    let (res, ev) = toggle_first();
    assert!(op(cx, &r, res, ev));
    assert_eq!(r.motions.borrow().len(), 1);
    r.ed.update(cx, |e, cx| e.undo(cx));
    cx.run_until_parked();
    assert_eq!(text(cx, &r.ed), BOX);
    r.ed.update(cx, |e, cx| e.redo(cx));
    cx.run_until_parked();
    assert_eq!(text(cx, &r.ed), "- [X] a\n- [ ] b\n");
    assert_eq!(r.motions.borrow().len(), 1);
}

#[gpui_kit::test]
fn apply_op_is_one_undo_step(cx: &mut TestAppContext) {
    let r = open(cx, BOX, Some(file()), Startup::ShowAll, true);
    let res = OpResult { splices: vec![sp(3, 4, "X"), sp(11, 12, "X")], caret: 3 };
    assert!(op(cx, &r, res, vec![]));
    assert_eq!(text(cx, &r.ed), "- [X] a\n- [X] b\n");
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r.ed), BOX);
    assert!(!r.ed.read_with(cx, |e, cx| e.can_undo(cx)));
    // Two ops in a row stay two steps (an op never merges).
    let a = OpResult { splices: vec![sp(3, 4, "X")], caret: 3 };
    let b = OpResult { splices: vec![sp(11, 12, "X")], caret: 11 };
    assert!(op(cx, &r, a, vec![]));
    assert!(op(cx, &r, b, vec![]));
    r.ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(text(cx, &r.ed), "- [X] a\n- [ ] b\n");
}

#[gpui_kit::test]
fn apply_op_reveals_fold(cx: &mut TestAppContext) {
    let t = "* A\nbody\n** B\n";
    let r = open(cx, t, Some(file()), Startup::Overview, true);
    let hidden = r.ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|r| r.text).collect::<Vec<_>>());
    assert!(!hidden.iter().any(|x| x.contains("body")), "{hidden:?}");
    let res = OpResult { splices: vec![sp(7, 8, "x")], caret: 7 };
    assert!(op(cx, &r, res, vec![]));
    let rows = r.ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|r| r.text).collect::<Vec<_>>());
    assert!(rows.iter().any(|x| x.contains("bodx")), "{rows:?}");
    assert_eq!(point_of(cx, &r.ed), 7);
}

#[gpui_kit::test]
fn apply_op_drops_splices_outside_narrow(cx: &mut TestAppContext) {
    let t = "* A\nx\n* B\ny\n";
    let r = open(cx, t, Some(file()), Startup::ShowAll, true);
    r.ed.update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    let res = OpResult { splices: vec![sp(4, 5, "X"), sp(10, 11, "Y")], caret: 4 };
    assert!(op(cx, &r, res, vec![tick(4, true), tick(10, true)]));
    assert_eq!(text(cx, &r.ed), "* A\nX\n* B\ny\n");
    let got: Vec<_> = r.motions.borrow().iter().map(|(e, _)| e.clone()).collect();
    assert_eq!(got, vec![tick(4, true)]);
    // Every splice outside: nothing applied, nothing emitted, refused.
    let res = OpResult { splices: vec![sp(10, 11, "Y")], caret: 10 };
    assert!(!op(cx, &r, res, vec![tick(10, true)]));
    assert_eq!(text(cx, &r.ed), "* A\nX\n* B\ny\n");
    assert_eq!(r.motions.borrow().len(), 1);
}

#[gpui_kit::test]
fn line_context_follows_caret(cx: &mut TestAppContext) {
    use org_core::LineContext as L;
    let r = open(cx, "* A\n- x\n| a |\ntext\n", None, Startup::ShowAll, false);
    let at = |cx: &mut TestAppContext, p| {
        goto(cx, &r.ed, p);
        r.ed.read_with(cx, |e, cx| e.line_context(cx))
    };
    assert!(matches!(at(cx, 1), L::Heading(0)));
    assert!(matches!(at(cx, 5), L::ListItem(_)));
    assert!(matches!(at(cx, 9), L::TableRow));
    assert!(matches!(at(cx, 16), L::Text));
    // An edit changes the answer for the same offset (cache keyed by version).
    r.ed.update(cx, |e, cx| e.apply_op(OpResult { splices: vec![sp(14, 14, "- ")], caret: 16 }, vec![], cx));
    assert!(matches!(r.ed.read_with(cx, |e, cx| e.line_context(cx)), L::ListItem(_)));
}

#[gpui_kit::test]
fn old_keys_unchanged_on_text(cx: &mut TestAppContext) {
    // RET on plain text splits the line; the caret follows.
    let r = open(cx, "* A\nabc\n", Some(file()), Startup::ShowAll, true);
    goto(cx, &r.ed, 7);
    cx.simulate_keystrokes(r.win, "enter");
    assert_eq!(text(cx, &r.ed), "* A\nabc\n\n");
    assert_eq!(point_of(cx, &r.ed), 8);
    // Tab on a heading folds it (plan 4).
    goto(cx, &r.ed, 1);
    let before = r.ed.read_with(cx, |e, _| e.view().rows().len());
    cx.simulate_keystrokes(r.win, "tab");
    assert!(r.ed.read_with(cx, |e, _| e.view().rows().len()) < before);
    assert_eq!(text(cx, &r.ed), "* A\nabc\n\n");
    // M-Up on a heading moves it above its sibling (plan 5); on plain text it changes nothing.
    let r2 = open(cx, "* a\n* b\ntext\n", Some(file()), Startup::ShowAll, true);
    goto(cx, &r2.ed, 5);
    cx.simulate_keystrokes(r2.win, "alt-up");
    assert_eq!(text(cx, &r2.ed), "* b\ntext\n* a\n");
    // Emacs S-Up on plain text still selects (no op, no text change).
    let r3 = open(cx, "* a\ntext\nmore\n", Some(file()), Startup::ShowAll, true);
    goto(cx, &r3.ed, 9 + 3);
    cx.simulate_keystrokes(r3.win, "shift-up");
    assert_eq!(text(cx, &r3.ed), "* a\ntext\nmore\n");
    assert!(r3.ed.read_with(cx, |e, _| e.selection()).is_some());
    // The heading move is a plan 5 move and emits; the other keys emit nothing.
    let moved: Vec<_> = r2.motions.borrow().iter().map(|(e, _)| e.clone()).collect();
    assert_eq!(moved, [MotionEvent::HeadingMoved { file: file(), from: 4, to: 0 }]);
    for rig in [&r, &r3] {
        assert!(rig.motions.borrow().is_empty());
    }
}
