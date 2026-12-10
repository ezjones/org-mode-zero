//! A ctrl+letter chord must never leave its letter in the file (issue #114): on Windows the last stroke of
//! `C-c C-t` reached the editor's text input as well as the binding.
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, EntityInputHandler as _, TestAppContext};
use std::path::Path;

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
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn text(&self, cx: &TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    /// What the platform does after a keydown: hands the character to the focused input handler.
    fn char_msg(&self, cx: &mut TestAppContext, s: &str) {
        let ed = self.ed(cx);
        cx.update_window(self.win, |_, w, cx| ed.update(cx, |e, cx| e.replace_text_in_range(None, s, w, cx))).unwrap();
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn ctrl_c_ctrl_t_leaves_no_t(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    cx.simulate_keystrokes(fx.win, "ctrl-c ctrl-t");
    cx.run_until_parked();
    let after_chord = fx.text(cx);
    assert!(after_chord.starts_with("* DONE First task"), "{after_chord:?}");
    fx.char_msg(cx, "t");
    assert_eq!(fx.text(cx), after_chord);
}

#[gpui_kit::test]
fn every_ctrl_letter_chord_drops_its_char(cx: &mut TestAppContext) {
    for preset in [Preset::Emacs, Preset::Windows, Preset::MacOs] {
        for b in en_ext::bindings(preset) {
            if b.command == "app::quit" || b.command.starts_with("zed::") || !matches!(b.context, "OrgEditor" | "Workspace") {
                continue;
            }
            let Some(last) = b.keys.split(' ').next_back() else { continue };
            let Some(letter) = last.strip_prefix("ctrl-").filter(|l| l.chars().count() == 1 && l.chars().all(|c| c.is_ascii_alphabetic())) else {
                continue;
            };
            let fx = build(cx, preset);
            cx.simulate_keystrokes(fx.win, b.keys);
            cx.run_until_parked();
            if fx.ws.read_with(cx, |w, _| w.editor().is_none()) {
                continue; // the chord closed the tab: nothing left to type into
            }
            let before = fx.text(cx);
            fx.char_msg(cx, letter);
            assert_eq!(fx.text(cx), before, "{preset:?} {} left {letter:?}", b.keys);
        }
    }
}

#[gpui_kit::test]
fn plain_typing_and_altgr_still_insert(cx: &mut TestAppContext) {
    let fx = build(cx, Preset::Emacs);
    cx.simulate_keystrokes(fx.win, "ctrl-c ctrl-t");
    cx.simulate_keystrokes(fx.win, "ctrl-alt-q");
    fx.char_msg(cx, "@");
    assert!(fx.text(cx).starts_with("@* DONE"), "{:?}", fx.text(cx));
    cx.simulate_keystrokes(fx.win, "x");
    assert!(fx.text(cx).starts_with("@x* DONE"), "{:?}", fx.text(cx));
    cx.simulate_keystrokes(fx.win, "ctrl-b");
    cx.simulate_keystrokes(fx.win, "b");
    assert!(fx.text(cx).contains('b'));
}
