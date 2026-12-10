use en_app::find_bar::FindBar;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

/// The STARTUP line keeps every body drawn, so a backward search can start at the end.
const TEXT: &str = "* A\nroof one\nroof two\nroof three\n#+STARTUP: showall\n";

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

fn build(cx: &mut TestAppContext) -> Fx {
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
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx.focus_editor(cx);
    fx
}

impl Fx {
    fn focus_editor(&self, cx: &mut TestAppContext) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn point(&self, cx: &mut TestAppContext) -> usize {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap().read_with(cx, |e, _| e.point())
    }
    fn doc(&self, cx: &mut TestAppContext) -> (String, u64) {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap().read_with(cx, |e, cx| (e.text(cx).to_string(), e.version(cx)))
    }
    fn bar(&self, cx: &mut TestAppContext) -> Option<Entity<FindBar>> {
        self.ws.read_with(cx, |w, _| w.find_bar().cloned())
    }
    fn label(&self, cx: &mut TestAppContext) -> String {
        self.bar(cx).expect("find bar open").read_with(cx, |b, _| b.label())
    }
    fn count(&self, cx: &mut TestAppContext) -> String {
        self.bar(cx).expect("find bar open").read_with(cx, |b, _| b.count_text())
    }
    fn windows(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn ctrl_s_finds_incrementally(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s");
    assert!(fx.bar(cx).is_some());
    assert_eq!(fx.point(cx), 0);
    fx.keys(cx, "r");
    assert_eq!(fx.point(cx), 5);
    fx.keys(cx, "o");
    assert_eq!(fx.point(cx), 6);
    fx.keys(cx, "o");
    assert_eq!(fx.point(cx), 7);
    assert_eq!(fx.count(cx), "1/3");
    assert_eq!(fx.label(cx), "I-search: ");
}

#[gpui_kit::test]
fn ctrl_s_again_steps_and_wraps(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s r o o f ctrl-s");
    assert_eq!((fx.point(cx), fx.count(cx)), (17, "2/3".to_string()));
    fx.keys(cx, "ctrl-s");
    assert_eq!((fx.point(cx), fx.count(cx)), (26, "3/3".to_string()));
    fx.keys(cx, "ctrl-s");
    assert!(fx.label(cx).starts_with("Failing I-search"));
    assert_eq!(fx.point(cx), 26);
    fx.keys(cx, "ctrl-s");
    assert!(fx.label(cx).starts_with("Wrapped I-search"));
    assert_eq!((fx.point(cx), fx.count(cx)), (8, "1/3".to_string()));
}

#[gpui_kit::test]
fn empty_ctrl_s_repeats_last(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s r o o f enter");
    assert!(fx.bar(cx).is_none());
    assert_eq!(fx.point(cx), 8);
    fx.keys(cx, "ctrl-s ctrl-s");
    assert_eq!(fx.count(cx), "2/3");
    assert_eq!(fx.point(cx), 17);
}

#[gpui_kit::test]
fn ctrl_g_restores_point_and_folds(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s r o o f");
    assert_eq!(fx.point(cx), 8);
    fx.keys(cx, "ctrl-g");
    assert!(fx.bar(cx).is_none());
    assert_eq!(fx.point(cx), 0);
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    let focused = cx.update_window(fx.win, |_, window, cx| ed.read(cx).focus_handle().is_focused(window)).unwrap();
    assert!(focused, "focus goes back to the editor");
}

#[gpui_kit::test]
fn enter_accepts(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s r o o f enter");
    assert!(fx.bar(cx).is_none());
    assert_eq!(fx.point(cx), 8);
    assert_eq!(fx.doc(cx).0, TEXT);
}

#[gpui_kit::test]
fn ctrl_r_backward(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    ed.update(cx, |e, cx| e.set_point(TEXT.len(), cx));
    fx.keys(cx, "ctrl-r");
    assert_eq!(fx.label(cx), "I-search backward: ");
    fx.keys(cx, "r o o f");
    assert_eq!(fx.point(cx), 22);
    assert_eq!(fx.count(cx), "3/3");
}

#[gpui_kit::test]
fn windows_ctrl_f_enter_f3_shift_f3(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.windows(cx);
    fx.focus_editor(cx);
    fx.keys(cx, "ctrl-f r o o f");
    assert!(fx.bar(cx).is_some());
    assert_eq!(fx.count(cx), "1/3");
    fx.keys(cx, "enter");
    assert_eq!(fx.count(cx), "2/3");
    fx.keys(cx, "f3");
    assert_eq!(fx.count(cx), "3/3");
    fx.keys(cx, "shift-f3");
    assert_eq!(fx.count(cx), "2/3");
    fx.keys(cx, "shift-enter");
    assert_eq!(fx.count(cx), "1/3");
    assert_eq!(fx.point(cx), 4, "a backward step puts the point at the start of the match");
    fx.keys(cx, "escape");
    assert!(fx.bar(cx).is_none());
    assert_eq!(fx.point(cx), 4);
}

#[gpui_kit::test]
fn failing_prompt(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s z z z");
    assert!(fx.label(cx).starts_with("Failing I-search"));
    assert_eq!(fx.point(cx), 0);
}

#[gpui_kit::test]
fn consult_line_via_mx_on_windows(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.windows(cx);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("mb::consult_line", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    let depth = fx.ws.read_with(cx, |w, _| w.minibuffer_depth());
    assert_eq!(depth, 1);
}

#[gpui_kit::test]
fn find_bar_keys_never_edit(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-s r");
    let before = fx.doc(cx);
    fx.keys(cx, "ctrl-w ctrl-k ctrl-y alt-d ctrl-o");
    assert_eq!(fx.doc(cx), before);
    assert!(fx.bar(cx).is_some());
}
