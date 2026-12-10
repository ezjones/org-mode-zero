use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Stamp;
use std::path::Path;
use std::rc::Rc;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 19, weekday: 3, hour: 14, minute: 3 };

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, text: &str, preset: Preset) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), text);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, _root: root, _data: data };
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| NOW));
        w.set_preset(preset, cx);
    });
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn text(&self, cx: &mut TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        self.ed(cx).update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}

#[gpui_kit::test]
fn ctrl_c_ctrl_t_cycles_without_fast_keys(cx: &mut TestAppContext) {
    let fx = build(cx, "* x\n", Preset::Emacs);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "* TODO x\n");
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "* DONE x\n");
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "* x\n");
}

#[gpui_kit::test]
fn todo_works_in_the_body_and_needs_a_heading(cx: &mut TestAppContext) {
    let fx = build(cx, "pre\n* x\nbody\n", Preset::Emacs);
    fx.set_point(cx, 9);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "pre\n* TODO x\nbody\n");
    fx.set_point(cx, 1);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "pre\n* TODO x\nbody\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Not on a heading"));
}

#[gpui_kit::test]
fn shift_right_left_on_heading(cx: &mut TestAppContext) {
    let fx = build(cx, "* x\nbody\n", Preset::Emacs);
    fx.set_point(cx, 2);
    fx.keys(cx, "shift-right");
    assert_eq!(fx.text(cx), "* TODO x\nbody\n");
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.selection()), None);
    fx.keys(cx, "shift-left");
    assert_eq!(fx.text(cx), "* x\nbody\n");
}

#[gpui_kit::test]
fn shift_right_off_heading_selects(cx: &mut TestAppContext) {
    let fx = build(cx, "pre\n* x\n", Preset::Emacs);
    fx.set_point(cx, 1);
    fx.keys(cx, "shift-right");
    assert_eq!(fx.text(cx), "pre\n* x\n");
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.selection()), Some(1..2));
}

#[gpui_kit::test]
fn ctrl_shift_right_switches_set(cx: &mut TestAppContext) {
    let fx = build(cx, "#+TODO: A | B\n#+TODO: C | D\n* A x\n", Preset::Emacs);
    fx.set_point(cx, 28);
    fx.keys(cx, "ctrl-shift-right");
    assert_eq!(fx.text(cx), "#+TODO: A | B\n#+TODO: C | D\n* C x\n");
    let echo = fx.echo(cx).unwrap();
    assert!(echo.starts_with("Keyword-Set 2/2:"), "{echo}");
    assert_eq!(echo, "Keyword-Set 2/2: C D");
    fx.keys(cx, "ctrl-shift-left");
    assert_eq!(fx.text(cx), "#+TODO: A | B\n#+TODO: C | D\n* A x\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Keyword-Set 1/2: A B"));
}

#[gpui_kit::test]
fn logdone_adds_closed_with_clock(cx: &mut TestAppContext) {
    let fx = build(cx, "#+STARTUP: logdone\n* TODO x\nbody\n", Preset::Emacs);
    fx.set_point(cx, 20);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "#+STARTUP: logdone\n* DONE x\nCLOSED: [2026-11-19 Thu 14:03]\nbody\n");
}

#[gpui_kit::test]
fn state_log_with_clock(cx: &mut TestAppContext) {
    let fx = build(cx, "#+TODO: TODO | DONE(d!)\n* TODO x\n", Preset::Emacs);
    fx.set_point(cx, 25);
    fx.keys(cx, "shift-right");
    assert_eq!(
        fx.text(cx),
        "#+TODO: TODO | DONE(d!)\n* DONE x\n- State \"DONE\"       from \"TODO\"       [2026-11-19 Thu 14:03]"
    );
}

#[gpui_kit::test]
fn todo_change_is_one_undo_step(cx: &mut TestAppContext) {
    let fx = build(cx, "#+STARTUP: logdone\n* TODO x\nbody\n", Preset::Emacs);
    fx.set_point(cx, 20);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert!(fx.text(cx).contains("CLOSED:"));
    fx.keys(cx, "ctrl-/");
    assert_eq!(fx.text(cx), "#+STARTUP: logdone\n* TODO x\nbody\n");
}

#[gpui_kit::test]
fn typ_todo_repeat_semantics(cx: &mut TestAppContext) {
    // On Fred a fresh press jumps to DONE.
    let fx = build(cx, "#+TYP_TODO: Fred Sara | DONE\n* Fred x\n", Preset::Emacs);
    fx.set_point(cx, 30);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "#+TYP_TODO: Fred Sara | DONE\n* DONE x\n");
    // Pressing again and again walks every keyword.
    let fx = build(cx, "#+TYP_TODO: Fred Sara | DONE\n* x\n", Preset::Emacs);
    fx.set_point(cx, 30);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "#+TYP_TODO: Fred Sara | DONE\n* Fred x\n");
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "#+TYP_TODO: Fred Sara | DONE\n* Sara x\n");
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "#+TYP_TODO: Fred Sara | DONE\n* DONE x\n");
}

/// Plan 7 task 6 changes plan 4's test on purpose: a repeating task marked DONE now shifts its stamp,
/// goes back to TODO, logs the change and echoes Org's `Entry repeats: ...` (the text comes from the Emacs golden).
#[gpui_kit::test]
fn repeater_message(cx: &mut TestAppContext) {
    let fx = build(cx, "* TODO x\nSCHEDULED: <2026-11-20 Fri +1w>\n", Preset::Emacs);
    fx.set_point(cx, 2);
    fx.keys(cx, "ctrl-c ctrl-t");
    let t = fx.text(cx);
    assert!(t.starts_with("* TODO x\nSCHEDULED: <"), "{t}");
    assert!(t.contains(" +1w>\n:PROPERTIES:\n:LAST_REPEAT: ["), "{t}");
    assert!(t.contains("- State \"DONE\"       from \"TODO\"       ["), "{t}");
    assert!(!t.contains("<2026-11-20 Fri +1w>"), "the stamp moved: {t}");
    let echo = fx.echo(cx).unwrap();
    assert!(echo.starts_with("Entry repeats: SCHEDULED: <") && echo.ends_with(" +1w> "), "{echo:?}");
}

#[gpui_kit::test]
fn repeat_is_one_undo_step(cx: &mut TestAppContext) {
    let before = "* TODO x\nSCHEDULED: <2026-11-20 Fri +1w>\nbody\n";
    let fx = build(cx, before, Preset::Emacs);
    fx.set_point(cx, 2);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_ne!(fx.text(cx), before);
    fx.keys(cx, "ctrl-/");
    assert_eq!(fx.text(cx), before);
}

#[gpui_kit::test]
fn windows_mx_org_shiftright(cx: &mut TestAppContext) {
    let fx = build(cx, "* x\n", Preset::Windows);
    fx.set_point(cx, 2);
    fx.keys(cx, "ctrl-shift-p");
    cx.simulate_input(fx.win, "org-shiftright");
    cx.run_until_parked();
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "* TODO x\n");
}

fn motions(cx: &mut TestAppContext, fx: &Fx) -> Rc<std::cell::RefCell<Vec<en_editor::MotionEvent>>> {
    let got: Rc<std::cell::RefCell<Vec<en_editor::MotionEvent>>> = Default::default();
    let g = got.clone();
    let ed = fx.ed(cx);
    let sub = cx.update(|cx| cx.subscribe(&ed, move |_, ev: &en_editor::MotionEvent, _| g.borrow_mut().push(ev.clone())));
    std::mem::forget(sub);
    got
}

const SA: &str = "#+STARTUP: showall\n";

#[gpui_kit::test]
fn todo_change_with_cookie_is_one_undo_step(cx: &mut TestAppContext) {
    let t = format!("{SA}* P [0/1]\n** TODO c\n");
    let fx = build(cx, &t, Preset::Emacs);
    fx.set_point(cx, 31);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), format!("{SA}* P [1/1]\n** DONE c\n"));
    fx.ed(cx).update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.text(cx), t);
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn narrowed_todo_change_keeps_outer_cookie(cx: &mut TestAppContext) {
    let fx = build(cx, &format!("{SA}* P [0/1]\n** TODO c\n"), Preset::Emacs);
    fx.ed(cx).update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    fx.set_point(cx, 31);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), format!("{SA}* P [0/1]\n** DONE c\n"));
}

#[gpui_kit::test]
fn todo_change_emits_todo_changed(cx: &mut TestAppContext) {
    let fx = build(cx, &format!("{SA}* P [0/2]\n** TODO c\n** DONE d\n"), Preset::Emacs);
    let got = motions(cx, &fx);
    let file = fx.ed(cx).read_with(cx, |e, cx| e.path(cx).cloned()).expect("path");
    fx.set_point(cx, 31);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), format!("{SA}* P [2/2]\n** DONE c\n** DONE d\n"));
    assert_eq!(
        *got.borrow(),
        vec![
            en_editor::MotionEvent::TodoChanged { file: file.clone(), offset: 29, from: Some("TODO".into()), to: Some("DONE".into()) },
            en_editor::MotionEvent::ListFinished { file, offset: 19, from_user: true },
        ]
    );
    // Back to unfinished: only the TODO change.
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(got.borrow().len(), 3);
}
