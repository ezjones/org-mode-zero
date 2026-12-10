//! Plan 8, Task 7: the capture panel's entrance, abort and filing. Assertions are on effect keys,
//! the running count, state and focus, never pixels.
use en_app::motion::tokens::{BADGE_IDLE, FAST, MID, TOSS};
use en_app::sidebar_rows::{fly_target, FlyTarget};
use en_app::motion::Motion;
use en_app::workspace::{Args, Workspace};
use en_editor::MotionEvent;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, motion: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), "* Heading A\n").unwrap(); // gate: allowed
    std::fs::write(root.path().join("tasks.org"), "* INBOX\n").unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    let fx = Fx { win, ws, root, _data: data };
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| {
        ws.update(cx, |w, cx| {
            w.set_preset(Preset::Emacs, cx);
            w.set_setting("motion", motion, window, cx).unwrap();
            w.open_file(Path::new("a.org"), window, cx);
        })
    })
    .unwrap();
    cx.run_until_parked();
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| ed.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn command(&self, cx: &mut TestAppContext, id: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
    fn open_capture(&self, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.win, "ctrl-c c");
        cx.run_until_parked();
    }
    /// Opens the default template (closed file `tasks.org`), types and files.
    fn file_one(&self, cx: &mut TestAppContext) {
        self.open_capture(cx);
        let ed = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
        ed.update(cx, |e, cx| {
            e.insert_at_point("buy milk", cx);
        });
        cx.run_until_parked();
        self.command(cx, "capture::finalize");
        assert!(self.ws.read_with(cx, |w, _| w.capture_editor().is_none()), "filed");
    }
    fn flight(&self, cx: &TestAppContext) -> Option<FlyTarget> {
        self.ws.read_with(cx, |w, _| w.capture_flight())
    }
    fn pulses(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, _| w.capture_pulses())
    }
    fn badges(&self, cx: &TestAppContext) -> Vec<(String, usize)> {
        self.ws.read_with(cx, |w, _| w.capture_badges())
    }
    fn keys(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, _| w.capture_motion_keys())
    }
    fn closing(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.capture_closing())
    }
    fn panel_focused(&self, cx: &mut TestAppContext) -> bool {
        let Some(ed) = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()) else { return false };
        cx.update_window(self.win, |_, window, cx| ed.read(cx).focus_handle().is_focused(window)).unwrap()
    }
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

fn ms(cx: &mut TestAppContext, n: u64) {
    cx.executor().advance_clock(Duration::from_millis(n));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn capture_opened_springs_in(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open_capture(cx);
    assert!(fx.panel_focused(cx), "the input has focus at once");
    assert_eq!(fx.keys(cx), ["capture-rise:1", "capture-fade:1", "capture-scrim:1"]);
    assert!(running(cx) >= 1);
}

#[gpui_kit::test]
fn capture_aborted_fades_out(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open_capture(cx);
    ms(cx, 2000);
    fx.command(cx, "capture::abort");
    assert!(fx.ws.read_with(cx, |w, _| w.capture_editor().is_none()), "closed in the same turn");
    assert!(fx.closing(cx), "still drawn, fading");
    assert_eq!(fx.keys(cx).last().map(String::as_str), Some("capture-out:1"), "a fade, no fly");
    assert!(running(cx) >= 1);
    ms(cx, FAST + 20);
    assert!(!fx.closing(cx), "gone after FAST");
    ms(cx, MID - FAST); // the "Capture cancelled" toast takes MID
    assert_eq!(running(cx), 0);

    // Reduced: fades only, no rise.
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("motion", "reduced", window, cx).unwrap())).unwrap();
    fx.open_capture(cx);
    let keys = fx.keys(cx);
    assert_eq!(keys[keys.len() - 2..], ["capture-fade:2", "capture-scrim:2"]);
    assert!(!keys.iter().any(|k| k == "capture-rise:2"), "{keys:?}");
}

#[gpui_kit::test]
fn capture_motion_off_closes_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, "off");
    fx.open_capture(cx);
    assert!(fx.panel_focused(cx));
    assert!(fx.keys(cx).is_empty());
    assert_eq!(running(cx), 0);
    fx.command(cx, "capture::abort");
    assert!(!fx.closing(cx));
    assert!(fx.keys(cx).is_empty());
    assert_eq!(running(cx), 0);

    fx.file_one(cx);
    assert_eq!(fx.flight(cx), None);
    assert!(fx.keys(cx).is_empty());
    assert!(fx.pulses(cx).is_empty());
    assert_eq!(running(cx), 0);
}

#[gpui_kit::test]
fn capture_filed_flies_to_target(cx: &mut TestAppContext) {
    // The preference order, without pixels.
    assert_eq!(fly_target(true, true, true, true), FlyTarget::Heading);
    assert_eq!(fly_target(true, true, true, false), FlyTarget::File);
    assert_eq!(fly_target(true, true, false, false), FlyTarget::Edge);
    assert_eq!(fly_target(true, false, true, true), FlyTarget::Fade, "sidebar hidden");
    assert_eq!(fly_target(false, true, true, true), FlyTarget::Fade, "outside the root or filtered");

    let fx = build(cx, "full");
    // What the disk holds at the moment the event arrives.
    let seen: Rc<RefCell<Option<String>>> = Default::default();
    let (log, target) = (seen.clone(), fx.root.path().join("tasks.org"));
    let _sub = cx.update(|cx| {
        cx.subscribe(&fx.ws, move |_, ev: &MotionEvent, _| {
            if matches!(ev, MotionEvent::CaptureFiled { .. }) {
                *log.borrow_mut() = std::fs::read_to_string(&target).ok();
            }
        })
    });
    fx.open_capture(cx);
    ms(cx, 2000);
    fx.command(cx, "capture::abort");
    ms(cx, 2000);
    fx.file_one(cx);
    assert!(seen.borrow().as_deref().is_some_and(|t| t.contains("buy milk")), "saved before the event");
    assert!(!fx.closing(cx), "the panel is gone at once");
    // The INBOX row is folded away, so the file's row is the target.
    assert_eq!(fx.flight(cx), Some(FlyTarget::File));
    assert_eq!(fx.keys(cx).last().map(String::as_str), Some("capture-fly:2"));
    assert!(running(cx) >= 1);
    assert!(fx.pulses(cx).is_empty() && fx.badges(cx).is_empty(), "nothing lands before the fly ends");
    ms(cx, TOSS + 10);
    assert_eq!(fx.flight(cx), None);
}

#[gpui_kit::test]
fn target_pulses_then_badge_counts(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let row = "file:tasks.org".to_string();
    fx.file_one(cx);
    ms(cx, TOSS + 10);
    assert_eq!(fx.pulses(cx), [row.clone()]);
    assert_eq!(fx.badges(cx), [(row.clone(), 1)]);
    let keys = fx.keys(cx);
    assert_eq!(keys[keys.len() - 2..], ["capture-pulse:file:tasks.org", "capture-badge:file:tasks.org"]);
    assert!(running(cx) >= 1);
    // The second filing lands within LAND of the first landing.
    fx.file_one(cx);
    ms(cx, TOSS + 10);
    assert_eq!(fx.pulses(cx), [row.clone()], "one pulse per row, retargeted");
    assert_eq!(fx.badges(cx), [(row, 2)]);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.capture_filed_count(Path::new("tasks.org"))), 2);
}

#[gpui_kit::test]
fn badge_fades_after_idle(cx: &mut TestAppContext) {
    assert_eq!(BADGE_IDLE, 6_000);
    let fx = build(cx, "full");
    fx.file_one(cx);
    ms(cx, BADGE_IDLE - 1_000);
    assert_eq!(fx.badges(cx).len(), 1);
    fx.file_one(cx);
    ms(cx, BADGE_IDLE - 1_000);
    assert_eq!(fx.badges(cx).len(), 1, "a new filing restarts the 6 s");
    ms(cx, 1_010);
    assert!(fx.keys(cx).iter().any(|k| k == "capture-badge-out:file:tasks.org"));
    ms(cx, FAST + 20);
    assert!(fx.badges(cx).is_empty());
    assert_eq!(running(cx), 0, "nothing repeats");
}

#[gpui_kit::test]
fn event_for_closed_file_ignored(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open_capture(cx);
    ms(cx, 2000);
    let file = PathBuf::from("/nowhere/at/all.org");
    fx.ws.update(cx, |_, cx| cx.emit(MotionEvent::CaptureFiled { file, heading_offset: Some(99) }));
    cx.run_until_parked();
    assert_eq!(fx.flight(cx), Some(FlyTarget::Fade));
    assert_eq!(fx.keys(cx).last().map(String::as_str), Some("capture-fade-out:1"));
    ms(cx, FAST + 20);
    assert_eq!(fx.flight(cx), None);
    assert!(fx.pulses(cx).is_empty() && fx.badges(cx).is_empty());
}

/// The panel's buttons do what its keys do, and the top bar's search field opens search.
#[gpui_kit::test]
fn capture_buttons_and_title_search_are_clickable(cx: &mut TestAppContext) {
    let fx = build(cx, "off");
    let click = |cx: &mut TestAppContext, selector: &'static str| {
        let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
        vcx.run_until_parked();
        let at = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        vcx.simulate_click(at, gpui_kit::Modifiers::none());
        vcx.run_until_parked();
    };
    fx.open_capture(cx);
    click(cx, "capture-cancel");
    assert!(fx.ws.read_with(cx, |w, _| w.capture_editor().is_none()), "Cancel aborts");
    fx.open_capture(cx);
    let ed = fx.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
    ed.update(cx, |e, cx| {
        e.insert_at_point("buy milk", cx);
    });
    cx.run_until_parked();
    click(cx, "capture-file");
    assert!(fx.ws.read_with(cx, |w, _| w.capture_editor().is_none()), "File it files");
    assert!(std::fs::read_to_string(fx.root.path().join("tasks.org")).unwrap().contains("buy milk"));
    assert!(fx.ws.read_with(cx, |w, _| w.search_overlay().is_none()));
    click(cx, "title-search");
    assert!(fx.ws.read_with(cx, |w, _| w.search_overlay().is_some()), "the title's search field opens search");
}
