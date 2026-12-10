//! Plan 8, Task 4: fold, unfold, cycle and narrow move. Assertions are on state, the rows the
//! editor asked the hook about, the running count and pure maths, never pixels.
use en_app::fold_motion;
use en_app::motion::tokens::{self, FOLD, MID};
use en_app::motion::{fx, Motion, MotionSetting};
use en_editor::actions::{CycleGlobal, CycleLocal};
use en_editor::{EditorTheme, FxLog, OrgEditor};
use gpui_kit::{AnyWindowHandle, point, px, size, AppContext as _, Bounds, Entity, Hsla, TestAppContext, WindowBounds, WindowOptions};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};
use std::time::Duration;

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
        faces: std::rc::Rc::new(faces),
        heading_colors: [gpui_kit::black(); 8],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
    }
}

struct Fx {
    win: AnyWindowHandle,
    ed: Entity<OrgEditor>,
}

fn open(cx: &mut TestAppContext, text: &str, s: Startup, height: f32, setting: MotionSetting) -> Fx {
    cx.update(gpui_kit::init);
    cx.update(|cx| Motion::install(cx, setting));
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(height))))),
        ..Default::default()
    };
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| {
                    let mut e = OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx);
                    e.set_fold_fx(Some(fold_motion::hook()));
                    e
                })
            })
        })
        .expect("open window");
    cx.run_until_parked();
    let fx = Fx { win: win.into(), ed };
    let fh = fx.ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(fx.win, |_, w, cx| fh.focus(w, cx)).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn tab(&self, cx: &mut TestAppContext) {
        let fh = self.ed.read_with(cx, |e, _| e.focus_handle().clone());
        cx.update_window(self.win, |_, w, cx| fh.dispatch_action(&CycleLocal, w, cx)).unwrap();
        cx.run_until_parked();
    }
    fn shift_tab(&self, cx: &mut TestAppContext) {
        let fh = self.ed.read_with(cx, |e, _| e.focus_handle().clone());
        cx.update_window(self.win, |_, w, cx| fh.dispatch_action(&CycleGlobal, w, cx)).unwrap();
        cx.run_until_parked();
    }
    fn chevrons(&self, cx: &mut TestAppContext) -> usize {
        self.ed.read_with(cx, |e, _| e.fx_log().iter().filter(|l| matches!(l, FxLog::Chevron(_))).count())
    }
}

/// Delivers the next frame's callbacks (a test has no frame loop), twice: the second drops the
/// tokens of effects that ended.
fn frames(fx: &Fx, cx: &mut TestAppContext) {
    for _ in 0..2 {
        cx.update_window(fx.win, |_, w, cx| w.simulate_next_frame(cx)).unwrap();
        cx.run_until_parked();
    }
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

/// `* H` with `n` children `** c{i}`, then a second top heading.
fn family(n: usize) -> String {
    let mut s = String::from("* H\n");
    for i in 0..n {
        s.push_str(&format!("** c{i}\n"));
    }
    s.push_str("* Z\n");
    s
}

#[gpui_kit::test]
fn unfolded_rows_appear_at_once(cx: &mut TestAppContext) {
    // Unfolding paints no row effect: the only thing that moves is the heading's chevron.
    let fx = open(cx, &family(40), Startup::Overview, 150., MotionSetting::Full);
    fx.tab(cx);
    let rows = fx.ed.read_with(cx, |e, _| e.view().rows().len());
    assert_eq!(rows, 42, "the children are rows in the key's own turn");
    assert_eq!(fx.chevrons(cx), 1);
    assert!(running(cx) <= 1, "{} running: only the chevron may", running(cx));
    // A global cycle, a narrow and a widen start nothing at all.
    cx.executor().advance_clock(Duration::from_millis(MID + 400));
    frames(&fx, cx);
    fx.shift_tab(cx);
    fx.ed.update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    fx.ed.update(cx, |e, cx| e.widen_view(cx));
    cx.run_until_parked();
    assert_eq!((fx.chevrons(cx), running(cx)), (0, 0));
}

#[gpui_kit::test]
fn fold_big_change_one_rebuild_each(cx: &mut TestAppContext) {
    let fx = open(cx, &family(tokens::SNAP_ROWS + 30), Startup::ShowAll, 400., MotionSetting::Full);
    let before = fx.ed.read_with(cx, |e, _| e.fold_rebuilds());
    fx.tab(cx);
    fx.tab(cx);
    fx.shift_tab(cx);
    let rebuilds = fx.ed.read_with(cx, |e, _| e.fold_rebuilds()) - before;
    assert_eq!(rebuilds, 3, "one rebuild per change");
}

#[gpui_kit::test]
fn fold_rebuild_count_unchanged(cx: &mut TestAppContext) {
    let run = |cx: &mut TestAppContext, setting| {
        let fx = open(cx, &family(6), Startup::Overview, 300., setting);
        fx.tab(cx);
        fx.tab(cx);
        fx.shift_tab(cx);
        fx.ed.update(cx, |e, cx| e.narrow_to_heading(0, cx));
        cx.run_until_parked();
        fx.ed.update(cx, |e, cx| e.widen_view(cx));
        cx.run_until_parked();
        fx.ed.read_with(cx, |e, _| e.fold_rebuilds())
    };
    let off = run(cx, MotionSetting::Off);
    let full = run(cx, MotionSetting::Full);
    assert!(off >= 4, "the sequence rebuilds: {off}");
    assert_eq!(off, full);
}

#[gpui_kit::test]
fn fold_text_state_immediate(cx: &mut TestAppContext) {
    let text = family(5);
    let fx = open(cx, &text, Startup::ShowAll, 300., MotionSetting::Full);
    fx.tab(cx); // fold H: its children go; no clock advance, no extra frame
    let (rows, point, now_text) = fx.ed.read_with(cx, |e, cx| (e.view().rows().len(), e.point(), e.text(cx).to_string()));
    assert_eq!(rows, 2, "H (folded) and Z");
    assert_eq!(point, 0);
    assert_eq!(now_text, text, "the bytes never change");
    // A caret inside a subtree that folds lifts to the heading, in the same turn.
    fx.tab(cx);
    let at = text.find("c2").unwrap();
    fx.ed.update(cx, |e, cx| e.set_point(at, cx));
    fx.ed.update(cx, |e, cx| e.fold_heads(0..1, cx));
    let (rows, point) = fx.ed.read_with(cx, |e, _| (e.view().rows().len(), e.point()));
    assert_eq!((rows, point), (2, 0));
}

#[gpui_kit::test]
fn repeated_fold_one_effect(cx: &mut TestAppContext) {
    let fx = open(cx, &family(10), Startup::ShowAll, 300., MotionSetting::Full);
    for _ in 0..5 {
        fx.tab(cx);
    }
    assert_eq!(fx.chevrons(cx), 1, "one chevron effect: only the latest change is painted");
    cx.executor().advance_clock(Duration::from_millis(MID + 400));
    frames(&fx, cx);
    assert_eq!(running(cx), 0, "nothing left behind");
}

#[test]
fn chevron_rotates_from_state() {
    assert_eq!(fx::chevron_angle(0.0), 0.0);
    assert!((fx::chevron_angle(1.0) - std::f32::consts::FRAC_PI_2).abs() < 1e-6, "a quarter turn open");
    let (a, b) = (fx::chevron_angle(0.25), fx::chevron_angle(0.75));
    assert!(0.0 < a && a < b && b < std::f32::consts::FRAC_PI_2);
    assert_eq!(fx::chevron_angle(2.0), std::f32::consts::FRAC_PI_2, "clamped");
}

#[gpui_kit::test]
fn chevron_off_shows_end_state(cx: &mut TestAppContext) {
    let fx = open(cx, &family(3), Startup::Overview, 300., MotionSetting::Off);
    fx.tab(cx);
    assert_eq!(fx.chevrons(cx), 1, "the chevron is asked for");
    assert_eq!(running(cx), 0, "but off counts nothing");
}

#[test]
fn sidebar_folds_use_tokens() {
    assert_eq!(en_app::fold_anim::DURATION_MS, FOLD);
    assert_eq!(en_app::fold_anim::SNAP_ROWS, tokens::SNAP_ROWS);
    // The sidebar's chevron reads the same pure function as the editor's.
    let t = en_app::fold_anim::Tween::new(true, 0);
    assert!((fx::chevron_angle(t.value(FOLD)) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
}
