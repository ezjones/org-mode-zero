use en_app::settings;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, Focusable as _, KeyBinding, KeyBindingContextPredicate, TestAppContext,
};
use std::path::Path;
use std::rc::Rc;

const DOC: &str = "* A\n** A1\nbody\n* B\n";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
}

/// A workspace with `a.org` open (SHOW ALL), the editor focused.
fn open(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), DOC.as_bytes());
    put(&data.path().join("settings.json"), br#"{"default_fold":"showall"}"#);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    cx.update_window(win, |_, window, cx| {
        ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    let fx = Fx { win, ws, _root: root, data };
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

    fn focus_filter(&self, cx: &mut TestAppContext) {
        let input = self.ws.read_with(cx, |w, _| w.filter_input().clone());
        cx.update_window(self.win, |_, window, cx| {
            let h = input.read(cx).focus_handle(cx);
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn run(&self, cx: &mut TestAppContext, id: &str) -> Result<(), String> {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap()
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }

    fn point(&self, cx: &TestAppContext) -> usize {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.read_with(cx, |e, _| e.point())
    }

    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }

    fn rows(&self, cx: &TestAppContext) -> usize {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.read_with(cx, |e, _| e.drawn_rows().len())
    }

    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }

    fn set_preset(&self, cx: &mut TestAppContext, p: Preset) {
        self.ws.update(cx, |w, cx| w.set_preset(p, cx));
        cx.run_until_parked();
    }

    fn filter_text(&self, cx: &TestAppContext) -> String {
        let input = self.ws.read_with(cx, |w, _| w.filter_input().clone());
        input.read_with(cx, |i, _| i.value().to_string())
    }
}

#[gpui_kit::test]
fn every_preset_row_loads(cx: &mut TestAppContext) {
    cx.update(|cx| {
        en_app::init(cx);
        for p in Preset::ALL {
            for b in en_ext::bindings(p) {
                let action = cx.build_action(b.command, None).unwrap_or_else(|e| panic!("{} ({}): {e}", b.command, p.id()));
                let pred = Rc::new(KeyBindingContextPredicate::parse(&format!("{} > {}", p.tag(), b.context)).unwrap());
                KeyBinding::load(b.keys, action, Some(pred), false, None, cx)
                    .unwrap_or_else(|e| panic!("{} {:?} ({}): {e}", b.command, b.keys, p.id()));
            }
        }
    });
}

#[gpui_kit::test]
fn new_contexts_bind(cx: &mut TestAppContext) {
    cx.update(|cx| {
        en_app::init(cx);
        let mut n = 0;
        for p in Preset::ALL {
            for b in en_ext::bindings(p).into_iter().filter(|b| b.context == "FindBar > Input" || b.context == "TodoSelect") {
                let action = cx.build_action(b.command, None).unwrap_or_else(|e| panic!("{} ({}): {e}", b.command, p.id()));
                let pred = Rc::new(KeyBindingContextPredicate::parse(&format!("{} > {}", p.tag(), b.context)).unwrap());
                KeyBinding::load(b.keys, action, Some(pred), false, None, cx)
                    .unwrap_or_else(|e| panic!("{} {:?} ({}): {e}", b.command, b.keys, p.id()));
                n += 1;
            }
        }
        assert!(n >= 15, "{n} rows");
    });
}

#[gpui_kit::test]
fn preset_switch_rebinds_live(cx: &mut TestAppContext) {
    let fx = open(cx);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.preset()), Preset::Emacs);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-n");
    assert!((4..10).contains(&fx.point(cx)), "emacs ctrl-n moves down: {}", fx.point(cx));

    fx.set_preset(cx, Preset::Windows);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-n");
    assert_eq!(fx.point(cx), 0, "windows ctrl-n does nothing");
    fx.keys(cx, "ctrl-p");
    assert!(fx.ws.read_with(cx, |w, _| w.search_overlay().is_some()), "windows ctrl-p opens the search overlay");
    fx.keys(cx, "escape");
    fx.focus_editor(cx);
    let before = fx.rows(cx);
    fx.keys(cx, "tab");
    assert!(fx.rows(cx) < before, "tab still folds");

    fx.focus_filter(cx);
    fx.keys(cx, "a b backspace");
    assert_eq!(fx.filter_text(cx), "a");

    fx.set_preset(cx, Preset::Emacs);
    fx.focus_editor(cx);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-n");
    assert!(fx.point(cx) > 0, "emacs ctrl-n moves again");

    let text = std::fs::read_to_string(fx.data.path().join("settings.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["preset"], "emacs");
}

#[gpui_kit::test]
fn unknown_preset_falls_back(cx: &mut TestAppContext) {
    let _ = cx;
    let data = tempfile::tempdir().unwrap();
    put(&data.path().join("settings.json"), br#"{"preset": "vim"}"#);
    let d = en_app::app_data::AppData::new(data.path().to_path_buf(), &[]).unwrap();
    let s = settings::load(&d);
    assert_eq!(s.preset, Preset::Emacs);
    assert!(settings::save(&d, &s).is_ok());
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data.path().join("settings.json")).unwrap()).unwrap();
    assert_eq!(v["preset"], "emacs");
}

#[gpui_kit::test]
fn run_command_reaches_editor(cx: &mut TestAppContext) {
    let fx = open(cx);
    fx.focus_filter(cx);
    fx.set_point(cx, DOC.find("** A1").unwrap());
    let r = fx.run(cx, "editor::narrow_subtree");
    cx.run_until_parked();
    assert_eq!(r, Ok(()));
    assert!(fx.ws.read_with(cx, |w, cx| w.narrowed_to(cx)).is_some());
    let r = fx.run(cx, "nope::x");
    assert!(r.is_err());
}

#[gpui_kit::test]
fn escape_x_runs_mx(cx: &mut TestAppContext) {
    let fx = open(cx);
    fx.keys(cx, "escape x");
    let prompt = fx.ws.read_with(cx, |w, _| w.minibuffer().cloned()).map(|m| m.read_with(cx, |m, _| m.prompt_line()));
    assert!(prompt.is_some_and(|p| p.ends_with("M-x ")), "escape x opens M-x");
    fx.keys(cx, "ctrl-g");
    fx.set_preset(cx, Preset::Windows);
    fx.ws.update(cx, |w, cx| w.message("x", cx));
    fx.keys(cx, "down"); // clears
    fx.keys(cx, "escape x");
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn escape_then_modified_key_is_normal(cx: &mut TestAppContext) {
    let fx = open(cx);
    fx.set_point(cx, 0);
    fx.keys(cx, "escape ctrl-n");
    assert!((4..10).contains(&fx.point(cx)));
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn message_clears_on_next_key(cx: &mut TestAppContext) {
    let fx = open(cx);
    fx.ws.update(cx, |w, cx| w.message("Saved settings", cx));
    cx.run_until_parked();
    assert_eq!(fx.echo(cx).as_deref(), Some("Saved settings"));
    fx.keys(cx, "down");
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn escape_in_filter_does_not_arm(cx: &mut TestAppContext) {
    let fx = open(cx);
    fx.focus_filter(cx);
    fx.keys(cx, "escape x");
    assert_eq!(fx.filter_text(cx), "x");
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn clear_filter_still_works(cx: &mut TestAppContext) {
    let fx = open(cx);
    fx.focus_filter(cx);
    fx.keys(cx, "a b");
    assert_eq!(fx.filter_text(cx), "ab");
    fx.keys(cx, "escape");
    assert_eq!(fx.filter_text(cx), "");
}

#[gpui_kit::test]
fn export_reader_zoom_rows_build_in_every_preset(cx: &mut TestAppContext) {
    cx.update(|cx| {
        en_app::init(cx);
        for p in Preset::ALL {
            let m = if p == Preset::MacOs { "cmd" } else { "ctrl" };
            for (key, command) in [("=", "preview::zoom_in"), ("+", "preview::zoom_in"), ("-", "preview::zoom_out"), ("0", "preview::zoom_width")] {
                let keys = format!("{m}-{key}");
                let rows = en_ext::bindings(p);
                let row = rows.iter().find(|b| b.context == en_ext::EXPORT_PREVIEW && b.keys == keys && b.command == command);
                let row = row.unwrap_or_else(|| panic!("{keys} {command} ({})", p.id()));
                let action = cx.build_action(row.command, None).unwrap();
                let pred = Rc::new(KeyBindingContextPredicate::parse(&format!("{} > {}", p.tag(), row.context)).unwrap());
                KeyBinding::load(row.keys, action, Some(pred), false, None, cx).unwrap_or_else(|e| panic!("{keys}: {e}"));
            }
        }
    });
}
