//! Issue #113 part 5b: caret blink state machine, smooth glide, notify-only repaint.
use en_editor::{
    blink_active, caret_alpha, caret_width_scale, ease_out, glide_pos, smooth_enabled, CaretBlink, CaretStyle, EditorTheme,
    OrgEditor, FRAME_BUDGET_MS, IDLE_RESUME_MS, BLINK_HALF_MS, SMOOTH_MS,
};
use gpui_kit::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, FontWeight, Hsla, TestAppContext, WindowBounds,
    WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};
use std::time::Duration;

fn faces(_: Face) -> (Hsla, Option<Hsla>, FontWeight, bool) {
    (gpui_kit::black(), None, FontWeight::NORMAL, false)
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
        heading_weights: [FontWeight::BOLD, FontWeight::SEMIBOLD],
    }
}

fn open(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(gpui_kit::init);
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))))),
        ..Default::default()
    };
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(Startup::ShowAll), theme(), cx))
            })
        })
        .expect("open window");
    cx.run_until_parked();
    (win, ed)
}

fn redraw(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.update(|cx| cx.refresh_windows());
    cx.run_until_parked();
}

/// Advances the test clock in 10 ms steps, letting timers run between steps.
fn advance(cx: &mut TestAppContext, ms: u64) {
    for _ in 0..ms / 10 {
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
    }
}

#[test]
fn off_is_always_solid() {
    for idle in [0, 499, 500, 777, 5000] {
        assert_eq!(caret_alpha(CaretBlink::Off, idle), 1.0);
    }
    assert!(!blink_active(CaretBlink::Off, true));
}

#[test]
fn blink_is_on_off_530_after_500_idle() {
    let a = |idle| caret_alpha(CaretBlink::Blink, idle);
    assert_eq!(IDLE_RESUME_MS, 500);
    assert_eq!(BLINK_HALF_MS, 530);
    assert_eq!(a(0), 1.0);
    assert_eq!(a(499), 1.0, "solid while typing");
    assert_eq!(a(500), 1.0);
    assert_eq!(a(500 + 529), 1.0);
    assert_eq!(a(500 + 530), 0.0);
    assert_eq!(a(500 + 1059), 0.0);
    assert_eq!(a(500 + 1060), 1.0);
}

#[test]
fn fades_are_continuous_and_bounded() {
    for mode in [CaretBlink::Smooth, CaretBlink::Phase] {
        assert_eq!(caret_alpha(mode, 100), 1.0, "{mode:?} solid while typing");
        assert!((caret_alpha(mode, 500) - 1.0).abs() < 1e-3, "{mode:?} starts solid");
        let mut prev = 1.0f32;
        let mut min = 1.0f32;
        for t in (0..1060).step_by(10) {
            let v = caret_alpha(mode, 500 + t);
            assert!((0.0..=1.0).contains(&v), "{mode:?} {t}: {v}");
            assert!((v - prev).abs() < 0.2, "{mode:?} jumps at {t}");
            prev = v;
            min = min.min(v);
        }
        assert!(min < 0.05, "{mode:?} fades out fully, min {min}");
        assert!(caret_alpha(mode, 500 + BLINK_HALF_MS as u64) < 0.05);
    }
    // phase has a different (smoother) curve than smooth
    assert_ne!(caret_alpha(CaretBlink::Smooth, 500 + 200), caret_alpha(CaretBlink::Phase, 500 + 200));
}

#[test]
fn expand_scales_width_and_keeps_alpha() {
    assert_eq!(caret_alpha(CaretBlink::Expand, 500 + 530), 1.0);
    assert_eq!(caret_width_scale(CaretBlink::Expand, 100), 1.0);
    assert!((caret_width_scale(CaretBlink::Expand, 500) - 1.0).abs() < 1e-3);
    let mid = caret_width_scale(CaretBlink::Expand, 500 + 530);
    assert!((0.0..0.1).contains(&mid), "{mid}");
    for m in [CaretBlink::Off, CaretBlink::Blink, CaretBlink::Smooth, CaretBlink::Phase] {
        assert_eq!(caret_width_scale(m, 500 + 530), 1.0);
    }
}

#[test]
fn blink_runs_only_with_a_mode_and_an_active_window() {
    assert!(blink_active(CaretBlink::Blink, true));
    assert!(!blink_active(CaretBlink::Blink, false));
    assert!(!blink_active(CaretBlink::Off, true));
}

#[test]
fn ease_out_curve() {
    assert_eq!(ease_out(0.0), 0.0);
    assert_eq!(ease_out(1.0), 1.0);
    assert_eq!(ease_out(-3.0), 0.0);
    assert_eq!(ease_out(7.0), 1.0);
    assert!(ease_out(0.5) > 0.5, "ease-out is front-loaded");
    let mut prev = 0.0;
    for i in 1..=20 {
        let v = ease_out(i as f32 / 20.0);
        assert!(v >= prev);
        prev = v;
    }
}

#[test]
fn glide_interpolates_from_old_to_new() {
    assert_eq!(SMOOTH_MS, 80);
    let (from, to) = ((10.0, 20.0), (110.0, 60.0));
    assert_eq!(glide_pos(from, to, 0), from);
    assert_eq!(glide_pos(from, to, SMOOTH_MS), to);
    assert_eq!(glide_pos(from, to, 500), to);
    let mid = glide_pos(from, to, SMOOTH_MS / 2);
    assert!(mid.0 > 60.0 && mid.0 < 110.0, "ease-out is past the middle: {mid:?}");
    assert!(mid.1 > 40.0 && mid.1 < 60.0);
}

#[test]
fn smooth_disabled_when_over_budget() {
    assert_eq!(FRAME_BUDGET_MS, 16.0);
    assert!(smooth_enabled(true, 3.0));
    assert!(smooth_enabled(true, 16.0));
    assert!(!smooth_enabled(true, 16.1));
    assert!(!smooth_enabled(false, 1.0));
}

#[gpui_kit::test]
fn blinks_on_the_test_clock_and_pauses_while_typing(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "hello\nworld\n");
    ed.update(cx, |e, cx| e.set_caret_blink(CaretBlink::Blink, cx));
    redraw(cx);
    let alpha = |cx: &mut TestAppContext| ed.read_with(cx, |e, _| e.caret_alpha());
    assert_eq!(alpha(cx), 1.0);
    advance(cx, 500 + 600);
    assert_eq!(alpha(cx), 0.0, "off phase after the idle wait");
    advance(cx, 530);
    assert_eq!(alpha(cx), 1.0, "on phase again");
    advance(cx, 530);
    assert_eq!(alpha(cx), 0.0);
    // an edit pauses the blink: solid, and stays solid until ~500 ms idle
    ed.update(cx, |e, cx| e.insert_at_point("x", cx));
    assert_eq!(alpha(cx), 1.0);
    advance(cx, 400);
    assert_eq!(alpha(cx), 1.0);
    ed.update(cx, |e, cx| e.set_point(0, cx));
    advance(cx, 400);
    assert_eq!(alpha(cx), 1.0, "a move pauses too");
    advance(cx, 100 + 600);
    assert_eq!(alpha(cx), 0.0, "resumed after the idle wait");
}

#[gpui_kit::test]
fn inactive_window_is_solid_hollow_and_stops_the_timer(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "hello\n");
    ed.update(cx, |e, cx| {
        e.set_caret_style(CaretStyle::Block, cx);
        e.set_caret_blink(CaretBlink::Blink, cx);
    });
    advance(cx, 500 + 600);
    assert_eq!(ed.read_with(cx, |e, _| e.caret_alpha()), 0.0);
    assert!(ed.read_with(cx, |e, _| e.blink_running()));
    ed.update(cx, |e, cx| e.set_window_active(false, cx));
    redraw(cx);
    assert_eq!(ed.read_with(cx, |e, _| e.caret_alpha()), 1.0);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_caret_shape()), Some(CaretStyle::Hollow));
    advance(cx, 2000);
    assert_eq!(ed.read_with(cx, |e, _| e.caret_alpha()), 1.0);
    assert!(!ed.read_with(cx, |e, _| e.blink_running()), "no timer while inactive");
    ed.update(cx, |e, cx| e.set_window_active(true, cx));
    assert!(ed.read_with(cx, |e, _| e.blink_running()));
    advance(cx, 500 + 600);
    assert_eq!(ed.read_with(cx, |e, _| e.caret_alpha()), 0.0);
}

#[gpui_kit::test]
fn blink_off_runs_no_timer(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "hello\n");
    assert!(!ed.read_with(cx, |e, _| e.blink_running()));
    ed.update(cx, |e, cx| e.set_caret_blink(CaretBlink::Smooth, cx));
    assert!(ed.read_with(cx, |e, _| e.blink_running()));
    ed.update(cx, |e, cx| e.set_caret_blink(CaretBlink::Off, cx));
    advance(cx, 50);
    assert!(!ed.read_with(cx, |e, _| e.blink_running()));
    assert_eq!(ed.read_with(cx, |e, _| e.caret_blink()), CaretBlink::Off);
}

#[gpui_kit::test]
fn ticks_repaint_without_rebuilding_rows(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "alpha\nbeta\ngamma\n");
    ed.update(cx, |e, cx| e.set_caret_blink(CaretBlink::Smooth, cx));
    redraw(cx);
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    let version = ed.read_with(cx, |e, cx| e.version(cx));
    let frames = ed.read_with(cx, |e, _| e.frame_count());
    advance(cx, 500 + 400);
    redraw(cx);
    assert!(ed.read_with(cx, |e, _| e.frame_count()) > frames, "ticks repaint");
    assert!(ed.read_with(cx, |e, _| e.caret_alpha()) < 1.0);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_rows()), rows, "drawn rows are unchanged by blinking");
    assert_eq!(ed.read_with(cx, |e, cx| e.version(cx)), version);
}

#[gpui_kit::test]
fn glide_moves_the_painted_caret_but_not_the_point(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "one\ntwo\nthree\nfour\n");
    ed.update(cx, |e, cx| {
        e.force_frame_ms(Some(1.0), cx);
        e.set_caret_smooth(true, cx);
    });
    redraw(cx);
    let start = ed.read_with(cx, |e, _| e.drawn_caret_origin()).expect("painted");
    ed.update(cx, |e, cx| e.set_point(14, cx));
    assert_eq!(ed.read_with(cx, |e, _| e.point()), 14, "point updates at once");
    redraw(cx);
    let target = ed.read_with(cx, |e, _| e.drawn_carets()[0].1.origin);
    assert_ne!(target, start);
    let first = ed.read_with(cx, |e, _| e.drawn_caret_origin()).unwrap();
    assert_eq!(first, start, "the glide starts at the old place");
    advance(cx, 40);
    redraw(cx);
    let mid = ed.read_with(cx, |e, _| e.drawn_caret_origin()).unwrap();
    assert!(f32::from(mid.y) > f32::from(start.y) && f32::from(mid.y) < f32::from(target.y), "{start:?} {mid:?} {target:?}");
    advance(cx, 100);
    redraw(cx);
    assert_eq!(ed.read_with(cx, |e, _| e.drawn_caret_origin()).unwrap(), target);
    assert!(!ed.read_with(cx, |e, _| e.blink_running()), "the glide timer stops when done");
}

#[gpui_kit::test]
fn no_glide_when_off_or_over_budget(cx: &mut TestAppContext) {
    let (_, ed) = open(cx, "one\ntwo\nthree\nfour\n");
    redraw(cx);
    ed.update(cx, |e, cx| e.set_point(14, cx));
    redraw(cx);
    let (shown, target) = ed.read_with(cx, |e, _| (e.drawn_caret_origin().unwrap(), e.drawn_carets()[0].1.origin));
    assert_eq!(shown, target, "smooth off: the caret jumps");
    ed.update(cx, |e, cx| {
        e.set_caret_smooth(true, cx);
        e.force_frame_ms(Some(40.0), cx);
    });
    redraw(cx);
    ed.update(cx, |e, cx| e.set_point(0, cx));
    redraw(cx);
    let (shown, target) = ed.read_with(cx, |e, _| (e.drawn_caret_origin().unwrap(), e.drawn_carets()[0].1.origin));
    assert_eq!(shown, target, "over budget: the caret jumps");
}
