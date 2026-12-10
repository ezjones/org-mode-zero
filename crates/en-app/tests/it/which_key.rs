//! Which-key hints after a prefix key (plan 5, task 11).
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
use std::time::Duration;

const TEXT: &str = "* TODO First task\n* WAITING Second task\n";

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

fn build(cx: &mut TestAppContext, preset: Preset) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), TEXT);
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
    fx.ws.update(cx, |w, cx| w.set_preset(preset, cx));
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
    fn text(&self, cx: &TestAppContext) -> String {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn delay(&self, cx: &TestAppContext) -> u64 {
        self.ws.read_with(cx, |w, _| w.settings().which_key_delay_ms as u64)
    }
    fn wait(&self, ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    fn panel(&self, cx: &TestAppContext) -> Option<Vec<(String, String)>> {
        self.ws.read_with(cx, |w, _| w.which_key().map(|h| h.iter().map(|x| (x.key.clone(), x.label.clone())).collect()))
    }
}

/// The probe (`prefix_survives_hint`: ctrl-c, wait 2 s, ctrl-t) showed GPUI drops a pending prefix after 1 s, so the
/// default delay is 800 ms and the chord must still complete once the hint shows.
#[gpui_kit::test]
fn prefix_hint_before_timeout(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    cx.simulate_keystrokes(fx.win, "ctrl-c");
    let d = fx.delay(cx);
    assert_eq!(d, 800);
    fx.wait(d, cx);
    assert!(fx.panel(cx).is_some(), "panel shows");
    cx.simulate_keystrokes(fx.win, "ctrl-t");
    cx.run_until_parked();
    assert!(fx.text(cx).starts_with("* DONE First task"), "{:?}", fx.text(cx));
}

#[gpui_kit::test]
fn hint_lists_next_keys(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    cx.simulate_keystrokes(fx.win, "ctrl-c");
    let d = fx.delay(cx);
    fx.wait(d, cx);
    let panel = fx.panel(cx).expect("panel shows");
    for want in [("C-t", "org-todo"), ("C-w", "org-refile"), ("C-o", "org-open-at-point")] {
        assert!(panel.contains(&(want.0.to_string(), want.1.to_string())), "{want:?} in {panel:?}");
    }
}

#[gpui_kit::test]
fn hint_waits_for_delay(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    cx.simulate_keystrokes(fx.win, "ctrl-c");
    let d = fx.delay(cx);
    fx.wait(d - 100, cx);
    assert!(fx.panel(cx).is_none());
    fx.wait(100, cx);
    assert!(fx.panel(cx).is_some());
}

#[gpui_kit::test]
fn hint_gone_after_chord_or_quit(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    let d = fx.delay(cx);
    cx.simulate_keystrokes(fx.win, "ctrl-c");
    fx.wait(d, cx);
    assert!(fx.panel(cx).is_some());
    cx.simulate_keystrokes(fx.win, "ctrl-t");
    cx.run_until_parked();
    assert!(fx.panel(cx).is_none());
    assert!(fx.text(cx).starts_with("* DONE First task"), "{:?}", fx.text(cx));
    let before = fx.text(cx);
    cx.simulate_keystrokes(fx.win, "ctrl-c");
    fx.wait(d, cx);
    assert!(fx.panel(cx).is_some());
    cx.simulate_keystrokes(fx.win, "ctrl-g");
    cx.run_until_parked();
    assert!(fx.panel(cx).is_none());
    assert_eq!(fx.text(cx), before);
}

#[gpui_kit::test]
fn hint_off_setting(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("which_key", "false", window, cx))).unwrap().unwrap();
    cx.simulate_keystrokes(fx.win, "ctrl-c");
    let d = fx.delay(cx);
    fx.wait(d, cx);
    assert!(fx.panel(cx).is_none());
}

#[gpui_kit::test]
fn windows_has_no_prefix_hints(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Windows);
    let d = fx.delay(cx);
    cx.simulate_keystrokes(fx.win, "ctrl-shift-n");
    fx.wait(d, cx);
    assert!(fx.panel(cx).is_none());
}
