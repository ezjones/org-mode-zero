//! Plan 7, Task 9a: the capture panel's state, templates, role and motion events.
use en_app::capture::{default_templates, CapturePhase, TargetSpec};
use en_app::workspace::{Args, Workspace};
use en_editor::{MotionEvent, Role};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

/// STARTUP keeps the body drawn, so a selection can sit in it.
const A: &str = "#+STARTUP: showall\n* Heading A\nbody text\n* Other\n";
const PREAMBLE: &str = "just a preamble\n* Later\n";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
    events: Rc<RefCell<Vec<(MotionEvent, CapturePhase)>>>,
    _sub: gpui_kit::Subscription,
}

/// `settings`: the text of `settings.json`, if any.
fn build(cx: &mut TestAppContext, settings: Option<&str>) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A);
    put(&root.path().join("b.org"), PREAMBLE);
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
    ws.update(cx, |w, _| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
    });
    let events: Rc<RefCell<Vec<(MotionEvent, CapturePhase)>>> = Default::default();
    let log = events.clone();
    let sub = cx.update(|cx| {
        cx.subscribe(&ws, move |ws, ev: &MotionEvent, cx| {
            // The phase as the subscriber sees it when the event arrives.
            log.borrow_mut().push((ev.clone(), ws.read(cx).capture_phase()));
        })
    });
    let fx = Fx { win, ws, root, _data: data, events, _sub: sub };
    fx.open(cx, "a.org");
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, rel: &str) {
        let ws = self.ws.clone();
        let rel = rel.to_string();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&rel), window, cx))).unwrap();
        cx.run_until_parked();
        self.focus_tab(cx);
    }
    fn focus_tab(&self, cx: &mut TestAppContext) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn tab(&self, cx: &mut TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn command(&self, cx: &mut TestAppContext, id: &str) {
        let ws = self.ws.clone();
        let id = id.to_string();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(&id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
    fn phase(&self, cx: &mut TestAppContext) -> CapturePhase {
        self.ws.read_with(cx, |w, _| w.capture_phase())
    }
    fn panel(&self, cx: &mut TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("capture panel open")
    }
    fn panel_text(&self, cx: &mut TestAppContext) -> (String, usize) {
        self.panel(cx).read_with(cx, |e, cx| (e.text(cx).to_string(), e.point()))
    }
    fn echo(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
    }
    fn root_files(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = std::fs::read_dir(self.root.path())
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap_or_default())
            })
            .collect();
        v.sort();
        v
    }
}

fn template_settings(text: &str) -> String {
    format!(
        r#"{{"capture_default":"p","capture_templates":[{{"key":"p","name":"Probe","entry":"entry","target":{{"File":{{"file":"tasks.org"}}}},"text":{},"prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}}]}}"#,
        serde_json::to_string(text).unwrap()
    )
}

#[test]
fn default_templates_are_the_users() {
    let ts = default_templates();
    let t = ts.iter().find(|t| t.key == "t").expect("template t");
    assert_eq!(t.entry, "entry");
    assert_eq!(t.text, "* %?%i\n");
    assert_eq!(t.target, TargetSpec::Headline { file: "tasks.org".into(), headline: "INBOX".into() });
    assert_eq!((t.empty_lines_before, t.empty_lines_after), (1, 1));
    assert!(!t.prepend && !t.immediate_finish && !t.jump_to_captured);
    let d = ts.iter().find(|t| t.key == "d").expect("template d");
    match &d.target {
        TargetSpec::Head { pattern, head } => {
            assert!(pattern.starts_with("dailies/") && pattern.contains("%<%Y-%m-%d>"), "{pattern}");
            assert!(head.contains("${id}") && head.contains("#+title:"), "{head}");
        }
        other => panic!("d is a Head target, got {other:?}"),
    }
    assert!(d.text.contains("%<%H:%M>") && d.text.contains("%?"));
    assert_eq!(ts.len(), 2);
}

#[gpui_kit::test]
fn capture_default_opens_t(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    let tab = fx.tab(cx);
    tab.update(cx, |e, cx| e.set_point(33, cx));
    let tab_before = tab.read_with(cx, |e, cx| (e.text(cx).to_string(), e.point()));
    fx.keys(cx, "ctrl-c c");
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    let (text, point) = fx.panel_text(cx);
    assert!(text.starts_with("* "), "{text:?}");
    assert_eq!(point, 2, "the caret sits after the star and the space");
    assert_eq!(fx.panel(cx).read_with(cx, |e, _| e.role()), Role::Capture);
    assert_eq!(tab.read_with(cx, |e, cx| (e.text(cx).to_string(), e.point())), tab_before, "the tab keeps its text and caret");
    assert_eq!(tab.read_with(cx, |e, _| e.role()), Role::Normal);
}

#[gpui_kit::test]
fn placeholders_filled(cx: &mut TestAppContext) {
    let fx = build(cx, Some(&template_settings("%U|%<%H:%M>|%a|%i|%?\n")));
    // Caret in a heading, a selection of "body".
    let tab = fx.tab(cx);
    tab.update(cx, |e, cx| e.set_point(31, cx));
    fx.keys(cx, "shift-right shift-right shift-right shift-right");
    assert_eq!(tab.read_with(cx, |e, _| e.selection()), Some(31..35));
    fx.keys(cx, "ctrl-c c");
    let (text, _) = fx.panel_text(cx);
    assert_eq!(text, "[2026-11-21 Sat 14:03]|14:03|[[file:~/org/a.org::*Heading A]]|body|\n".replace("~/org/a.org", &home_form(&fx, cx, "a.org")), "{text:?}");
    fx.command(cx, "capture::abort");

    // Caret before any heading: the link has no search part, and with no selection %i is empty.
    fx.open(cx, "b.org");
    fx.tab(cx).update(cx, |e, cx| e.set_point(3, cx));
    fx.keys(cx, "ctrl-c c");
    let (text, _) = fx.panel_text(cx);
    assert_eq!(text, format!("[2026-11-21 Sat 14:03]|14:03|[[file:{}]]||\n", home_form(&fx, cx, "b.org")), "{text:?}");
}

/// What `~/` abbreviates in a link to `rel`: the root is a tempdir, so the link is the absolute path.
fn home_form(fx: &Fx, cx: &mut TestAppContext, rel: &str) -> String {
    let (root, home) = fx.ws.read_with(cx, |w, _| (w.root().to_path_buf(), w.home().to_path_buf()));
    let full = root.join(rel);
    match full.strip_prefix(&home) {
        Ok(r) => format!("~/{}", r.to_string_lossy()),
        Err(_) => full.to_string_lossy().into_owned(),
    }
}

#[gpui_kit::test]
fn second_capture_focuses_first(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.keys(cx, "ctrl-c c");
    fx.panel(cx).update(cx, |e, cx| {
        e.insert_at_point("typed", cx);
    });
    let before = fx.panel_text(cx);
    fx.focus_tab(cx);
    fx.keys(cx, "ctrl-c c");
    assert_eq!(fx.echo(cx), "A capture is already open");
    assert_eq!(fx.panel_text(cx), before, "the first capture is untouched");
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    let panel = fx.panel(cx);
    let focused = cx.update_window(fx.win, |_, window, cx| panel.read(cx).focus_handle().is_focused(window)).unwrap();
    assert!(focused, "the first capture has the focus");
}

#[gpui_kit::test]
fn cancel_clears_panel(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    let files = fx.root_files();
    fx.keys(cx, "ctrl-c c");
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    fx.command(cx, "capture::abort");
    assert!(matches!(fx.phase(cx), CapturePhase::Cancelled | CapturePhase::Closed));
    assert_eq!(fx.echo(cx), "Capture cancelled");
    assert!(fx.ws.read_with(cx, |w, _| w.capture_editor().is_none()), "the panel is gone");
    assert_eq!(fx.root_files(), files, "nothing was written");
    assert!(!fx.root.path().join("tasks.org").exists());
    assert_eq!(fx.ws.read_with(cx, |w, _| w.capture_filed_count(Path::new("tasks.org"))), 0);
}

#[gpui_kit::test]
fn phase_events_after_state(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.keys(cx, "ctrl-c c");
    fx.command(cx, "capture::abort");
    let ev = fx.events.borrow().clone();
    assert_eq!(ev.len(), 2, "plan 7 emits only CaptureOpened and CaptureAborted here: {ev:?}");
    assert_eq!(ev[0].0, MotionEvent::CaptureOpened);
    assert_eq!(ev[0].1, CapturePhase::Open, "Open before the event arrives");
    assert_eq!(ev[1].0, MotionEvent::CaptureAborted);
    assert!(matches!(ev[1].1, CapturePhase::Cancelled | CapturePhase::Closed), "{:?}", ev[1].1);
}

#[gpui_kit::test]
fn panel_ids_are_stable(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    for id in ["capture-panel", "capture-header", "capture-target", "capture-editor"] {
        assert!(vcx.debug_bounds(id).is_none(), "{id} is absent while no capture is open");
    }
    drop(vcx);
    fx.keys(cx, "ctrl-c c");
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    for id in ["capture-panel", "capture-header", "capture-target", "capture-editor"] {
        assert!(vcx.debug_bounds(id).is_some(), "{id} is drawn while the panel is open");
    }
}

#[gpui_kit::test]
fn typing_in_panel_keeps_tab_unchanged(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    let tab = fx.tab(cx);
    let before = tab.read_with(cx, |e, cx| (e.text(cx).to_string(), e.version(cx), e.is_dirty(cx)));
    fx.keys(cx, "ctrl-c c");
    fx.keys(cx, "x y z");
    let (text, _) = fx.panel_text(cx);
    assert!(text.contains("xyz"), "{text:?}");
    assert_eq!(tab.read_with(cx, |e, cx| (e.text(cx).to_string(), e.version(cx), e.is_dirty(cx))), before);
}

#[gpui_kit::test]
fn scratch_editor_never_saved(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    let files = fx.root_files();
    fx.keys(cx, "ctrl-c c");
    fx.keys(cx, "q");
    assert_eq!(fx.panel(cx).read_with(cx, |e, cx| e.path(cx).cloned()), None);
    // Autosave's 2 s, a blur and a save command never reach the scratch editor.
    cx.executor().advance_clock(std::time::Duration::from_millis(5_000));
    cx.run_until_parked();
    fx.command(cx, "app::save");
    assert_eq!(fx.root_files(), files, "nothing was written");
    // Task 10a: save in the panel files the capture; here the target file is missing, so it is refused and kept.
    assert_eq!(fx.phase(cx), CapturePhase::Refused("tasks.org does not exist; nothing was captured".into()));
}
