//! Plan 8, Task 2: the driver, idle frames and the event contract. Assertions are on state, the
//! running count and frame callbacks, never pixels.
use en_app::motion::tokens::{DROP_PX, MAX_EFFECTS, MID, REDUCED_FADE};
use en_app::motion::{events, fx, Level, Motion, MotionEvent, MotionSetting};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{
    div, hsla, point, px, size, AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, EventEmitter, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, Window, WindowHandle,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// A window whose content is whatever `build` returns while `show` is set.
struct V {
    show: bool,
    build: Rc<dyn Fn(&App) -> Vec<AnyElement>>,
}

impl Render for V {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kids = if self.show { (self.build)(cx) } else { Vec::new() };
        div().size(px(200.)).children(kids)
    }
}

fn open(cx: &mut TestAppContext, setting: MotionSetting, build: impl Fn(&App) -> Vec<AnyElement> + 'static) -> WindowHandle<V> {
    cx.update(|cx| Motion::install(cx, setting));
    let build: Rc<dyn Fn(&App) -> Vec<AnyElement>> = Rc::new(build);
    let win = cx.open_window(size(px(200.), px(200.)), move |_, _| V { show: true, build });
    cx.run_until_parked();
    win
}

/// Delivers the next frame's callbacks (tests have no platform frame loop) and returns how many ran.
fn frame(win: &WindowHandle<V>, cx: &mut TestAppContext) -> usize {
    let n = win.update(cx, |_, window, cx| window.simulate_next_frame(cx)).unwrap();
    cx.run_until_parked();
    n
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

fn ms(cx: &mut TestAppContext, n: u64) {
    cx.executor().advance_clock(Duration::from_millis(n));
}

#[gpui_kit::test]
fn frames_stop_when_idle(cx: &mut TestAppContext) {
    let win = open(cx, MotionSetting::Full, |cx| vec![fx::drop_in(div().child("x"), "k", DROP_PX, cx)]);
    assert_eq!(running(cx), 1, "the effect counts while it runs");
    assert_eq!(frame(&win, cx), 1, "a running effect asks for the next frame");
    ms(cx, MID + 40);
    frame(&win, cx);
    assert_eq!(running(cx), 0, "the count reaches zero within one frame of the end");
    for _ in 0..5 {
        assert_eq!(frame(&win, cx), 0, "no frame is requested once idle");
    }
}

#[gpui_kit::test]
fn off_creates_no_effects(cx: &mut TestAppContext) {
    let all = |cx: &App| {
        let b = Bounds::new(point(px(0.), px(0.)), size(px(10.), px(10.)));
        let c = hsla(0.1, 0.5, 0.5, 1.);
        vec![
            fx::drop_in(div().child("a"), "a", DROP_PX, cx),
            fx::flash(div().child("b"), "b", c, cx),
            fx::pulse(div().child("c"), "c", c, cx),
            fx::sweep(div().child("d"), "d", px(40.), cx),
            fx::fly(b, b, "e", cx),
            fx::burst(point(px(5.), px(5.)), "f", cx),
            fx::chevron(true, "g", cx).into_any_element(),
        ]
    };
    let win = open(cx, MotionSetting::Off, all);
    assert_eq!(running(cx), 0);
    assert_eq!(frame(&win, cx), 0, "Off requests no frame");

    // Reduced: no flying, bursting or movement; the fades last REDUCED_FADE, far less than MID.
    let win = open(cx, MotionSetting::Reduced, all);
    assert!(running(cx) <= 3, "only drop_in, flash and pulse fade: {}", running(cx));
    ms(cx, REDUCED_FADE + 20);
    frame(&win, cx);
    assert_eq!(running(cx), 0);
    assert_eq!(frame(&win, cx), 0);
}

#[gpui_kit::test]
fn effects_cap_snaps_excess(cx: &mut TestAppContext) {
    let win = open(cx, MotionSetting::Full, |cx| {
        (0..MAX_EFFECTS + 1).map(|i| fx::drop_in(div().child("x"), ("many", i), DROP_PX, cx)).collect()
    });
    assert_eq!(running(cx), MAX_EFFECTS, "40 animate, the 41st snaps");
    ms(cx, MID + 40);
    frame(&win, cx);
    assert_eq!(running(cx), 0);
}

#[gpui_kit::test]
fn closed_overlay_clears_effects(cx: &mut TestAppContext) {
    let win = open(cx, MotionSetting::Full, |cx| vec![fx::drop_in(div().child("x"), "k", DROP_PX, cx)]);
    assert_eq!(running(cx), 1);
    win.update(cx, |v, _, cx| {
        v.show = false;
        cx.notify();
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(running(cx), 0, "dropping the view's effect ends its token");
}

struct Src;
impl EventEmitter<MotionEvent> for Src {}

#[gpui_kit::test]
fn events_reach_subscriber_in_order(cx: &mut TestAppContext) {
    cx.update(|cx| Motion::install(cx, MotionSetting::Full));
    let src = cx.new(|_| Src);
    let seen: Rc<RefCell<Vec<MotionEvent>>> = Default::default();
    let log = seen.clone();
    let _sub = cx.update(|cx| {
        events::subscribe_with(&src, cx, move |ev, cx| {
            log.borrow_mut().push(ev.clone());
            events::dispatch(ev, cx); // the real handler runs too: unknown and stale events are ignored
        })
    });
    let _real = cx.update(|cx| events::subscribe(&src, cx));
    let evs = vec![
        MotionEvent::CaptureOpened,
        MotionEvent::TodoChanged { file: PathBuf::from("/never/opened.org"), offset: 9999, from: None, to: Some("DONE".into()) },
        MotionEvent::CaptureAborted,
    ];
    for e in evs.clone() {
        src.update(cx, |_, cx| cx.emit(e));
    }
    assert_eq!(*seen.borrow(), evs, "delivered in emit order");
    assert_eq!(running(cx), 0, "an event for an unopened file starts no effect");
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Ws {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn workspace(cx: &mut TestAppContext, motion: Option<&str>) -> Ws {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("x.org"), "* A\n** child\n* B\n");
    if let Some(m) = motion {
        put(&data.path().join("settings.json"), &format!(r#"{{"motion":"{m}"}}"#));
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    Ws { win: win.into(), ws, root, _data: data }
}

/// The text, caret and saved bytes after each key of a fixed script.
fn script(cx: &mut TestAppContext, motion: &str) -> Vec<(String, usize, Vec<u8>)> {
    let f = workspace(cx, Some(motion));
    let want = if motion == "off" { Level::Off } else { Level::Full };
    assert_eq!(cx.update(|cx| Motion::level(cx)), want);
    let ws = f.ws.clone();
    cx.update_window(f.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("x.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = f.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(f.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    let end = ed.read_with(cx, |e, cx| e.text(cx).len());
    ed.update(cx, |e, cx| e.set_point(end, cx));
    let mut out = Vec::new();
    let path = f.root.path().join("x.org");
    for keys in ["a b c", "ctrl-x ctrl-s"] {
        cx.simulate_keystrokes(f.win, keys);
        cx.run_until_parked();
        out.push((ed.read_with(cx, |e, cx| e.text(cx).to_string()), ed.read_with(cx, |e, _| e.point()), std::fs::read(&path).unwrap()));
    }
    ed.update(cx, |e, cx| e.set_point(0, cx));
    for keys in ["tab", "tab", "ctrl-c ctrl-t", "ctrl-x ctrl-s"] {
        cx.simulate_keystrokes(f.win, keys);
        cx.run_until_parked();
        out.push((ed.read_with(cx, |e, cx| e.text(cx).to_string()), ed.read_with(cx, |e, _| e.point()), std::fs::read(&path).unwrap()));
    }
    out
}

#[gpui_kit::test]
fn keys_apply_before_any_frame(cx: &mut TestAppContext) {
    // No frame is delivered and no clock advanced between keys: the state after each key is the
    // same with animation on as with it off.
    let full = script(cx, "full");
    let off = script(cx, "off");
    assert_eq!(full, off);
    assert_ne!(full[0].0, "* A\n** child\n* B\n", "typing landed");
}

#[gpui_kit::test]
fn os_switch_applied_on_activation(cx: &mut TestAppContext) {
    let f = workspace(cx, None); // setting: system
    assert_eq!(cx.update(|cx| Motion::level(cx)), Level::Full);
    cx.update(|cx| Motion::set_probe(cx, Arc::new(|| true)));
    // Another window takes the focus, then ours is activated again.
    let _other = cx.open_window(size(px(50.), px(50.)), |_, _| V { show: false, build: Rc::new(|_| Vec::new()) });
    cx.run_until_parked();
    cx.update_window(f.win, |_, window, _| window.activate_window()).unwrap();
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| Motion::level(cx)), Level::Reduced);
    assert!(cx.update(|cx| cx.reduce_motion()), "mirrored into GPUI's own switch");
}
