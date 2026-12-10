//! Plan 8, Task 8 (part C): tab open and close, the underline and the dirty dot. Assertions are on
//! the model, effect keys and the running count, never pixels.
use en_app::motion::tokens::{FAST, MID};
use en_app::motion::Motion;
use en_app::tab_motion::TabFx;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
use std::time::Duration;

const FILES: [&str; 6] = ["a.org", "b.org", "c.org", "d.org", "e.org", "f.org"];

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
    for f in FILES {
        put(&root.path().join(f), "* H\n");
    }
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
    cx.update_window(fx.win, |_, window, cx| w.update(cx, |w, cx| w.set_setting("motion", motion, window, cx).unwrap())).unwrap();
    fx.settle(cx, 1000);
    fx
}

impl Fx {
    /// Moves the clock and draws a frame.
    fn settle(&self, cx: &mut TestAppContext, ms: u64) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
        self.draw(cx);
    }
    fn draw(&self, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }
    fn open(&self, cx: &mut TestAppContext, name: &str) {
        let w = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| w.update(cx, |w, cx| w.open_file(Path::new(name), window, cx))).unwrap();
        cx.run_until_parked();
        self.draw(cx);
    }
    fn close(&self, cx: &mut TestAppContext) {
        let w = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| w.update(cx, |w, cx| w.close_tab(window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn effects(&self, cx: &TestAppContext) -> Vec<TabFx> {
        self.ws.read_with(cx, |w, _| w.tab_effects())
    }
    fn names(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.tab_paths(cx).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect())
    }
    fn active(&self, cx: &TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.active_path(cx).unwrap().file_name().unwrap().to_string_lossy().into_owned())
    }
    fn running(&self, cx: &mut TestAppContext) -> usize {
        cx.update(|cx| Motion::running(cx))
    }
}

fn closes(all: &[TabFx]) -> Vec<&str> {
    all.iter().filter_map(|e| match e { TabFx::Close(n) => Some(n.as_str()), _ => None }).collect()
}

#[gpui_kit::test]
fn tab_open_close(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open(cx, "a.org");
    assert!(fx.effects(cx).contains(&TabFx::Open("a.org".into())), "{:?}", fx.effects(cx));
    for f in &FILES[1..] {
        fx.open(cx, f);
    }
    fx.settle(cx, 1000);
    assert!(fx.effects(cx).is_empty(), "{:?}", fx.effects(cx));
    assert_eq!(fx.running(cx), 0);

    // The model is final at the click; only a ghost is left to paint.
    fx.close(cx);
    assert_eq!(fx.names(cx), &FILES[..5]);
    assert_eq!(fx.active(cx), "e.org");
    assert_eq!(closes(&fx.effects(cx)), ["f.org"]);
    for _ in 0..4 {
        fx.close(cx);
    }
    fx.draw(cx);
    assert_eq!(fx.names(cx), ["a.org"]);
    assert_eq!(closes(&fx.effects(cx)), ["f.org", "e.org", "d.org", "c.org", "b.org"]);
    assert!(fx.running(cx) >= 5);
    fx.settle(cx, MID);
    fx.settle(cx, 1000);
    assert!(fx.effects(cx).is_empty(), "{:?}", fx.effects(cx));
    assert_eq!(fx.running(cx), 0);
}

#[gpui_kit::test]
fn tab_motion_off_snaps(cx: &mut TestAppContext) {
    let fx = build(cx, "off");
    fx.open(cx, "a.org");
    fx.open(cx, "b.org");
    fx.close(cx);
    fx.draw(cx);
    assert!(fx.effects(cx).is_empty());
    assert_eq!(fx.running(cx), 0);
}

#[gpui_kit::test]
fn tab_switch_underline_glides(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    for f in &FILES[..3] {
        fx.open(cx, f);
    }
    fx.settle(cx, 2000);
    let lines = |all: Vec<TabFx>| all.into_iter().filter(|e| matches!(e, TabFx::Underline(_))).collect::<Vec<_>>();
    assert!(lines(fx.effects(cx)).is_empty());
    fx.open(cx, "a.org");
    assert_eq!(lines(fx.effects(cx)), [TabFx::Underline("a.org".into())]);
    // Switching again mid-glide retargets the one quad.
    fx.open(cx, "b.org");
    assert_eq!(lines(fx.effects(cx)), [TabFx::Underline("b.org".into())]);
    assert_eq!(fx.running(cx), 1);
    fx.settle(cx, 2000);
    assert!(fx.effects(cx).is_empty(), "{:?}", fx.effects(cx));
    assert_eq!(fx.running(cx), 0);
}

#[gpui_kit::test]
fn tab_dirty_dot_fades(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open(cx, "a.org");
    fx.settle(cx, 2000);
    assert!(fx.effects(cx).is_empty());
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    ed.update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("x", cx);
    });
    fx.draw(cx);
    assert_eq!(fx.effects(cx), [TabFx::Dot("a.org".into(), true)]);
    fx.settle(cx, FAST);
    assert!(fx.effects(cx).is_empty(), "{:?}", fx.effects(cx));
    // Autosave, 2,000 ms after the edit: saved at once, the dot only fades out.
    fx.settle(cx, 2000 - FAST);
    assert_eq!(std::fs::read_to_string(fx.root.path().join("a.org")).unwrap(), "x* H\n");
    assert_eq!(fx.effects(cx), [TabFx::Dot("a.org".into(), false)]);
    fx.settle(cx, FAST);
    assert!(fx.effects(cx).is_empty());
    assert_eq!(fx.running(cx), 0);
}
