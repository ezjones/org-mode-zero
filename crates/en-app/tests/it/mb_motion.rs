//! Plan 8, Task 3: minibuffer, M-x and the search overlay move. Assertions are on effect keys, the
//! running count and state, never pixels.
use en_app::completing::{Accepted, Candidate, Payload, Request, Source};
use en_app::mb_motion::spring_step;
use en_app::minibuffer::Minibuffer;
use en_app::motion::tokens::{FAST, GLIDE, MID};
use en_app::motion::{fx, Motion};
use en_app::search_overlay::SearchOverlay;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

type Got = Rc<RefCell<Vec<Accepted>>>;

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

fn build(cx: &mut TestAppContext, motion: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), "* Home\nThe roof leaks.\n** Sub\nx\n");
    put(&root.path().join("b.org"), "* Yard\nA roof garden.\n");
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
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| ed.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
    fx.set(cx, "motion", motion);
    fx
}

impl Fx {
    fn set(&self, cx: &mut TestAppContext, k: &str, v: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting(k, v, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn read(&self, cx: &mut TestAppContext, r: Request) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.completing_read(r, window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn mb(&self, cx: &TestAppContext) -> Entity<Minibuffer> {
        self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open")
    }
    fn closing(&self, cx: &TestAppContext) -> Option<Entity<Minibuffer>> {
        self.ws.read_with(cx, |w, _| w.closing_minibuffer().cloned())
    }
}

fn req(n: usize, got: &Got) -> Request {
    let candidates =
        (0..n).map(|i| Candidate { text: format!("cand-{i:02}"), annotation: None, payload: Payload::None }).collect();
    let got = got.clone();
    Request::new("Pick ", "test-prompt", vec![Source { name: "", narrow: None, candidates }], Rc::new(move |a, _, _, _| got.borrow_mut().push(a)))
}

fn ms(cx: &mut TestAppContext, n: u64) {
    cx.executor().advance_clock(Duration::from_millis(n));
    cx.run_until_parked();
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

#[gpui_kit::test]
fn minibuffer_open_registers_one_drop_in(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let got = Got::default();
    fx.read(cx, req(5, &got));
    let mb = fx.mb(cx);
    let serial = mb.read_with(cx, |m, _| m.serial());
    let want = format!("mb:{serial}");
    let keys = mb.read_with(cx, |m, _| m.motion_keys());
    assert_eq!(keys.iter().filter(|k| **k == want).count(), 1, "{keys:?}");
    mb.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let again = mb.read_with(cx, |m, _| m.motion_keys());
    assert_eq!(again.iter().filter(|k| **k == want).count(), 1, "a re-render adds no second drop-in");
    fx.read(cx, req(5, &got));
    let inner = fx.mb(cx);
    assert_ne!(inner.read_with(cx, |m, _| m.serial()), serial, "a recursive minibuffer is its own panel");
    assert_eq!(mb.read_with(cx, |m, _| m.motion_keys()).iter().filter(|k| **k == want).count(), 1);
    assert!(running(cx) >= 1);
}

#[gpui_kit::test]
fn rows_cascade_by_visible_index(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.read(cx, req(30, &Got::default()));
    let mb = fx.mb(cx);
    let d = mb.read_with(cx, |m, _| m.cascade_delays());
    assert_eq!(d.len(), 15, "one effect per drawn row: {d:?}");
    for (i, delay) in &d {
        assert_eq!(*delay, fx::cascade_delay(*i), "row {i}");
    }
    assert_eq!(d[14].1, fx::cascade_delay(12), "rows past 12 share the 12 delay");
    cx.simulate_input(fx.win, "cand-1");
    cx.run_until_parked();
    assert_eq!(mb.read_with(cx, |m, _| m.cascade_delays()), d, "narrowing starts no new cascade");
}

#[gpui_kit::test]
fn selection_glide_retargets(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.read(cx, req(10, &Got::default()));
    let mb = fx.mb(cx);
    for _ in 0..3 {
        fx.keys(cx, "down");
        ms(cx, 13);
    }
    let serial = mb.read_with(cx, |m, _| m.serial());
    let glides = mb.read_with(cx, |m, _| m.motion_keys()).into_iter().filter(|k| k.starts_with("mb-glide:")).collect::<Vec<_>>();
    assert_eq!(glides, vec![format!("mb-glide:{serial}")], "one glide, retargeted");
    let sel = mb
        .read_with(cx, |m, _| m.drawn_rows())
        .iter()
        .position(|r| matches!(r, en_app::minibuffer::MbRow::Cand { selected: true, .. }))
        .unwrap();
    assert_eq!(mb.read_with(cx, |m, _| m.glide_target()), sel as f32);
    // The pure spring keeps its velocity across a retarget.
    let (p1, v1) = spring_step(GLIDE, 0.0, 0.0, 1.0, 0.016);
    assert!(p1 > 0.0 && v1 > 0.0);
    let (_, v2) = spring_step(GLIDE, p1, v1, 2.0, 0.016);
    assert!(v2 > v1, "velocity is kept and grows toward the new target: {v1} {v2}");
}

#[gpui_kit::test]
fn chosen_row_flash_then_close(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let got = Got::default();
    fx.read(cx, req(5, &got));
    let mb = fx.mb(cx);
    let serial = mb.read_with(cx, |m, _| m.serial());
    fx.keys(cx, "enter");
    assert_eq!(got.borrow().len(), 1, "the action ran in the same turn");
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_none()));
    let closing = fx.closing(cx).expect("kept painting while the flash plays");
    let flashes = closing.read_with(cx, |m, _| m.motion_keys()).into_iter().filter(|k| k.starts_with("mb-flash:")).count();
    assert_eq!(flashes, 1);
    assert_eq!(closing.read_with(cx, |m, _| m.serial()), serial);
    ms(cx, FAST + 20);
    assert!(fx.closing(cx).is_none(), "gone after FAST");
    assert_eq!(got.borrow().len(), 1);

    fx.set(cx, "motion", "off");
    fx.read(cx, req(5, &got));
    fx.keys(cx, "enter");
    assert_eq!(got.borrow().len(), 2);
    assert!(fx.closing(cx).is_none(), "off closes at once");
}

#[gpui_kit::test]
fn command_runs_before_flash_ends(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.keys(cx, "alt-x");
    cx.simulate_input(fx.win, "narrow-to-subtree");
    cx.run_until_parked();
    fx.keys(cx, "enter");
    let narrowed = fx.ws.read_with(cx, |w, cx| w.narrowed_to(cx).is_some());
    assert!(narrowed, "the command ran before any frame");
    assert!(fx.closing(cx).is_some(), "while the flash still plays");
}

#[gpui_kit::test]
fn search_overlay_scrim_and_drop(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.keys(cx, "ctrl-\\");
    let o: Entity<SearchOverlay> = fx.ws.read_with(cx, |w, _| w.search_overlay().cloned()).expect("overlay");
    let keys = o.read_with(cx, |o, _| o.motion_keys());
    assert!(keys.iter().any(|k| k.starts_with("overlay-fade:")), "{keys:?}");
    assert!(keys.iter().any(|k| k.starts_with("overlay-drop:")), "{keys:?}");
    assert_eq!(en_app::search_ui::FADE_MS, MID);
    cx.simulate_input(fx.win, "roof");
    cx.run_until_parked();
    ms(cx, en_app::search_ui::DEBOUNCE_MS * 4);
    let rows = o.read_with(cx, |o, _| o.rows().len());
    assert_eq!(rows, 2);
    let cascade = |cx: &TestAppContext| o.read_with(cx, |o, _| o.motion_keys().iter().filter(|k| k.starts_with("search-row:")).count());
    assert_eq!(cascade(cx), 2, "first 12 rows cascade");
    let (g, r) = o.read_with(cx, |o, _| (o.generation(), o.rows().to_vec()));
    let stale = o.update(cx, |o, cx| o.apply_result(g - 1, r, cx));
    assert!(!stale);
    assert_eq!(cascade(cx), 2, "a stale generation starts no effect");
}

#[gpui_kit::test]
fn rapid_open_close_no_leak(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let got = Got::default();
    for _ in 0..50 {
        fx.read(cx, req(8, &got));
        fx.keys(cx, "ctrl-g");
    }
    ms(cx, 1000);
    assert!(fx.closing(cx).is_none());
    assert_eq!(running(cx), 0, "no effect outlives its panel");
}
