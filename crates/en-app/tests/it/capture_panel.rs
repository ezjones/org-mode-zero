//! Plan 7, Task 9b: the capture panel's picker, prompts and key dispatch.
use en_app::capture::CapturePhase;
use en_app::minibuffer::MbRow;
use en_app::workspace::{Args, Workspace};
use en_editor::MotionEvent;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const A: &str = "#+STARTUP: showall\n* Heading A\n- [ ] box\n* Other\n";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
    events: Rc<RefCell<Vec<MotionEvent>>>,
    _sub: gpui_kit::Subscription,
}

fn build(cx: &mut TestAppContext, settings: Option<&str>, preset: Preset) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A);
    if let Some(s) = settings {
        put(&data.path().join("settings.json"), s);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
        w.set_preset(preset, cx);
    });
    let events: Rc<RefCell<Vec<MotionEvent>>> = Default::default();
    let log = events.clone();
    let sub = cx.update(|cx| cx.subscribe(&ws, move |_, ev: &MotionEvent, _| log.borrow_mut().push(ev.clone())));
    let fx = Fx { win, ws, root, _data: data, events, _sub: sub };
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx.focus_tab(cx);
    fx
}

impl Fx {
    fn tab(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn focus_tab(&self, cx: &mut TestAppContext) {
        let ed = self.tab(cx);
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
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn command(&self, cx: &mut TestAppContext, id: &str) {
        let ws = self.ws.clone();
        let id = id.to_string();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(&id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
    fn phase(&self, cx: &TestAppContext) -> CapturePhase {
        self.ws.read_with(cx, |w, _| w.capture_phase())
    }
    fn panel_open(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.capture_editor().is_some())
    }
    fn panel_text(&self, cx: &TestAppContext) -> String {
        let p = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
        p.read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn header(&self, cx: &TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.capture_header())
    }
    fn template(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.capture_template_key())
    }
    fn stubs(&self, cx: &TestAppContext) -> (usize, usize) {
        self.ws.read_with(cx, |w, _| w.capture_stub_calls())
    }
    fn echo(&self, cx: &TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
    }
    fn prompt(&self, cx: &TestAppContext) -> Option<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned())?;
        Some(mb.read_with(cx, |m, _| m.prompt_line()))
    }
    fn cands(&self, cx: &TestAppContext) -> Vec<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, .. } => Some(text),
                MbRow::Header(_) => None,
            })
            .collect()
    }
    fn files(&self) -> Vec<String> {
        let mut v: Vec<_> =
            std::fs::read_dir(self.root.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
}

fn one_template(text: &str) -> String {
    format!(
        r#"{{"capture_default":"p","capture_templates":[{{"key":"p","name":"Probe","entry":"entry","target":{{"File":{{"file":"tasks.org"}}}},"text":{},"prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}}]}}"#,
        serde_json::to_string(text).unwrap()
    )
}

#[gpui_kit::test]
fn picker_when_default_empty(cx: &mut TestAppContext) {
    let fx = build(cx, Some(r#"{"capture_default":""}"#), Preset::Emacs);
    fx.keys(cx, "ctrl-c c");
    assert!(!fx.panel_open(cx), "the picker comes first");
    assert!(fx.prompt(cx).is_some(), "a minibuffer picker is open");
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "t Todo") && c.iter().any(|t| t == "d Daily"), "{c:?}");
    fx.type_(cx, "d Daily");
    fx.keys(cx, "enter");
    assert!(fx.panel_open(cx));
    assert_eq!(fx.template(cx).as_deref(), Some("d"));
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    // With the default set, M-x org-capture-select still asks.
    fx.command(cx, "capture::abort");
    let fx2 = build(cx, None, Preset::Emacs);
    fx2.command(cx, "app::capture_select");
    assert!(!fx2.panel_open(cx));
    assert!(fx2.cands(cx).iter().any(|t| t == "t Todo"));
    fx2.type_(cx, "t Todo");
    fx2.keys(cx, "enter");
    assert_eq!(fx2.template(cx).as_deref(), Some("t"));
}

#[gpui_kit::test]
fn prompts_in_minibuffer_first(cx: &mut TestAppContext) {
    let fx = build(cx, Some(&one_template("* %^{Who|me|you} %?\n")), Preset::Emacs);
    fx.keys(cx, "ctrl-c c");
    assert!(!fx.panel_open(cx), "no panel before the answers");
    assert!(fx.prompt(cx).expect("prompt").contains("Who"));
    fx.type_(cx, "you");
    fx.keys(cx, "enter");
    assert!(fx.panel_open(cx));
    assert_eq!(fx.panel_text(cx), "* you \n");
    assert!(fx.header(cx).contains("you"), "{}", fx.header(cx));
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    // Quit in the prompt: no panel, nothing written, CaptureAborted.
    fx.command(cx, "capture::abort");
    fx.events.borrow_mut().clear();
    let files = fx.files();
    fx.keys(cx, "ctrl-c c");
    assert!(fx.prompt(cx).is_some());
    fx.keys(cx, "ctrl-g");
    assert!(fx.prompt(cx).is_none());
    assert!(!fx.panel_open(cx));
    assert_eq!(fx.echo(cx), "Capture cancelled");
    assert_eq!(fx.files(), files);
    assert_eq!(*fx.events.borrow(), vec![MotionEvent::CaptureAborted]);
    assert!(matches!(fx.phase(cx), CapturePhase::Cancelled | CapturePhase::Closed));
    // A new capture can start afterwards.
    fx.keys(cx, "ctrl-c c");
    assert!(fx.prompt(cx).is_some());
}

#[gpui_kit::test]
fn save_in_panel_files_capture_not_tab(cx: &mut TestAppContext) {
    for (preset, save) in [(Preset::Emacs, "alt-s"), (Preset::Windows, "ctrl-s"), (Preset::MacOs, "cmd-s")] {
        let fx = build(cx, Some(r#"{"autosave":false}"#), preset);
        // Dirty the tab.
        fx.tab(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
        });
        fx.type_(cx, "X");
        assert!(fx.tab(cx).read_with(cx, |e, cx| e.is_dirty(cx)), "{preset:?}: tab dirty");
        let before = std::fs::read_to_string(fx.root.path().join("a.org")).unwrap();
        fx.command(cx, "app::capture");
        assert!(fx.panel_open(cx));
        fx.keys(cx, save);
        assert_eq!(fx.stubs(cx).0, 1, "{preset:?}: finalize ran");
        assert_eq!(std::fs::read_to_string(fx.root.path().join("a.org")).unwrap(), before, "{preset:?}: tab not saved");
        assert!(fx.tab(cx).read_with(cx, |e, cx| e.is_dirty(cx)), "{preset:?}: still dirty");
        // Back in the tab, the same key saves the tab.
        fx.command(cx, "capture::abort");
        fx.focus_tab(cx);
        fx.keys(cx, save);
        assert_ne!(std::fs::read_to_string(fx.root.path().join("a.org")).unwrap(), before, "{preset:?}: tab saved");
        assert_eq!(fx.stubs(cx).0, 1);
    }
}

#[gpui_kit::test]
fn role_arms_dispatch(cx: &mut TestAppContext) {
    let fx = build(cx, None, Preset::Emacs);
    // Normal editor: C-c C-c ticks the box; C-c C-w asks for a refile target.
    fx.tab(cx).update(cx, |e, cx| e.set_point(33, cx));
    fx.keys(cx, "ctrl-c ctrl-c");
    assert!(fx.tab(cx).read_with(cx, |e, cx| e.text(cx).contains("- [X] box")));
    assert_eq!(fx.stubs(cx), (0, 0));
    fx.tab(cx).update(cx, |e, cx| e.set_point(20, cx));
    fx.keys(cx, "ctrl-c ctrl-w");
    assert!(fx.prompt(cx).expect("refile picker").contains("Refile to"));
    fx.keys(cx, "ctrl-g");
    assert_eq!(fx.stubs(cx), (0, 0));
    // Capture editor: both arms run the capture commands.
    fx.command(cx, "app::capture");
    fx.keys(cx, "ctrl-c ctrl-c");
    assert_eq!(fx.stubs(cx), (1, 0));
    fx.keys(cx, "ctrl-c ctrl-w");
    assert_eq!(fx.stubs(cx), (1, 1));
    assert!(fx.panel_open(cx), "the stubs file nothing");
}

#[gpui_kit::test]
fn abort_keys(cx: &mut TestAppContext) {
    for (preset, key) in [(Preset::Emacs, "ctrl-c ctrl-k"), (Preset::Windows, "escape"), (Preset::MacOs, "escape")] {
        let fx = build(cx, None, preset);
        fx.command(cx, "app::capture");
        assert_eq!(fx.phase(cx), CapturePhase::Open);
        fx.keys(cx, key);
        assert!(!fx.panel_open(cx), "{preset:?}: {key} aborts");
        assert_eq!(fx.echo(cx), "Capture cancelled");
        assert_eq!(fx.events.borrow().last(), Some(&MotionEvent::CaptureAborted));
    }
    // Outside the panel, escape still leaves zen.
    let fx = build(cx, None, Preset::Windows);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.toggle_zen(window, cx))).unwrap();
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.zen()));
    fx.focus_tab(cx);
    fx.keys(cx, "escape");
    assert!(!fx.ws.read_with(cx, |w, _| w.zen()), "escape left zen");
}

#[gpui_kit::test]
fn template_text_never_evaluated(cx: &mut TestAppContext) {
    let fx = build(cx, Some(&one_template("* %(shell \"touch pwned\") %?\n")), Preset::Emacs);
    let files = fx.files();
    fx.keys(cx, "ctrl-c c");
    assert!(fx.header(cx).contains("Not supported: "), "{}", fx.header(cx));
    assert!(matches!(fx.phase(cx), CapturePhase::Refused(m) if m.starts_with("Not supported: ")));
    fx.keys(cx, "ctrl-c ctrl-c");
    assert_eq!(fx.stubs(cx).0, 0, "a refused template is never filed");
    assert_eq!(fx.files(), files, "nothing ran, nothing was written");
    assert!(!fx.root.path().join("pwned").exists());
    fx.keys(cx, "ctrl-c ctrl-k");
    assert!(!fx.panel_open(cx));
}
