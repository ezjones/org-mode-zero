//! Plan 7, Task 11b: `C-c C-w` from the capture panel, and asking before a cancel that would lose text.
use en_app::capture::CapturePhase;
use en_app::minibuffer::MbRow;
use en_app::outline_move::{set_before_door_write, write_log, Via};
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    data: tempfile::TempDir,
}

const PROJ: &str = "* Projects\n** Alpha\n** Beta\n";

fn settings(entry: &str) -> String {
    format!(
        r#"{{"capture_default":"w","capture_templates":[{{"key":"w","name":"X","entry":"{entry}","target":{{"File":{{"file":"inbox.org"}}}},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}}]}}"#
    )
}

fn build(cx: &mut TestAppContext, entry: &str, preset: Preset, open: &[&str]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("inbox.org"), "* INBOX\n");
    put(&root.path().join("proj.org"), PROJ);
    put(&data.path().join("settings.json"), &settings(entry));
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
    let fx = Fx { win: win.into(), ws, root, data };
    for n in open {
        let (ws, n) = (fx.ws.clone(), n.to_string());
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fx
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> String {
        std::fs::read_to_string(self.path(n)).unwrap()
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
        let (ws, id) = (self.ws.clone(), id.to_string());
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(&id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
    /// Opens the panel and types `text` into it.
    fn start(&self, cx: &mut TestAppContext, text: &str) {
        self.command(cx, "app::capture");
        if !text.is_empty() {
            let p = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
            p.update(cx, |e, cx| {
                e.insert_at_point(text, cx);
            });
            cx.run_until_parked();
        }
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
    /// `C-c C-w` in the panel, then choose `dest` in the picker.
    fn refile_to(&self, cx: &mut TestAppContext, dest: &str) {
        self.command(cx, "capture::refile");
        self.type_(cx, dest);
        self.keys(cx, "enter");
    }
    fn ed_of(&self, cx: &TestAppContext, rel: &str) -> Entity<en_editor::OrgEditor> {
        let full = self.path(rel);
        self.ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor")
    }
}

#[gpui_kit::test]
fn cancel_asks_when_text_changed(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Windows, &[]);
    // Untouched text: it just closes.
    fx.command(cx, "app::capture");
    fx.keys(cx, "escape");
    assert!(!fx.panel_open(cx));
    assert_eq!(fx.phase(cx), CapturePhase::Cancelled);
    // Edited text: Escape asks first, and the panel stays.
    fx.start(cx, "precious");
    fx.keys(cx, "escape");
    assert!(fx.panel_open(cx), "the panel stays while the question is open");
    assert!(fx.prompt(cx).expect("question").contains("Discard"), "{:?}", fx.prompt(cx));
    // Quitting the question keeps the capture.
    fx.keys(cx, "ctrl-g");
    assert!(fx.prompt(cx).is_none());
    assert!(fx.panel_open(cx));
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    assert!(fx.panel_text(cx).contains("precious"));
    // Answering "no" keeps it too.
    fx.keys(cx, "escape");
    fx.type_(cx, "no");
    fx.keys(cx, "enter");
    assert!(fx.panel_open(cx));
    assert!(fx.panel_text(cx).contains("precious"));
    // Answering "yes" closes it; nothing was written.
    fx.keys(cx, "escape");
    fx.type_(cx, "yes");
    fx.keys(cx, "enter");
    assert!(!fx.panel_open(cx));
    assert_eq!(fx.phase(cx), CapturePhase::Cancelled);
    assert_eq!(fx.disk("inbox.org"), "* INBOX\n");
}

#[gpui_kit::test]
fn refile_from_capture(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Emacs, &[]);
    fx.start(cx, "idea");
    fx.keys(cx, "ctrl-c ctrl-w");
    assert!(fx.prompt(cx).expect("refile picker").contains("Refile to"), "{:?}", fx.prompt(cx));
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "proj.org/Projects/Alpha"), "{c:?}");
    fx.type_(cx, "proj.org/Projects/Alpha");
    fx.keys(cx, "enter");
    assert_eq!(fx.disk("proj.org"), "* Projects\n** Alpha\n*** idea\n** Beta\n");
    assert_eq!(fx.disk("inbox.org"), "* INBOX\n", "the template's own target is not written");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
    assert!(!fx.panel_open(cx));
    assert!(fx.echo(cx).contains("proj.org"), "{}", fx.echo(cx));
}

#[gpui_kit::test]
fn refile_to_file_top(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Emacs, &[]);
    fx.start(cx, "top");
    fx.refile_to(cx, "proj.org");
    assert_eq!(fx.disk("proj.org"), "* Projects\n** Alpha\n** Beta\n* top\n");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
}

#[gpui_kit::test]
fn refile_stale_basis_refused(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Emacs, &[]);
    fx.start(cx, "keep me");
    fx.command(cx, "capture::refile");
    // The folder changes between the picker and the choice.
    let changed = "* Projects\n** Alpha\n** Beta\n** Gamma\n";
    put(&fx.path("proj.org"), changed);
    fx.type_(cx, "proj.org/Projects/Alpha");
    fx.keys(cx, "enter");
    assert_eq!(fx.disk("proj.org"), changed, "nothing written");
    assert!(fx.panel_open(cx), "the panel closes only on Filed");
    assert!(matches!(fx.phase(cx), CapturePhase::Refused(_)), "{:?}", fx.phase(cx));
    assert!(fx.panel_text(cx).contains("keep me"));
    assert!(fx.echo(cx).contains("nothing was captured"), "{}", fx.echo(cx));
}

#[gpui_kit::test]
fn refile_only_for_entry_templates(cx: &mut TestAppContext) {
    let fx = build(cx, "item", Preset::Emacs, &[]);
    fx.start(cx, "- thing");
    fx.command(cx, "capture::refile");
    assert!(fx.prompt(cx).is_none(), "no picker");
    assert_eq!(fx.echo(cx), "Refiling from a capture buffer makes only sense for `entry'-type templates");
    assert!(fx.panel_open(cx));
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    assert_eq!(fx.disk("proj.org"), PROJ);
    assert_eq!(fx.disk("inbox.org"), "* INBOX\n");
}

#[gpui_kit::test]
fn refile_into_open_dirty_file_not_saved(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Emacs, &["proj.org"]);
    let ed = fx.ed_of(cx, "proj.org");
    ed.update(cx, |e, cx| {
        e.set_point(PROJ.len(), cx);
        assert!(e.insert_at_point("* Z\n", cx));
    });
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx)));
    fx.start(cx, "idea");
    fx.refile_to(cx, "proj.org/Projects/Beta");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?} {}", fx.phase(cx), fx.echo(cx));
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "* Z\n* Projects\n** Alpha\n** Beta\n*** idea\n");
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx)), "still dirty");
    assert_eq!(fx.disk("proj.org"), PROJ, "a dirty buffer is never saved");
    let full = fx.path("proj.org");
    assert!(write_log().iter().all(|(p, v)| !(p == &full && *v == Via::Door)), "no door write to an open file");
    assert!(fx.echo(cx).contains("unsaved"), "{}", fx.echo(cx));
}

#[gpui_kit::test]
fn refile_cancel_keeps_panel(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Emacs, &[]);
    fx.start(cx, "still here");
    fx.command(cx, "capture::refile");
    assert!(fx.prompt(cx).is_some());
    fx.keys(cx, "ctrl-g");
    assert!(fx.prompt(cx).is_none());
    assert!(fx.panel_open(cx));
    assert_eq!(fx.phase(cx), CapturePhase::Open);
    assert!(fx.panel_text(cx).contains("still here"));
    assert_eq!(fx.disk("proj.org"), PROJ);
    // and it can be refiled afterwards
    fx.refile_to(cx, "proj.org/Projects/Alpha");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
}

#[gpui_kit::test]
fn refile_draft_flushed(cx: &mut TestAppContext) {
    let fx = build(cx, "entry", Preset::Emacs, &[]);
    fx.start(cx, "first");
    let seen: Rc<RefCell<Option<serde_json::Value>>> = Rc::default();
    let (s2, p) = (seen.clone(), fx.data.path().join("capture-draft.json"));
    set_before_door_write(Rc::new(move |_| {
        *s2.borrow_mut() = serde_json::from_slice(&std::fs::read(&p).unwrap()).ok();
    }));
    fx.refile_to(cx, "proj.org/Projects/Alpha");
    let d = seen.borrow().clone().expect("the door seam ran");
    assert!(d["text"].as_str().unwrap().contains("first"));
    assert_eq!(d["filing"], "proj.org");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
    assert!(!fx.data.path().join("capture-draft.json").exists(), "deleted once filed");
}
