use en_app::saving::Pause;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_store::OnDisk;
use std::path::{Path, PathBuf};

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

/// Opens each of `names` (in order, so the last is active). `settings` is the content of `settings.json`.
fn build(cx: &mut TestAppContext, settings: Option<&str>, names: &[&str]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for n in names {
        put(&root.path().join(n), format!("* {n}\n").as_bytes());
    }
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
    for n in names {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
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
    fn ed(&self, n: &str, cx: &mut TestAppContext) -> Entity<en_editor::OrgEditor> {
        let p = self.path(n);
        self.ws.read_with(cx, |w, cx| {
            w.panels_for_test(cx).into_iter().find(|t| t.read(cx).path() == Some(p.as_path())).and_then(|t| t.read(cx).editor().cloned())
        })
        .expect("editor")
    }
    fn type_x(&self, n: &str, cx: &mut TestAppContext) {
        self.ed(n, cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
    }
    fn tabs(&self, cx: &mut TestAppContext) -> usize {
        self.ws.read_with(cx, |w, cx| w.tab_paths(cx).len())
    }
    fn command(&self, id: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    fn answer(&self, button: &str, cx: &mut TestAppContext) {
        assert!(cx.has_pending_prompt(), "a prompt is up");
        cx.simulate_prompt_answer(button);
        cx.run_until_parked();
    }
    /// The window still exists (the app did not quit).
    fn alive(&self, cx: &mut TestAppContext) -> bool {
        cx.update_window(self.win, |_, _, _| ()).is_ok()
    }
    /// Dirty "a.org", then an external rewrite noticed: a conflict pause.
    fn conflict(&self, cx: &mut TestAppContext) {
        self.type_x("a.org", cx);
        put(&self.path("a.org"), b"* external\n");
        self.ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
        cx.run_until_parked();
        let p = self.path("a.org");
        let pause = self.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone()));
        assert!(matches!(pause, Some(Pause::Conflict(OnDisk::Changed(_)))));
    }
}

#[gpui_kit::test]
fn close_tab_saves(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    fx.type_x("a.org", cx);
    cx.simulate_keystrokes(fx.win, "ctrl-x k");
    cx.run_until_parked();
    assert_eq!(fx.disk("a.org"), "x* a.org\n");
    assert!(!cx.has_pending_prompt());
    assert_eq!(fx.tabs(cx), 0);
}

#[gpui_kit::test]
fn close_tab_paused_prompts(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    fx.conflict(cx);
    fx.command("app::close_tab", cx);
    fx.answer("Cancel", cx);
    assert_eq!(fx.tabs(cx), 1, "Cancel keeps the tab");
    fx.command("app::close_tab", cx);
    fx.answer("Close without saving", cx);
    assert_eq!(fx.tabs(cx), 0);
    assert_eq!(fx.disk("a.org"), "* external\n", "the disk is unchanged");
}

#[gpui_kit::test]
fn close_tab_autosave_off_prompts_save(cx: &mut TestAppContext) {
    let fx = build(cx, Some(r#"{"autosave":false}"#), &["a.org"]);
    fx.type_x("a.org", cx);
    fx.command("app::close_tab", cx);
    assert_eq!(fx.tabs(cx), 1, "the prompt is up first");
    assert_eq!(fx.disk("a.org"), "* a.org\n");
    fx.answer("Save", cx);
    assert_eq!(fx.disk("a.org"), "x* a.org\n");
    assert_eq!(fx.tabs(cx), 0);
}

#[gpui_kit::test]
fn quit_saves_all(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org", "b.org"]);
    fx.type_x("a.org", cx);
    fx.type_x("b.org", cx);
    fx.command("app::quit", cx);
    assert_eq!(fx.disk("a.org"), "x* a.org\n");
    assert_eq!(fx.disk("b.org"), "x* b.org\n");
    assert!(!cx.has_pending_prompt());
}

#[gpui_kit::test]
fn quit_prompt_when_conflict(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    fx.conflict(cx);
    fx.command("app::quit", cx);
    fx.answer("Cancel", cx);
    assert!(fx.alive(cx), "Cancel keeps the app open");
    assert_eq!(fx.tabs(cx), 1);
    assert_eq!(fx.disk("a.org"), "* external\n");
}

#[gpui_kit::test]
fn clean_buffer_close_blur_quit_write_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org", "b.org"]);
    let mtimes = |fx: &Fx| ["a.org", "b.org"].map(|n| std::fs::metadata(fx.path(n)).unwrap().modified().unwrap());
    let before = mtimes(&fx);
    cx.update_window(fx.win, |_, window, _| window.activate_window()).unwrap();
    cx.run_until_parked();
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.deactivate_window();
    vcx.run_until_parked();
    fx.command("app::close_tab", cx);
    assert_eq!(fx.tabs(cx), 1);
    fx.command("app::quit", cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(mtimes(&fx), before);
    let tmp = std::fs::read_dir(fx.root.path()).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().ends_with(".emacsnext-tmp"));
    assert!(!tmp, "no temp file left");
}

/// Clicking a tab's x button on a dirty tab saves it first, as `ctrl-x k` does.
#[gpui_kit::test]
fn tab_close_button_saves_dirty_tab(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org", "b.org"]);
    fx.type_x("a.org", cx);
    assert_eq!(fx.tabs(cx), 2);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let ix = fx.ws.read_with(&vcx, |w, cx| w.tab_paths(cx).iter().position(|p| p.ends_with("a.org"))).unwrap();
    let sel: &'static str = Box::leak(format!("tab-close-{ix}").into_boxed_str());
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), Default::default());
    vcx.run_until_parked();
    assert_eq!(fx.disk("a.org"), "x* a.org\n", "saved before closing");
    assert_eq!(fx.tabs(cx), 1);
}

/// With autosave off the x button asks first; Cancel keeps the tab and its edits.
#[gpui_kit::test]
fn tab_close_button_prompts_when_autosave_off(cx: &mut TestAppContext) {
    let fx = build(cx, Some(r#"{"autosave":false}"#), &["a.org", "b.org"]);
    fx.type_x("a.org", cx);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let ix = fx.ws.read_with(&vcx, |w, cx| w.tab_paths(cx).iter().position(|p| p.ends_with("a.org"))).unwrap();
    let sel: &'static str = Box::leak(format!("tab-close-{ix}").into_boxed_str());
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), Default::default());
    vcx.run_until_parked();
    assert!(cx.has_pending_prompt(), "a prompt is up");
    assert_eq!(fx.tabs(cx), 2);
    fx.answer("Cancel", cx);
    assert_eq!(fx.tabs(cx), 2);
    assert_eq!(fx.disk("a.org"), "* a.org\n");
}
