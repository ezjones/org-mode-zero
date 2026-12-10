use en_app::minibuffer::{MbRow, PREVIEW_MS};
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
use std::time::Duration;

const DOC: &str = "* A\n** A1\nbody\n** A2\nmore\n";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, open: bool, settings: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), DOC);
    put(&data.path().join("settings.json"), settings);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, _root: root, data };
    cx.run_until_parked();
    if open {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
        cx.run_until_parked();
        fx.focus_editor(cx);
    } else {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.focus_workspace(window, cx))).unwrap();
        cx.run_until_parked();
    }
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
    fn type_(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.win, text);
        self.park(cx);
    }
    fn park(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }
    fn rows(&self, cx: &TestAppContext) -> Vec<MbRow> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
    }
    fn cands(&self, cx: &TestAppContext) -> Vec<(String, Option<String>)> {
        self.rows(cx)
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, annotation, .. } => Some((text, annotation)),
                MbRow::Header(_) => None,
            })
            .collect()
    }
    fn prompt(&self, cx: &TestAppContext) -> String {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.prompt_line())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn saved(&self) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(self.data.path().join("settings.json")).unwrap()).unwrap()
    }
    fn theme(&self, cx: &TestAppContext) -> &'static str {
        self.ws.read_with(cx, |w, _| w.theme_id())
    }
    fn narrowed(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, cx| w.narrowed_to(cx).is_some())
    }
}

#[gpui_kit::test]
fn mx_lists_registry_with_keys(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.keys(cx, "alt-x");
    assert!(fx.prompt(cx).ends_with("M-x "), "{}", fx.prompt(cx));
    fx.type_(cx, "narrow-to-subtree");
    let c = fx.cands(cx);
    let ann = c.iter().find(|c| c.0 == "narrow-to-subtree").and_then(|c| c.1.clone()).expect("narrow-to-subtree listed");
    assert!(ann.starts_with("C-x n s  "), "{ann:?}");
    fx.keys(cx, "ctrl-g");
    fx.keys(cx, "alt-x");
    fx.type_(cx, "previous-line");
    assert!(fx.cands(cx).iter().all(|c| c.0 != "previous-line"), "motion commands are not in M-x");
    fx.keys(cx, "ctrl-g");

    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
    cx.run_until_parked();
    fx.keys(cx, "ctrl-shift-p");
    fx.type_(cx, "narrow-to-subtree");
    let ann = fx.cands(cx).into_iter().find(|c| c.0 == "narrow-to-subtree").and_then(|c| c.1).expect("listed");
    assert!(ann.starts_with("Ctrl+Shift+N  "), "{ann:?}");
    fx.keys(cx, "escape");

    // No tab open: `close-tab` (HasTab) is absent.
    let fx2 = build(cx, false, "{}");
    fx2.keys(cx, "alt-x");
    fx2.type_(cx, "close-tab");
    assert!(fx2.cands(cx).iter().all(|c| c.0 != "close-tab"), "{:?}", fx2.cands(cx));
}

#[gpui_kit::test]
fn mx_runs_the_command(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.set_point(cx, DOC.find("** A1").unwrap());
    fx.keys(cx, "alt-x");
    fx.type_(cx, "narrow sub");
    fx.keys(cx, "enter");
    cx.run_until_parked();
    assert!(fx.narrowed(cx), "narrowed");
    let recent = fx.ws.read_with(cx, |w, _| w.histories().get("M-x").map(|h| h.recent.clone())).unwrap();
    assert_eq!(recent[0], "narrow-to-subtree");
    fx.keys(cx, "alt-x");
    // Reverse layout: the best match is the last row.
    assert_eq!(fx.cands(cx).last().unwrap().0, "narrow-to-subtree");
}

#[gpui_kit::test]
fn escape_x_opens_mx(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.keys(cx, "escape x");
    assert!(fx.prompt(cx).ends_with("M-x "), "{}", fx.prompt(cx));
}

#[gpui_kit::test]
fn describe_command_echoes(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.keys(cx, "ctrl-h x");
    fx.type_(cx, "widen");
    fx.keys(cx, "enter");
    let desc = en_ext::command_by_name("widen").unwrap().description;
    assert_eq!(fx.echo(cx).as_deref(), Some(format!("widen (C-x n w): {desc}").as_str()));
}

#[gpui_kit::test]
fn describe_key_reads_strokes(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.set_point(cx, DOC.find("** A1").unwrap());
    fx.keys(cx, "ctrl-h k");
    assert_eq!(fx.echo(cx).as_deref(), Some("Describe key: press a key\u{2026}"));
    fx.keys(cx, "ctrl-x n s");
    let e = fx.echo(cx).unwrap();
    assert!(e.starts_with("C-x n s runs narrow-to-subtree"), "{e}");
    assert!(!fx.narrowed(cx), "nothing was dispatched");
    fx.keys(cx, "ctrl-h k");
    fx.keys(cx, "ctrl-q");
    assert_eq!(fx.echo(cx).as_deref(), Some("C-q is undefined"));
    // Disarmed: the next key behaves normally.
    fx.keys(cx, "ctrl-x n s");
    assert!(fx.narrowed(cx));
}

#[gpui_kit::test]
fn customize_variable_sets(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.keys(cx, "alt-x");
    fx.type_(cx, "customize-variable");
    fx.keys(cx, "enter");
    assert!(fx.prompt(cx).ends_with("Customize variable: "), "{}", fx.prompt(cx));
    fx.type_(cx, "show_markup");
    let c = fx.cands(cx);
    assert_eq!(c[0].0, "show_markup");
    assert!(c[0].1.as_deref().unwrap().starts_with("Off  "), "{:?}", c[0].1);
    fx.keys(cx, "enter");
    assert!(fx.prompt(cx).ends_with("Show markup: "), "{}", fx.prompt(cx));
    // The input starts as the current value; select it and type over it.
    let mb = fx.ws.read_with(cx, |w, _| w.minibuffer().cloned()).unwrap();
    assert_eq!(mb.read_with(cx, |m, cx| m.input_text(cx)), "false");
    fx.keys(cx, "ctrl-a");
    fx.type_(cx, "tr");
    let c = fx.cands(cx);
    assert_eq!((c[0].0.as_str(), c[0].1.as_deref()), ("true", Some("On")));
    fx.keys(cx, "enter");
    assert!(fx.ws.read_with(cx, |w, _| w.show_markup()));
    assert_eq!(fx.saved()["show_markup"], true);
}

#[gpui_kit::test]
fn load_theme_previews_and_restores(cx: &mut TestAppContext) {
    let fx = build(cx, true, r#"{"theme":"doom-one"}"#);
    fx.keys(cx, "alt-x");
    fx.type_(cx, "load-theme");
    fx.keys(cx, "enter");
    assert!(fx.prompt(cx).ends_with("Load custom theme: "), "{}", fx.prompt(cx));
    fx.type_(cx, "nord");
    cx.executor().advance_clock(Duration::from_millis(PREVIEW_MS + 10));
    cx.run_until_parked();
    assert_eq!(fx.theme(cx), "doom-nord");
    assert_eq!(fx.saved()["theme"], "doom-one");
    fx.keys(cx, "ctrl-g");
    assert_eq!(fx.theme(cx), "doom-one");

    fx.keys(cx, "alt-x");
    fx.type_(cx, "load-theme");
    fx.keys(cx, "enter");
    fx.type_(cx, "gruvbox");
    fx.keys(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fx.theme(cx), "doom-gruvbox");
    assert_eq!(fx.saved()["theme"], "doom-gruvbox");
}

const CONSULT: &str = "* A\n** A1\nbody roof\n* B\nroof two\n";

fn build_consult(cx: &mut TestAppContext, settings: &str) -> Fx {
    let fx = build(cx, false, settings);
    let (win, ws) = (fx.win, fx.ws.clone());
    put(&fx._root.path().join("a.org"), CONSULT);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx.focus_editor(cx);
    fx
}

impl Fx {
    fn point(&self, cx: &TestAppContext) -> usize {
        self.ws.read_with(cx, |w, cx| w.editor().unwrap().read(cx).point())
    }
    fn marks(&self, cx: &TestAppContext) -> Vec<std::ops::Range<usize>> {
        self.ws.read_with(cx, |w, cx| w.editor().unwrap().read(cx).marks().to_vec())
    }
    fn drawn(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.editor().unwrap().read(cx).drawn_rows().into_iter().map(|r| r.text).collect())
    }
    fn selected(&self, cx: &TestAppContext) -> Option<String> {
        self.rows(cx).into_iter().find_map(|r| match r {
            MbRow::Cand { text, selected: true, .. } => Some(text),
            _ => None,
        })
    }
}

#[gpui_kit::test]
fn consult_line_starts_at_point(cx: &mut TestAppContext) {
    let fx = build_consult(cx, "{}");
    fx.set_point(cx, CONSULT.find("* B").unwrap());
    fx.keys(cx, "alt-g l");
    assert!(fx.prompt(cx).ends_with("Go to line: "), "{}", fx.prompt(cx));
    assert_eq!(fx.selected(cx).as_deref(), Some("* B"));
    fx.keys(cx, "ctrl-g");
    let fx = build_consult(cx, r#"{"preset":"windows"}"#);
    fx.keys(cx, "ctrl-shift-p");
    fx.type_(cx, "consult-line");
    fx.keys(cx, "enter");
    assert!(fx.prompt(cx).ends_with("Go to line: "), "{}", fx.prompt(cx));
}

#[gpui_kit::test]
fn consult_line_previews_and_restores(cx: &mut TestAppContext) {
    let fx = build_consult(cx, "{}");
    let b = CONSULT.find("* B").unwrap();
    fx.set_point(cx, b);
    fx.keys(cx, "alt-g l");
    fx.type_(cx, "roof");
    cx.executor().advance_clock(Duration::from_millis(PREVIEW_MS + 10));
    cx.run_until_parked();
    let body = CONSULT.find("body roof").unwrap();
    assert_eq!(fx.point(cx), body);
    assert!(fx.drawn(cx).contains(&"body roof".to_string()), "{:?}", fx.drawn(cx));
    let marks = fx.marks(cx);
    assert_eq!(marks.len(), 1);
    assert_eq!(&CONSULT[marks[0].clone()], "roof");
    fx.keys(cx, "ctrl-g");
    assert_eq!(fx.point(cx), b);
    assert!(!fx.drawn(cx).contains(&"body roof".to_string()), "{:?}", fx.drawn(cx));
    assert!(fx.marks(cx).is_empty());
}

#[gpui_kit::test]
fn consult_line_accept_keeps_place(cx: &mut TestAppContext) {
    let fx = build_consult(cx, "{}");
    let b = CONSULT.find("* B").unwrap();
    fx.set_point(cx, b);
    fx.keys(cx, "alt-g l");
    fx.type_(cx, "two");
    fx.keys(cx, "enter");
    assert_eq!(fx.point(cx), CONSULT.find("roof two").unwrap());
    assert!(fx.marks(cx).is_empty());
    fx.keys(cx, "alt-[");
    assert_eq!(fx.point(cx), b);
}

#[gpui_kit::test]
fn consult_outline_lists_headings(cx: &mut TestAppContext) {
    let fx = build_consult(cx, r#"{"minibuffer_reverse":false}"#);
    fx.keys(cx, "alt-g o");
    assert!(fx.prompt(cx).ends_with("Go to heading: "), "{}", fx.prompt(cx));
    let texts: Vec<String> = fx.cands(cx).into_iter().map(|c| c.0).collect();
    assert_eq!(texts, ["* A", "** A/A1", "* B"]);
    fx.type_(cx, "a1");
    fx.keys(cx, "enter");
    assert_eq!(fx.point(cx), CONSULT.find("** A1").unwrap());
}

#[gpui_kit::test]
fn no_file_message(cx: &mut TestAppContext) {
    let fx = build(cx, false, "{}");
    let (win, ws) = (fx.win, fx.ws.clone());
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("mb::consult_line", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    assert_eq!(fx.echo(cx).as_deref(), Some("No file"));
    fx.keys(cx, "alt-g l");
    assert_eq!(fx.echo(cx).as_deref(), Some("No file"));
}

#[gpui_kit::test]
fn customize_variable_lists_cursor_settings(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.keys(cx, "alt-x");
    fx.type_(cx, "customize-variable");
    fx.keys(cx, "enter");
    fx.type_(cx, "cursor_style");
    let c = fx.cands(cx);
    assert_eq!(c[0].0, "cursor_style");
    assert!(c[0].1.as_deref().unwrap().starts_with("Bar  "), "{:?}", c[0].1);
    fx.keys(cx, "enter");
    let mb = fx.ws.read_with(cx, |w, _| w.minibuffer().cloned()).unwrap();
    assert_eq!(mb.read_with(cx, |m, cx| m.input_text(cx)), "bar");
    fx.keys(cx, "ctrl-a");
    fx.type_(cx, "und");
    let c = fx.cands(cx);
    assert_eq!(c[0].0, "underline");
    fx.keys(cx, "enter");
    assert_eq!(fx.saved()["cursor_style"], "underline");
}

#[gpui_kit::test]
fn blink_and_smooth_reach_new_and_open_editors(cx: &mut TestAppContext) {
    let fx = build(cx, true, r#"{"cursor_blink":"smooth","cursor_smooth":true}"#);
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    assert_eq!(ed.read_with(cx, |e, _| (e.caret_blink(), e.caret_smooth())), (en_editor::CaretBlink::Smooth, true));
    fx.keys(cx, "alt-x");
    fx.type_(cx, "customize-variable");
    fx.keys(cx, "enter");
    fx.type_(cx, "cursor_blink");
    fx.keys(cx, "enter");
    fx.keys(cx, "ctrl-a");
    fx.type_(cx, "phase");
    fx.keys(cx, "enter");
    assert_eq!(fx.saved()["cursor_blink"], "phase");
    assert_eq!(ed.read_with(cx, |e, _| e.caret_blink()), en_editor::CaretBlink::Phase);
    fx.keys(cx, "alt-x");
    fx.type_(cx, "customize-variable");
    fx.keys(cx, "enter");
    fx.type_(cx, "cursor_smooth");
    fx.keys(cx, "enter");
    fx.keys(cx, "ctrl-a");
    fx.type_(cx, "false");
    fx.keys(cx, "enter");
    assert_eq!(fx.saved()["cursor_smooth"], false);
    assert!(!ed.read_with(cx, |e, _| e.caret_smooth()));
}

#[gpui_kit::test]
fn customize_variable_sets_tab_fold(cx: &mut TestAppContext) {
    let fx = build(cx, true, "{}");
    fx.keys(cx, "alt-x");
    fx.type_(cx, "customize-variable");
    fx.keys(cx, "enter");
    fx.type_(cx, "tab_fold");
    let c = fx.cands(cx);
    assert_eq!(c[0].0, "tab_fold");
    assert!(c[0].1.as_deref().unwrap().starts_with("Toggle one level  "), "{:?}", c[0].1);
    fx.keys(cx, "enter");
    let mb = fx.ws.read_with(cx, |w, _| w.minibuffer().cloned()).unwrap();
    assert_eq!(mb.read_with(cx, |m, cx| m.input_text(cx)), "toggle");
    fx.keys(cx, "ctrl-a");
    fx.type_(cx, "org");
    fx.keys(cx, "enter");
    assert_eq!(fx.saved()["tab_fold"], "org");
}
