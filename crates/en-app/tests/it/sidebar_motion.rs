//! Plan 8, Task 8 (part B): the drag ghost and the sidebar slide. Assertions are on motion state,
//! the running count, file bytes and focus, never pixels of layout.
use en_app::motion::tokens::{FAST, MID};
use en_app::motion::Motion;
use en_app::sidebar_drag::{Mark, Pointer};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{point, px, AnyWindowHandle, AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::path::Path;
use std::time::Duration;

fn put(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, motion: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), "* A\n* B\n* C\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win: win.into(), ws, root, _data: data };
    cx.run_until_parked();
    let w = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| {
        w.update(cx, |w, cx| {
            w.set_setting("motion", motion, window, cx).unwrap();
            w.focus_workspace(window, cx);
            w.expand_all(cx);
        })
    })
    .unwrap();
    fx.settle(cx, 1000);
    fx
}

impl Fx {
    /// Moves the clock and draws a frame.
    fn settle(&self, cx: &mut TestAppContext, ms: u64) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
        cx.update_window(self.win, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }
    fn row(&self, cx: &TestAppContext, label: &str) -> (usize, String) {
        self.ws.read_with(cx, |w, _| {
            let (i, r) = w.sidebar_rows().iter().enumerate().find(|(_, r)| r.label == label).expect("row");
            (i, r.key.clone())
        })
    }
    fn ghost(&self, cx: &TestAppContext) -> Option<en_app::sidebar_motion::GhostView> {
        self.ws.read_with(cx, |w, cx| w.drag_ghost(cx))
    }
    fn running(&self, cx: &mut TestAppContext) -> usize {
        cx.update(|cx| Motion::running(cx))
    }
    /// Picks up C at (10, 100), 4 px into its row, and puts it over B's top.
    fn carry(&self, cx: &mut TestAppContext) -> (usize, String) {
        let (_, c) = self.row(cx, "C");
        let (b, _) = self.row(cx, "B");
        self.ws.update(cx, |w, cx| {
            w.sidebar_drag_start(&c, cx);
            w.drag_ghost_begin("C".into(), point(px(10.), px(100.)), point(px(4.), px(4.)), cx);
            w.sidebar_hover(&c, Some(b), Pointer::Row { index: b, frac: 0.1 }, cx);
        });
        cx.run_until_parked();
        (b, c)
    }
    fn pointer(&self, cx: &mut TestAppContext, x: f32, y: f32) {
        self.ws.update(cx, |w, cx| w.sidebar_drag_pointer(point(px(x), px(y)), cx));
        cx.run_until_parked();
    }
    fn disk(&self) -> String {
        std::fs::read_to_string(self.root.path().join("a.org")).unwrap()
    }
}

#[gpui_kit::test]
fn sidebar_drag_follows_spring(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let (b, c) = fx.carry(cx);
    let g = fx.ghost(cx).expect("ghost");
    assert_eq!((g.at, g.target), ((6., 96.), (6., 96.)));
    let (in_serial, _) = fx.ws.read_with(cx, |w, _| w.drag_mark_fades());
    assert!(in_serial.is_some(), "the drop line fades in");
    fx.settle(cx, 1000);
    assert_eq!(fx.running(cx), 0, "a still ghost asks for nothing");

    fx.pointer(cx, 10., 300.);
    let g = fx.ghost(cx).unwrap();
    assert_eq!((g.at, g.target), ((6., 96.), (6., 296.)), "it does not jump");
    assert_eq!(fx.running(cx), 1);
    cx.executor().advance_clock(Duration::from_millis(50));
    let mid = fx.ghost(cx).unwrap().at.1;
    assert!(mid > 96. && mid < 296., "on the way: {mid}");
    // Retargeted mid-flight: one ghost, from where it is, no queue.
    fx.pointer(cx, 10., 60.);
    let g = fx.ghost(cx).unwrap();
    assert!((g.at.1 - mid).abs() < 0.01 && g.target == (6., 56.), "{g:?}");
    assert_eq!(fx.running(cx), 1);
    fx.settle(cx, 2000);
    assert!((fx.ghost(cx).unwrap().at.1 - 56.).abs() < 1.);
    assert_eq!(fx.running(cx), 0);

    // Another target: the old mark fades out, the new one in.
    let old = fx.ws.read_with(cx, |w, _| w.sidebar_mark());
    fx.ws.update(cx, |w, cx| w.sidebar_hover(&c, Some(b), Pointer::Row { index: b, frac: 0.5 }, cx));
    cx.run_until_parked();
    let (next_in, out) = fx.ws.read_with(cx, |w, _| w.drag_mark_fades());
    assert!(next_in.is_some() && next_in != in_serial);
    assert_eq!(out, Some(old));
    fx.settle(cx, FAST + 10);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.drag_mark_fades()).1, None);

    fx.pointer(cx, 10., 200.);
    fx.settle(cx, 2000);
    cx.simulate_keystrokes(fx.win, "escape");
    cx.run_until_parked();
    assert_eq!(fx.ws.read_with(cx, |w, _| (w.sidebar_mark(), w.sidebar_drag_row())), (Mark::None, None), "final at once");
    let g = fx.ghost(cx).expect("fading back");
    assert!(g.returning && g.target == (6., 96.), "back to its origin: {g:?}");
    assert!(fx.running(cx) >= 1);
    fx.settle(cx, MID + 10);
    fx.settle(cx, 10);
    assert_eq!(fx.ghost(cx), None);
    assert_eq!(fx.running(cx), 0);
    assert_eq!(fx.disk(), "* A\n* B\n* C\n");

    // Off: the ghost sits on the pointer and nothing runs.
    let w = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| w.update(cx, |w, cx| w.set_setting("motion", "off", window, cx).unwrap())).unwrap();
    fx.settle(cx, 10);
    fx.carry(cx);
    fx.pointer(cx, 10., 300.);
    assert_eq!(fx.ghost(cx).unwrap().at, (6., 296.));
    assert_eq!(fx.running(cx), 0);
    cx.simulate_keystrokes(fx.win, "escape");
    cx.run_until_parked();
    assert_eq!((fx.ghost(cx), fx.running(cx)), (None, 0));
}

#[gpui_kit::test]
fn real_pointer_events_move_the_ghost(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let (c, _) = fx.row(cx, "C");
    let (b, _) = fx.row(cx, "B");
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let from = vcx.debug_bounds(Box::leak(format!("sidebar-row-{c}").into_boxed_str())).unwrap().center();
    let to = vcx.debug_bounds(Box::leak(format!("sidebar-row-{b}").into_boxed_str())).unwrap().center();
    vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(point(from.x + px(8.), from.y), MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    let g = fx.ws.read_with(&vcx, |w, cx| w.drag_ghost(cx)).expect("ghost from a real drag");
    assert!(g.target.1 < g.at.1 - 10., "heading up towards B: {g:?}");
    // The ghost sits under the pointer and must not take the release from the row.
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(fx.ws.read_with(&vcx, |w, cx| w.drag_ghost(cx)), None);
    assert_ne!(fx.disk(), "* A\n* B\n* C\n", "the real release dropped C on B");
}

#[gpui_kit::test]
fn drag_does_not_delay_drop(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let (b, _) = fx.carry(cx);
    fx.pointer(cx, 10., 300.);
    assert!(fx.ghost(cx).is_some(), "mid-flight at the release");
    fx.ws.update(cx, |w, cx| {
        w.sidebar_drop(Some(b), cx);
        // The drop's own turn.
        assert_eq!((w.sidebar_drag_row(), w.sidebar_mark(), w.drag_ghost(cx)), (None, Mark::None, None));
        assert_eq!(w.drag_mark_fades(), (None, None), "no mark left on rows that are about to change");
    });
    cx.run_until_parked();
    assert_eq!(fx.disk(), "* A\n* C\n* B\n", "moved without the clock");
}

#[gpui_kit::test]
fn sidebar_toggle_slides(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let full = fx.ws.read_with(cx, |w, _| w.sidebar_w());
    let slide = |cx: &TestAppContext| fx.ws.read_with(cx, |w, cx| w.sidebar_slide(cx));
    let shown = |cx: &TestAppContext| fx.ws.read_with(cx, |w, _| w.sidebar_visible());
    let filter_focused = |cx: &mut TestAppContext| {
        let ws = fx.ws.clone();
        cx.update_window(fx.win, |_, window, cx| ws.read(cx).filter_input().read(cx).focus_handle(cx).is_focused(window)).unwrap()
    };
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.read(cx).filter_input().clone().read(cx).focus_handle(cx).focus(window, cx)).unwrap();
    cx.run_until_parked();
    assert!(filter_focused(cx));
    assert_eq!(slide(cx), None);

    fx.ws.update(cx, |w, cx| w.toggle_sidebar(cx));
    cx.run_until_parked();
    assert!(!shown(cx), "final at the press");
    assert!(!filter_focused(cx), "a hidden box keeps no focus");
    let s = slide(cx).expect("sliding shut");
    assert_eq!((s.from, s.to, s.width), (full, 0., full));
    assert!(VisualTestContext::from_window(fx.win, cx).debug_bounds("sidebar-closing").is_some());
    assert_eq!(fx.running(cx), 1);
    cx.executor().advance_clock(Duration::from_millis(MID / 4));
    let mid = slide(cx).unwrap().width;
    assert!(mid > 0. && mid < full, "{mid}");

    // Again mid-slide: from where it is, no queue.
    fx.ws.update(cx, |w, cx| w.toggle_sidebar(cx));
    cx.run_until_parked();
    assert!(shown(cx));
    let s = slide(cx).unwrap();
    assert!((s.from - mid).abs() < 0.01 && s.to == full, "{s:?}");
    assert_eq!(fx.running(cx), 1);
    fx.settle(cx, MID + 10);
    assert_eq!((slide(cx), fx.running(cx)), (None, 0));

    // The key does the same.
    cx.simulate_keystrokes(fx.win, "ctrl-c b");
    cx.run_until_parked();
    assert!(!shown(cx));
    assert_eq!(slide(cx).expect("slides from the key").to, 0.);
    fx.settle(cx, MID + 10);
    assert_eq!((slide(cx), fx.running(cx)), (None, 0));

    for level in ["off", "reduced"] {
        let w = fx.ws.clone();
        cx.update_window(fx.win, |_, window, cx| w.update(cx, |w, cx| w.set_setting("motion", level, window, cx).unwrap())).unwrap();
        fx.settle(cx, 500);
        for _ in 0..2 {
            fx.ws.update(cx, |w, cx| w.toggle_sidebar(cx));
            cx.run_until_parked();
            assert_eq!((slide(cx), fx.running(cx)), (None, 0), "{level} snaps");
        }
    }
}
