use en_app::saving::AUTOSAVE_MS;
use en_app::settings_page::{fields, value_text, Section};
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Stamp;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 19, weekday: 3, hour: 14, minute: 3 };

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `settings` is the content of `settings.json`.
fn build(cx: &mut TestAppContext, text: &str, settings: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), text);
    put(&data.path().join("settings.json"), settings);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, root, _data: data };
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| NOW));
        w.set_preset(Preset::Emacs, cx);
    });
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ed(cx);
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
    fn type_(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.win, text);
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
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn set(&self, cx: &mut TestAppContext, key: &str, value: &str) -> Result<(), String> {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting(key, value, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    /// The keyword text of heading `i`.
    fn keyword(&self, cx: &mut TestAppContext, i: usize) -> Option<String> {
        self.ed(cx).read_with(cx, |e, cx| {
            let d = e.document(cx);
            d.outline.headlines[i].keyword.clone().map(|r| d.text[r].to_string())
        })
    }
    /// M-x `set-file-todo-keywords`, the input cleared, `value` typed, Enter.
    fn edit_line(&self, cx: &mut TestAppContext, value: &str) {
        self.keys(cx, "alt-x");
        self.type_(cx, "set-file-todo-keywords");
        self.keys(cx, "enter");
        assert!(self.ws.read_with(cx, |w, _| w.minibuffer().is_some()), "the prompt is open");
        let prompt = self.ws.read_with(cx, |w, cx| w.minibuffer().unwrap().read(cx).prompt_line());
        assert!(prompt.ends_with("File TODO keywords: "), "{prompt}");
        self.keys(cx, "ctrl-a ctrl-k");
        self.type_(cx, value);
        self.keys(cx, "enter");
    }
    fn input(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.minibuffer().unwrap().read(cx).input_text(cx))
    }
}

#[gpui_kit::test]
fn default_keywords_setting_applies(cx: &mut TestAppContext) {
    let fx = build(cx, "* NEXT x\n* TODO y\n", r#"{"theme":"doom-one","todo_keywords":"TODO NEXT | DONE"}"#);
    assert_eq!(fx.keyword(cx, 0).as_deref(), Some("NEXT"));
    assert_eq!(fx.keyword(cx, 1).as_deref(), Some("TODO"));
    let chips = fx.ws.read_with(cx, |w, _| w.chips().iter().map(|c| (c.keyword.clone(), c.count, c.done)).collect::<Vec<_>>());
    assert_eq!(chips, [("TODO".to_string(), 1, false), ("NEXT".to_string(), 1, false)]);
    let d = fx.ws.read_with(cx, |w, _| w.defaults());
    assert_eq!(d.todo.len(), 1);
    assert_eq!(d.todo[0].active, ["TODO", "NEXT"]);
    assert_eq!(d.todo[0].done, ["DONE"]);
}

#[gpui_kit::test]
fn defaults_change_keeps_dirty_buffer(cx: &mut TestAppContext) {
    let fx = build(cx, "* NEXT x\n* TODO y\n", r#"{"theme":"doom-one"}"#);
    assert_eq!(fx.keyword(cx, 0), None, "NEXT is not a keyword yet");
    let end = fx.text(cx).len();
    fx.set_point(cx, end);
    fx.ed(cx).update(cx, |e, cx| {
        e.insert_at_point("z", cx);
    });
    let typed = fx.text(cx);
    assert_eq!(typed, "* NEXT x\n* TODO y\nz");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    fx.set(cx, "todo_keywords", "TODO NEXT | DONE").unwrap();
    assert_eq!(fx.text(cx), typed, "the text did not change");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)), "still dirty");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)), "undo history kept");
    assert_eq!(fx.keyword(cx, 0).as_deref(), Some("NEXT"), "the new keyword parses");
    assert_eq!(std::fs::read(fx.root.path().join("a.org")).unwrap(), b"* NEXT x\n* TODO y\n");
    cx.executor().advance_clock(Duration::from_millis(AUTOSAVE_MS + 100));
    cx.run_until_parked();
    assert_eq!(std::fs::read(fx.root.path().join("a.org")).unwrap(), typed.as_bytes(), "autosave wrote the buffer");
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    // undo still works after the re-parse
    fx.ed(cx).update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.text(cx), "* NEXT x\n* TODO y\n");
}

#[gpui_kit::test]
fn log_settings_apply(cx: &mut TestAppContext) {
    let fx = build(cx, "* TODO x\nbody\n", r#"{"theme":"doom-one","todo_log_done":"time"}"#);
    fx.set_point(cx, 2);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "* DONE x\nCLOSED: [2026-11-19 Thu 14:03]\nbody\n");
    // changing the setting live reaches the open editor
    let fx = build(cx, "* TODO x\nbody\n", r#"{"theme":"doom-one"}"#);
    fx.set(cx, "todo_log_done", "time").unwrap();
    fx.set_point(cx, 2);
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.text(cx), "* DONE x\nCLOSED: [2026-11-19 Thu 14:03]\nbody\n");
    // into the drawer
    let fx = build(cx, "#+TODO: TODO | DONE(d!)\n* TODO x\n", r#"{"theme":"doom-one","todo_log_into_drawer":true}"#);
    fx.set_point(cx, 25);
    fx.keys(cx, "shift-right");
    let t = fx.text(cx);
    assert!(t.contains(":LOGBOOK:") && t.contains("- State \"DONE\""), "{t}");
    assert_eq!(fx.set(cx, "todo_log_done", "later"), Err("bad value for todo_log_done: later".to_string()));
}

#[gpui_kit::test]
fn edit_todo_line_inserts_and_reparses(cx: &mut TestAppContext) {
    let fx = build(cx, "* WAIT x\n* TODO y\n", r#"{"theme":"doom-one"}"#);
    assert_eq!(fx.keyword(cx, 0), None);
    fx.set_point(cx, 0);
    fx.keys(cx, "alt-x");
    fx.type_(cx, "set-file-todo-keywords");
    fx.keys(cx, "enter");
    assert_eq!(fx.input(cx), "TODO | DONE", "the initial value is the setting");
    fx.keys(cx, "ctrl-g");
    fx.edit_line(cx, "TODO WAIT | DONE");
    assert_eq!(fx.text(cx), "#+TODO: TODO WAIT | DONE\n* WAIT x\n* TODO y\n");
    assert_eq!(fx.keyword(cx, 0).as_deref(), Some("WAIT"), "the new keywords take effect at once");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    fx.keys(cx, "ctrl-/");
    assert_eq!(fx.text(cx), "* WAIT x\n* TODO y\n", "one undo step");
    assert_eq!(fx.keyword(cx, 0), None);
}

#[gpui_kit::test]
fn edit_todo_line_keeps_key_case(cx: &mut TestAppContext) {
    let fx = build(cx, "#+todo: A | B\n* A x\n", r#"{"theme":"doom-one"}"#);
    fx.keys(cx, "alt-x");
    fx.type_(cx, "set-file-todo-keywords");
    fx.keys(cx, "enter");
    assert_eq!(fx.input(cx), "A | B", "the initial value is the file's first TODO line");
    fx.keys(cx, "ctrl-g");
    fx.edit_line(cx, "C | D");
    assert_eq!(fx.text(cx), "#+todo: C | D\n* A x\n");
}

#[gpui_kit::test]
fn invalid_spec_message(cx: &mut TestAppContext) {
    let fx = build(cx, "* A x\n", r#"{"theme":"doom-one"}"#);
    let reason = org_core::parse_todo_spec("A | B | C", org_core::SeqKind::Sequence).unwrap_err();
    fx.edit_line(cx, "A | B | C");
    assert_eq!(fx.echo(cx), Some(format!("Invalid TODO keywords: {reason}")));
    assert_eq!(fx.text(cx), "* A x\n");
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    // the setting rejects a bad spec and keeps the old one
    let err = fx.set(cx, "todo_keywords", "A | B | C").unwrap_err();
    assert_eq!(err, format!("todo_keywords: {reason}"));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.settings().todo_keywords.clone()), "TODO | DONE");
    // a bad value in settings.json falls back and says so
    let fx = build(cx, "* TODO x\n", r#"{"theme":"doom-one","todo_keywords":"A | B | C"}"#);
    assert_eq!(fx.keyword(cx, 0).as_deref(), Some("TODO"));
    assert_eq!(fx.echo(cx), Some(format!("todo_keywords: {reason}")));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.defaults()), org_core::Defaults::default());
}

#[test]
fn settings_page_lists_todo_fields() {
    let f = fields();
    let get = |k: &str| f.iter().find(|x| x.key == k).unwrap_or_else(|| panic!("{k}"));
    assert_eq!(get("todo_keywords").label, "TODO keywords");
    assert_eq!(get("todo_log_done").label, "Log when done");
    assert_eq!(get("todo_log_into_drawer").label, "Log into drawer");
    for k in ["todo_keywords", "todo_log_done", "todo_log_into_drawer"] {
        assert_eq!(get(k).section, Section::Files, "{k}");
    }
    let s = en_app::settings::Settings::default();
    assert_eq!(s.todo_keywords, "TODO | DONE");
    assert_eq!(s.todo_log_done, "none");
    assert!(!s.todo_log_into_drawer);
    assert_eq!(value_text(&s, "todo_keywords").as_deref(), Some("TODO | DONE"));
    assert_eq!(value_text(&s, "todo_log_done").as_deref(), Some("None"));
    assert_eq!(value_text(&s, "todo_log_into_drawer").as_deref(), Some("Off"));
    // unknown keys still survive
    let v: en_app::settings::Settings = serde_json::from_str(r#"{"todo_keywords":"A | B","future":1}"#).unwrap();
    assert_eq!(v.todo_keywords, "A | B");
    assert_eq!(v.extra["future"], 1);
}


