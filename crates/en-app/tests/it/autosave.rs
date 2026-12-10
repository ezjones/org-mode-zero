use en_app::saving::{Pause, AUTOSAVE_MS, LOCK_POLL_MS};
use en_app::settings_page::{fields, value_text};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, EntityInputHandler as _, TestAppContext};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `settings` is the content of `settings.json` in the data folder.
fn build(cx: &mut TestAppContext, settings: Option<&str>, pre: impl FnOnce(&Path)) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\n");
    pre(root.path());
    if let Some(s) = settings {
        put(&data.path().join("settings.json"), s.as_bytes());
    }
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
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn path(&self) -> PathBuf {
        self.root.path().join("a.org")
    }
    fn disk(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap()
    }
    fn ed(&self, cx: &mut TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn type_x(&self, cx: &mut TestAppContext) {
        self.ed(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
    }
    fn wait(&self, ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    fn blur(&self, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, _| window.activate_window()).unwrap();
        cx.run_until_parked();
        let mut vcx = gpui_kit::VisualTestContext::from_window(self.win, cx);
        vcx.deactivate_window();
        vcx.run_until_parked();
    }
    fn compose(&self, cx: &mut TestAppContext) {
        let ed = self.ed(cx);
        cx.update_window(self.win, |_, w, cx| ed.update(cx, |e, cx| e.replace_and_mark_text_in_range(None, "q", Some(1..1), w, cx))).unwrap();
        cx.run_until_parked();
        assert!(ed.read_with(cx, |e, _| e.composing()));
    }
}

#[gpui_kit::test]
fn autosave_after_two_seconds(cx: &mut TestAppContext) {
    let fx = build(cx, None, |_| {});
    fx.type_x(cx);
    fx.wait(AUTOSAVE_MS - 1, cx);
    assert_eq!(fx.disk(), b"* A\n");
    fx.wait(1, cx);
    assert_eq!(fx.disk(), b"x* A\n");
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
}

#[gpui_kit::test]
fn typing_restarts_timer(cx: &mut TestAppContext) {
    let fx = build(cx, None, |_| {});
    fx.type_x(cx);
    fx.wait(AUTOSAVE_MS - 500, cx);
    fx.type_x(cx);
    fx.wait(AUTOSAVE_MS - 500, cx);
    assert_eq!(fx.disk(), b"* A\n", "the second edit restarted the timer");
    fx.wait(500, cx);
    assert_eq!(fx.disk(), b"xx* A\n");
}

#[gpui_kit::test]
fn autosave_off_never_writes(cx: &mut TestAppContext) {
    let fx = build(cx, Some(r#"{"autosave":false}"#), |_| {});
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("zebrafish ", cx);
    });
    fx.wait(10_000, cx);
    assert_eq!(fx.disk(), b"* A\n");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    let hits = fx.ws.read_with(cx, |w, _| en_search::text::query(w.corpus().unwrap(), "zebrafish", 10).len());
    assert!(hits > 0, "the corpus follows the buffer");
}

#[gpui_kit::test]
fn no_autosave_while_composing(cx: &mut TestAppContext) {
    let fx = build(cx, None, |_| {});
    fx.compose(cx);
    fx.wait(AUTOSAVE_MS + 100, cx);
    assert_eq!(fx.disk(), b"* A\n");
    fx.blur(cx);
    assert_eq!(fx.disk(), b"* A\n", "a blur while composing writes nothing");
}

#[gpui_kit::test]
fn blur_saves(cx: &mut TestAppContext) {
    let fx = build(cx, None, |_| {});
    fx.type_x(cx);
    assert_eq!(fx.disk(), b"* A\n");
    fx.blur(cx);
    assert_eq!(fx.disk(), b"x* A\n");
}

#[gpui_kit::test]
fn lock_gone_autosave_off_stays_dirty(cx: &mut TestAppContext) {
    let fx = build(cx, Some(r#"{"autosave":false}"#), |d| {
        std::os::unix::fs::symlink("user@box.4242:1700000000", d.join(".#a.org")).unwrap(); // gate: allowed
    });
    fx.type_x(cx);
    let p = fx.path();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone())), Some(Pause::Locked));
    std::fs::remove_file(fx.root.path().join(".#a.org")).unwrap(); // gate: allowed
    fx.wait(LOCK_POLL_MS, cx);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone())), None);
    assert!(fx.ws.read_with(cx, |w, cx| w.file_bar(cx)).is_none());
    assert_eq!(fx.disk(), b"* A\n");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
}

#[gpui_kit::test]
fn autosave_setting_on_page(cx: &mut TestAppContext) {
    assert!(fields().iter().any(|f| f.key == "autosave" && f.label == "Autosave"));
    let fx = build(cx, None, |_| {});
    let s = fx.ws.read_with(cx, |w, _| w.settings().clone());
    assert!(s.autosave);
    assert_eq!(value_text(&s, "autosave").as_deref(), Some("On"));
    cx.update_window(fx.win, |_, window, cx| fx.ws.update(cx, |w, cx| w.set_setting("autosave", "false", window, cx))).unwrap().unwrap();
    assert!(!fx.ws.read_with(cx, |w, _| w.settings().autosave));
}
