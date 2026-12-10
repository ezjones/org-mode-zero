//! Plan 8, Task 5: checkbox tick, TODO change and finished list. Assertions are on text, the
//! effects the editor asked the hook for, the running count and the row-height model, never pixels.
use en_app::list_motion;
use en_app::motion::tokens::{self, BURST, SLOW};
use en_app::motion::{Motion, MotionSetting};
use en_editor::actions::{CycleLocal, ToggleCheckbox};
use en_editor::{EditorTheme, ListFxKind, MotionEvent, OrgEditor};
use gpui_kit::{point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Hsla, TestAppContext, WindowBounds, WindowOptions};
use org_core::{Defaults, Document, Stamp, Startup, TodoHow};
use org_view::{Face, InitialFold};
use std::path::PathBuf;
use std::time::Duration;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 24, weekday: 2, hour: 9, minute: 0 };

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

fn file() -> PathBuf {
    PathBuf::from("/tmp/emacsnext-list-motion/a.org")
}

struct Rig {
    win: AnyWindowHandle,
    ed: Entity<OrgEditor>,
}

fn open(cx: &mut TestAppContext, text: &str, setting: MotionSetting) -> Rig {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        en_editor::bind_keys(cx);
        Motion::install(cx, setting)
    });
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(400.))))),
        ..Default::default()
    };
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| {
                    let mut e = OrgEditor::new(doc, Some(file()), InitialFold::Startup(Startup::ShowAll), theme(), cx);
                    e.set_list_fx(Some(list_motion::hook()));
                    e
                })
            })
        })
        .expect("open window");
    cx.run_until_parked();
    let rig = Rig { win: win.into(), ed };
    let fh = rig.ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(rig.win, |_, w, cx| fh.focus(w, cx)).unwrap();
    cx.run_until_parked();
    rig
}

impl Rig {
    fn text(&self, cx: &mut TestAppContext) -> String {
        self.ed.read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn kinds(&self, cx: &mut TestAppContext) -> Vec<ListFxKind> {
        self.ed.read_with(cx, |e, _| e.list_fx_log().iter().map(|r| r.kind).collect())
    }
    fn tick(&self, cx: &mut TestAppContext, at: usize) {
        self.ed.update(cx, |e, cx| e.set_point(at, cx));
        let fh = self.ed.read_with(cx, |e, _| e.focus_handle().clone());
        cx.update_window(self.win, |_, w, cx| fh.dispatch_action(&ToggleCheckbox, w, cx)).unwrap();
        cx.run_until_parked();
    }
    /// The plan 4 TODO path: `set_todo`, the real events, one `apply_op`.
    fn todo(&self, cx: &mut TestAppContext, heading: usize, to: Option<&str>) {
        self.ed.update(cx, |e, cx| {
            let doc = e.document(cx).clone();
            let r = org_core::set_todo(&doc, heading, to, &TodoHow::To(to.map(str::to_string)), &NOW, None).expect("set_todo");
            let events = en_editor::todo_events(&doc, heading, to, &r.splices, file());
            assert!(e.apply_op(r, events, cx));
        });
        cx.run_until_parked();
    }
    fn emit(&self, cx: &mut TestAppContext, ev: MotionEvent) {
        self.ed.update(cx, |e, cx| {
            // An op that changes nothing visible, carrying `ev`: a zero-width splice at 0 is refused, so retype the first byte.
            let first = e.text(cx).chars().next().unwrap().to_string();
            let r = org_core::OpResult { splices: vec![org_core::Splice { from: 0, to: first.len(), insert: first }], caret: 0 };
            e.apply_op(r, vec![ev], cx);
        });
        cx.run_until_parked();
    }
}

fn frames(r: &Rig, cx: &mut TestAppContext) {
    for _ in 0..2 {
        cx.update_window(r.win, |_, w, cx| w.simulate_next_frame(cx)).unwrap();
        cx.run_until_parked();
    }
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

const LIST: &str = "- [ ] a\n- [ ] b\n";
const HEAD: &str = "* TODO task\n* TODO other\n";

#[gpui_kit::test]
fn checkbox_tick_starts_one_effect_and_text_is_immediate(cx: &mut TestAppContext) {
    let r = open(cx, LIST, MotionSetting::Full);
    r.tick(cx, 2);
    // The text is final, the effect only paints it.
    assert_eq!(r.text(cx), "- [X] a\n- [ ] b\n");
    assert_eq!(r.kinds(cx), vec![ListFxKind::Tick { checked: true }]);
    let req = r.ed.read_with(cx, |e, _| e.list_fx_log()[0]);
    assert_eq!((req.row, req.offset), (0, 2));
    assert!(running(cx) >= 1);
    // Unticking reverses; a stale offset starts nothing.
    r.tick(cx, 2);
    assert_eq!(r.kinds(cx), vec![ListFxKind::Tick { checked: false }]);
    r.emit(cx, MotionEvent::CheckboxToggled { file: file(), offset: 9_999, checked: true });
    assert!(r.kinds(cx).is_empty());
    cx.executor().advance_clock(Duration::from_millis(SLOW));
    frames(&r, cx);
    assert_eq!(running(cx), 0);
}

#[gpui_kit::test]
fn todo_effects_set_by_transition(cx: &mut TestAppContext) {
    let r = open(cx, "#+STARTUP: logdone\n#+TODO: TODO NEXT | DONE\n* TODO task\n* TODO other\n", MotionSetting::Full);
    r.todo(cx, 0, Some("DONE"));
    assert!(r.text(cx).contains("CLOSED: ["), "{}", r.text(cx));
    assert_eq!(
        r.kinds(cx),
        vec![ListFxKind::Press, ListFxKind::Crossfade, ListFxKind::Sweep { reverse: false }, ListFxKind::ClosedSlide { show: true }]
    );
    assert!(running(cx) >= 4);
    cx.executor().advance_clock(Duration::from_millis(2 * SLOW));
    frames(&r, cx);
    // done -> none: the sweep reverses and the CLOSED line slides out.
    r.todo(cx, 0, None);
    assert!(!r.text(cx).contains("CLOSED:"));
    assert_eq!(
        r.kinds(cx),
        vec![ListFxKind::Press, ListFxKind::Crossfade, ListFxKind::Sweep { reverse: true }, ListFxKind::ClosedSlide { show: false }]
    );
    cx.executor().advance_clock(Duration::from_millis(2 * SLOW));
    frames(&r, cx);
    // todo -> todo: a press and a crossfade, no sweep.
    r.todo(cx, 1, Some("NEXT"));
    assert_eq!(r.kinds(cx), vec![ListFxKind::Press, ListFxKind::Crossfade]);
}

#[gpui_kit::test]
fn repeated_todo_cycle_one_effect(cx: &mut TestAppContext) {
    let r = open(cx, HEAD, MotionSetting::Full);
    r.todo(cx, 0, Some("DONE"));
    let one = (r.kinds(cx).len(), running(cx));
    for to in [None, Some("DONE"), None, Some("DONE")] {
        r.todo(cx, 0, to);
    }
    // No clock advance: still one set for the heading, retargeted to the last state.
    assert_eq!((r.kinds(cx).len(), running(cx)), one);
    assert!(r.kinds(cx).contains(&ListFxKind::Sweep { reverse: false }));
}

#[gpui_kit::test]
fn todo_cycle_text_equals_with_motion_off(cx: &mut TestAppContext) {
    let mut out = Vec::new();
    for setting in [MotionSetting::Full, MotionSetting::Off] {
        let r = open(cx, "#+STARTUP: logdone\n* TODO task\n- [ ] a\n", setting);
        r.todo(cx, 0, Some("DONE"));
        let at = r.text(cx).find("[ ]").unwrap();
        r.tick(cx, at);
        r.todo(cx, 0, None);
        let end = r.text(cx);
        r.ed.update(cx, |e, cx| e.undo(cx));
        r.ed.update(cx, |e, cx| e.undo(cx));
        cx.run_until_parked();
        out.push((end, r.text(cx)));
        if setting == MotionSetting::Off {
            assert_eq!(running(cx), 0);
        }
    }
    assert_eq!(out[0], out[1]);
}

#[gpui_kit::test]
fn list_finished_burst_once_and_never_resizes_row(cx: &mut TestAppContext) {
    let r = open(cx, LIST, MotionSetting::Full);
    let fin = |from_user| MotionEvent::ListFinished { file: file(), offset: 0, from_user };
    r.emit(cx, fin(false));
    assert!(r.kinds(cx).is_empty(), "not from the user");
    assert_eq!(running(cx), 0);
    r.emit(cx, fin(true));
    r.emit(cx, fin(true));
    assert_eq!(r.kinds(cx), vec![ListFxKind::Burst], "a second event replaces the first");
    assert!(running(cx) >= 1);
    assert!(!ListFxKind::Burst.adds_height());
    cx.executor().advance_clock(Duration::from_millis(BURST + 50));
    frames(&r, cx);
    assert_eq!(running(cx), 0);
    // Reduced: no burst effect runs.
    let r = open(cx, LIST, MotionSetting::Reduced);
    r.emit(cx, fin(true));
    assert_eq!(running(cx), 0);
}

// Plan 8, Task 9: a realigned table flashes its changed rows.
#[gpui_kit::test]
fn table_realigned_flash(cx: &mut TestAppContext) {
    let text = format!("| a much longer value | x |\n{}", "| a | b |\n".repeat(40));
    let r = open(cx, &text, MotionSetting::Full);
    r.ed.update(cx, |e, cx| e.set_point(2, cx));
    let fh = r.ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(r.win, |_, w, cx| fh.dispatch_action(&CycleLocal, w, cx)).unwrap();
    cx.run_until_parked();
    // The aligned text is in the buffer at once.
    let aligned = r.text(cx);
    assert!(aligned.contains("\n| a                   | b |\n"), "{aligned}");
    let reqs = r.ed.read_with(cx, |e, _| e.list_fx_log());
    assert!(!reqs.is_empty() && reqs.iter().all(|q| matches!(q.kind, ListFxKind::Flash { .. })), "{reqs:?}");
    // Only drawn rows of the range: not the unchanged first row, nothing below the window.
    assert!(reqs.iter().all(|q| q.row >= 1 && q.row <= 21), "{reqs:?}");
    assert!(running(cx) >= 1 && running(cx) <= tokens::MAX_EFFECTS);
    cx.executor().advance_clock(Duration::from_millis(2 * SLOW));
    frames(&r, cx);
    assert_eq!(running(cx), 0);
    // A stale or backwards range starts nothing.
    for (first_row, last_row) in [(99_999, 99_999), (30, 0)] {
        r.emit(cx, MotionEvent::TableRealigned { file: file(), first_row, last_row });
        assert!(r.kinds(cx).is_empty(), "{first_row}..{last_row}: {:?}", r.kinds(cx));
        assert_eq!(running(cx), 0);
    }
}
