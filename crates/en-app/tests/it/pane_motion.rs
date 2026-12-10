//! Plan 10, Task 7: inactive panes dim; splits, closes, resizes and pane focus are paint-only motion.
use en_app::motion::tokens::{FAST, MID};
use en_app::motion::Motion;
use en_app::panes::SplitDir;
use en_app::workspace::{Args, Workspace};
use en_editor::{MotionEvent, OrgEditor};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `a.org` is open in one pane, the preset is Emacs, motion is full.
fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), "* One\nbody\n* Two\n").unwrap(); // gate: allowed
    std::fs::write(data.path().join("settings.json"), br#"{"autosave":false,"motion":"full"}"#).unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.set_preset(Preset::Emacs, cx));
    let fx = Fx { win: win.into(), ws, _root: root, _data: data };
    // Focus listeners run only in an active window.
    cx.update_window(fx.win, |_, window, _| window.activate_window()).unwrap();
    fx.with(cx, |w, window, cx| w.open_file(Path::new("a.org"), window, cx));
    fx.settle(cx);
    fx
}

impl Fx {
    fn with<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    fn keys(&self, keys: &str, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn split(&self, dir: SplitDir, cx: &mut TestAppContext) {
        self.with(cx, |w, window, cx| w.split_pane(dir, window, cx));
        self.draw(cx);
    }
    fn draw(&self, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }
    fn settle(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(2000));
        cx.run_until_parked();
        self.draw(cx);
    }
    fn views(&self, cx: &mut TestAppContext) -> Vec<Entity<OrgEditor>> {
        let p = self._root.path().join("a.org");
        self.ws.read_with(cx, |w, cx| w.views_of(&p, cx).iter().map(|t| t.read(cx).editor().cloned().expect("editor")).collect())
    }
    fn focused(&self, cx: &mut TestAppContext) -> Entity<OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn panes(&self, cx: &mut TestAppContext) -> usize {
        self.ws.read_with(cx, |w, cx| w.pane_count(cx))
    }
}

#[gpui_kit::test]
fn inactive_panes_dim(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(SplitDir::Right, cx);
    fx.split(SplitDir::Below, cx);
    let order = fx.ws.read_with(cx, |w, cx| w.pane_order(cx));
    assert_eq!(order.len(), 3);
    let focused = fx.focused(cx);
    let dimmed = fx.ws.read_with(cx, |w, _| w.dimmed_panes());
    assert_eq!(dimmed.len(), 2, "the two unfocused panes: {dimmed:?} of {order:?}");
    assert!(!dimmed.contains(&order[0].as_u64()), "the focused (first) pane is not dimmed");
    for v in fx.views(cx) {
        assert_eq!(v.read_with(cx, |e, _| e.pane_active()), v == focused);
    }

    fx.with(cx, |w, window, cx| w.set_setting("dim_inactive_panes", "false", window, cx).unwrap());
    assert!(fx.ws.read_with(cx, |w, _| w.dimmed_panes()).is_empty());
}

#[gpui_kit::test]
fn split_lays_out_once(cx: &mut TestAppContext) {
    let fx = build(cx);
    // A text width other than the default, so setting up a view has something to apply.
    fx.with(cx, |w, window, cx| w.set_setting("measure_px", "800", window, cx).unwrap());
    fx.settle(cx);
    let splits = Rc::new(RefCell::new(0));
    let seen = splits.clone();
    let _sub = cx.update(|cx| {
        cx.subscribe(&fx.ws, move |_, ev: &MotionEvent, _| {
            if matches!(ev, MotionEvent::PaneSplit { .. }) {
                *seen.borrow_mut() += 1;
            }
        })
    });
    let before = fx.focused(cx);
    fx.keys("ctrl-x 3", cx);
    // No frame was asked for and the clock has not moved: layout and focus are already final.
    assert_eq!(fx.panes(cx), 2);
    assert_eq!(fx.focused(cx), before);
    let new = fx.views(cx).into_iter().find(|v| *v != before).expect("the new view");
    cx.executor().advance_clock(Duration::from_millis(MID + 10));
    cx.run_until_parked();
    fx.draw(cx);
    fx.draw(cx);
    assert_eq!(new.read_with(cx, |e, _| e.remeasures()), 1);
    assert_eq!(*splits.borrow(), 1);
}

#[gpui_kit::test]
fn pane_motion_off_creates_no_effects(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.with(cx, |w, window, cx| w.set_setting("motion", "off", window, cx).unwrap());
    fx.settle(cx);
    for (keys, panes) in [("ctrl-x 3", 2), ("ctrl-x }", 2), ("ctrl-x o", 2), ("ctrl-x 0", 1)] {
        fx.keys(keys, cx);
        fx.draw(cx);
        assert_eq!(fx.panes(cx), panes, "{keys}");
        assert_eq!(cx.update(|cx| Motion::running(cx)), 0, "{keys}");
    }
}

#[gpui_kit::test]
fn repeated_resize_one_effect(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(SplitDir::Right, cx);
    fx.settle(cx);
    let focused = fx.ws.read_with(cx, |w, cx| w.pane_order(cx))[0].as_u64();
    for _ in 0..5 {
        fx.keys("ctrl-x }", cx);
        fx.draw(cx);
        cx.executor().advance_clock(Duration::from_millis(FAST / 10));
    }
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.pane_covers(cx)), vec![focused]);
}
