//! Plan 7, Task 11a: crash-safe capture drafts. The draft is `capture-draft.json` in the app data folder,
//! written only through `AppData::write` / `remove`.
use en_app::app_data::AppData;
use en_app::capture::CapturePhase;
use en_app::capture_draft::set_crash_before_draft_filed;
use en_app::outline_move::set_before_door_write;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

const SETTINGS: &str = r#"{"capture_templates":[{"key":"w","name":"X","entry":"entry","target":{"Headline":{"file":"tasks.org","headline":"INBOX"}},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}]}"#;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn open_ws(cx: &mut TestAppContext, root: &Path, data: &Path) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.to_path_buf()), data_dir: Some(data.to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, _| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
    });
    (win.into(), ws)
}

fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("tasks.org"), b"* INBOX\n");
    put(&root.path().join("notes.org"), b"* Notes\nSECRET-OTHER\n");
    put(&data.path().join("settings.json"), SETTINGS.as_bytes());
    let (win, ws) = open_ws(cx, root.path(), data.path());
    Fx { win, ws, root, data }
}

impl Fx {
    fn draft_path(&self) -> PathBuf {
        self.data.path().join("capture-draft.json")
    }
    fn draft(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&std::fs::read(self.draft_path()).ok()?).ok()
    }
    fn open(&self, cx: &mut TestAppContext, n: &str) {
        let (ws, n) = (self.ws.clone(), n.to_string());
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn start(&self, cx: &mut TestAppContext, text: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(Some("w"), window, cx))).unwrap();
        cx.run_until_parked();
        self.type_text(cx, text);
    }
    fn type_text(&self, cx: &mut TestAppContext, text: &str) {
        let p = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
        p.update(cx, |e, cx| {
            e.insert_at_point(text, cx);
        });
        cx.run_until_parked();
    }
    fn panel(&self, cx: &TestAppContext) -> (String, usize) {
        let p = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
        p.read_with(cx, |e, cx| (e.text(cx).to_string(), e.point()))
    }
    fn wait(&self, cx: &mut TestAppContext, ms: u64) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    fn cmd(&self, cx: &mut TestAppContext, id: &'static str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
    fn phase(&self, cx: &TestAppContext) -> CapturePhase {
        self.ws.read_with(cx, |w, _| w.capture_phase())
    }
    fn tasks(&self) -> Vec<u8> {
        std::fs::read(self.root.path().join("tasks.org")).unwrap()
    }
}

#[gpui_kit::test]
fn draft_written_while_editing(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.open(cx, "notes.org");
    fx.start(cx, "buy milk");
    assert!(fx.draft().is_none(), "not before the debounce");
    fx.wait(cx, 499);
    assert!(fx.draft().is_none(), "not before 500 ms");
    fx.wait(cx, 2);
    let d = fx.draft().expect("draft after 500 ms");
    let (text, caret) = fx.panel(cx);
    assert_eq!(d["template"], "w");
    assert_eq!(d["answers"], serde_json::json!([]));
    assert_eq!(d["text"], text.as_str());
    assert!(d["origin"].as_str().unwrap().ends_with("notes.org"));
    assert_eq!(d["caret"], caret);
    assert!(d["filing"].is_null());
    assert_eq!(fx.tasks(), b"* INBOX\n", "the user's files are untouched");
    assert_eq!(std::fs::read(fx.root.path().join("notes.org")).unwrap(), b"* Notes\nSECRET-OTHER\n");
}

#[gpui_kit::test]
fn draft_flushed_at_filing(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.start(cx, "first");
    fx.wait(cx, 600);
    fx.type_text(cx, " second");
    let seen: Rc<RefCell<Option<serde_json::Value>>> = Rc::default();
    let (s2, p) = (seen.clone(), fx.draft_path());
    set_before_door_write(Rc::new(move |_| {
        *s2.borrow_mut() = serde_json::from_slice(&std::fs::read(&p).unwrap()).ok();
    }));
    fx.cmd(cx, "capture::finalize");
    let d = seen.borrow().clone().expect("the door seam ran");
    assert!(d["text"].as_str().unwrap().contains("first second"), "latest text, no 500 ms wait");
    assert_eq!(d["filing"], "tasks.org");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
    assert!(fx.draft().is_none());
}

#[gpui_kit::test]
fn draft_survives_crash(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.start(cx, "unfinished");
    fx.wait(cx, 600);
    let (text, caret) = fx.panel(cx);
    // a new start over the same folders (the first window was never closed properly)
    let (win2, ws2) = open_ws(cx, fx.root.path(), fx.data.path());
    assert_eq!(ws2.read_with(cx, |w, _| w.capture_draft_offer()), Some("Resume the unfinished capture?".to_string()));
    cx.update_window(win2, |_, window, cx| ws2.update(cx, |w, cx| w.capture_draft_resume(window, cx))).unwrap();
    cx.run_until_parked();
    let p = ws2.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel restored");
    assert_eq!(p.read_with(cx, |e, cx| (e.text(cx).to_string(), e.point())), (text, caret));
    assert_eq!(ws2.read_with(cx, |w, _| w.capture_template_key()), Some("w".to_string()));
    assert!(fx.draft().is_some(), "the draft stays until the filing");
    // declining deletes it
    let (win3, ws3) = open_ws(cx, fx.root.path(), fx.data.path());
    assert!(ws3.read_with(cx, |w, _| w.capture_draft_offer()).is_some());
    let _ = win3;
    ws3.update(cx, |w, cx| w.capture_draft_decline(cx));
    cx.run_until_parked();
    assert!(fx.draft().is_none());
    assert_eq!(ws3.read_with(cx, |w, _| w.capture_draft_offer()), None);
    assert_eq!(ws3.read_with(cx, |w, _| w.capture_phase()), CapturePhase::Closed);
}

#[gpui_kit::test]
fn crash_after_write_offers_with_warning(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.start(cx, "filed already");
    set_crash_before_draft_filed(true);
    fx.cmd(cx, "capture::finalize");
    set_crash_before_draft_filed(false);
    assert!(String::from_utf8(fx.tasks()).unwrap().contains("filed already"), "the write landed");
    assert_eq!(fx.draft().expect("draft survives")["filing"], "tasks.org");
    let (_w2, ws2) = open_ws(cx, fx.root.path(), fx.data.path());
    assert_eq!(
        ws2.read_with(cx, |w, _| w.capture_draft_offer()),
        Some("Resume the unfinished capture? It may already be in tasks.org".to_string())
    );
}

#[gpui_kit::test]
fn draft_deleted_only_after_filing(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.start(cx, "keep me");
    // an Emacs lock refuses the filing; the draft stays, written back with filing: None
    let lock = fx.root.path().join(".#tasks.org");
    std::os::unix::fs::symlink("nobody@host.1234:1", &lock).unwrap(); // gate: allowed
    fx.cmd(cx, "capture::finalize");
    assert!(matches!(fx.phase(cx), CapturePhase::Refused(_)));
    let d = fx.draft().expect("draft stays while Refused");
    assert!(d["filing"].is_null());
    assert!(d["text"].as_str().unwrap().contains("keep me"));
    // the lock goes; the retry files it and the draft is gone
    std::fs::remove_file(&lock).unwrap(); // gate: allowed
    fx.cmd(cx, "capture::finalize");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
    assert!(fx.draft().is_none());
    // C-c C-k deletes it too
    fx.start(cx, "never mind");
    fx.wait(cx, 600);
    assert!(fx.draft().is_some());
    fx.cmd(cx, "capture::abort");
    // edited text asks first (Task 11b); the answer is yes
    cx.simulate_input(fx.win, "yes");
    cx.simulate_keystrokes(fx.win, "enter");
    cx.run_until_parked();
    assert_eq!(fx.phase(cx), CapturePhase::Cancelled);
    assert!(fx.draft().is_none());
    fx.wait(cx, 600);
    assert!(fx.draft().is_none(), "a pending debounce does not bring it back");
}

#[gpui_kit::test]
fn draft_never_contains_other_files(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.open(cx, "notes.org");
    fx.start(cx, "mine");
    fx.wait(cx, 600);
    let d = fx.draft().unwrap();
    let mut keys: Vec<_> = d.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["answers", "caret", "filing", "origin", "quick", "template", "text"]);
    let raw = std::fs::read_to_string(fx.draft_path()).unwrap();
    assert!(!raw.contains("SECRET-OTHER"));
    assert!(d["text"].as_str().unwrap().contains("mine"));
}

#[test]
fn app_data_remove() {
    let dir = tempfile::tempdir().unwrap();
    let data = AppData::new(dir.path().join("data"), &[]).unwrap();
    data.write("capture-draft.json", "{}").unwrap();
    data.write("keep.json", "{}").unwrap();
    data.remove("capture-draft.json").unwrap();
    assert!(data.read("capture-draft.json").is_none());
    assert!(data.read("keep.json").is_some());
    data.remove("capture-draft.json").expect("a missing file is Ok");
    for bad in ["sub/x", "../keep.json", "a\\b", "..", ".", ""] {
        assert!(data.remove(bad).is_err(), "{bad:?}");
    }
    put(&dir.path().join("data/sub/x"), b"x");
    assert!(data.remove("sub/x").is_err());
    assert!(dir.path().join("data/sub/x").exists());
}

/// Review 1 (#197), finding 2: a draft whose startup offer is unanswered is never overwritten or deleted.
#[gpui_kit::test]
fn unanswered_offer_keeps_the_old_draft(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.start(cx, "unfinished");
    fx.wait(cx, 600);
    let old = std::fs::read(fx.draft_path()).unwrap();
    let (win2, ws2) = open_ws(cx, fx.root.path(), fx.data.path());
    assert!(ws2.read_with(cx, |w, _| w.capture_draft_offer()).is_some());
    // The question is not answered: a new capture asks it again instead of opening over the draft.
    cx.update_window(win2, |_, window, cx| ws2.update(cx, |w, cx| w.capture_start(Some("w"), window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(ws2.read_with(cx, |w, _| w.capture_phase()), CapturePhase::Closed);
    assert!(ws2.read_with(cx, |w, _| w.capture_editor().is_none()));
    assert!(ws2.read_with(cx, |w, _| w.capture_draft_offer()).is_some(), "the offer is still pending");
    fx.wait(cx, 1000);
    assert_eq!(std::fs::read(fx.draft_path()).unwrap(), old, "the old draft is untouched");
}
