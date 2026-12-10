use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Stamp;
use std::path::Path;
use std::rc::Rc;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 19, weekday: 3, hour: 14, minute: 3 };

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

fn build(cx: &mut TestAppContext, text: &str, preset: Preset) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), text);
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
    fx.ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| NOW));
        w.set_preset(preset, cx);
    });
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
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn text(&self, cx: &mut TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        self.ed(cx).update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }
}

const TEXT: &str = "#+TODO: TODO(t) DOING(d) | DONE(x)\n* x\n";

fn open_select(cx: &mut TestAppContext, text: &str, preset: Preset, keys: &str) -> Fx {
    let fx = build(cx, text, preset);
    fx.set_point(cx, text.find("\n* ").unwrap() + 1);
    fx.keys(cx, keys);
    fx
}

impl Fx {
    fn selecting(&self, cx: &mut TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.todo_select().is_some())
    }
}

#[gpui_kit::test]
fn fast_selection_picks_by_key(cx: &mut TestAppContext) {
    let fx = open_select(cx, TEXT, Preset::Emacs, "ctrl-c ctrl-t");
    assert!(fx.selecting(cx));
    assert_eq!(fx.text(cx), TEXT);
    let lines = fx.ws.read_with(cx, |w, cx| w.todo_select().unwrap().read(cx).lines());
    assert_eq!(lines, vec!["[t] TODO  [d] DOING", "[x] DONE", "[SPC] none"]);
    fx.keys(cx, "d");
    assert_eq!(fx.text(cx), "#+TODO: TODO(t) DOING(d) | DONE(x)\n* DOING x\n");
    assert!(!fx.selecting(cx));
}

#[gpui_kit::test]
fn fast_selection_space_clears(cx: &mut TestAppContext) {
    let text = "#+TODO: TODO(t) DOING(d) | DONE(x)\n* TODO x\n";
    let fx = open_select(cx, text, Preset::Emacs, "ctrl-c ctrl-t");
    assert!(fx.selecting(cx));
    fx.keys(cx, "space");
    assert_eq!(fx.text(cx), "#+TODO: TODO(t) DOING(d) | DONE(x)\n* x\n");
    assert!(!fx.selecting(cx));
}

#[gpui_kit::test]
fn fast_selection_escape_cancels(cx: &mut TestAppContext) {
    let fx = open_select(cx, TEXT, Preset::Emacs, "ctrl-c ctrl-t");
    assert!(fx.selecting(cx));
    fx.keys(cx, "z");
    assert!(fx.selecting(cx), "an unbound key does nothing");
    assert_eq!(fx.text(cx), TEXT);
    fx.keys(cx, "escape");
    assert!(!fx.selecting(cx));
    assert_eq!(fx.text(cx), TEXT);
}

const WAIT: &str = "#+TODO: TODO(t) WAIT(w@) | DONE(x)\n* x\n";

#[gpui_kit::test]
fn note_prompt_for_at_keyword(cx: &mut TestAppContext) {
    let fx = open_select(cx, WAIT, Preset::Emacs, "ctrl-c ctrl-t");
    fx.keys(cx, "w");
    assert_eq!(fx.text(cx), WAIT, "nothing changes before the note is given");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 1);
    fx.keys(cx, "c a l l space b a c k enter");
    let t = fx.text(cx);
    assert!(t.contains("* WAIT x\n"), "{t:?}");
    let at = t.find("[2026-11-19 Thu 14:03] \\\\\n").unwrap_or_else(|| panic!("{t:?}"));
    let next = t[at..].lines().nth(1).unwrap();
    assert_eq!(next.trim(), "call back");
    assert!(next.starts_with("  "), "{next:?}");
}

#[gpui_kit::test]
fn note_abort_skips_entry(cx: &mut TestAppContext) {
    let fx = open_select(cx, WAIT, Preset::Emacs, "ctrl-c ctrl-t");
    fx.keys(cx, "w");
    fx.keys(cx, "ctrl-g");
    assert_eq!(fx.text(cx), "#+TODO: TODO(t) WAIT(w@) | DONE(x)\n* WAIT x\n");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 0);
}

#[gpui_kit::test]
fn windows_ctrl_shift_t_opens_selection(cx: &mut TestAppContext) {
    let fx = open_select(cx, TEXT, Preset::Windows, "ctrl-shift-t");
    assert!(fx.selecting(cx));
    fx.keys(cx, "x");
    assert_eq!(fx.text(cx), "#+TODO: TODO(t) DOING(d) | DONE(x)\n* DONE x\n");
}
