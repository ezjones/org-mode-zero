use en_app::file_bar::{FileAction, FileBar};
use en_app::saving::{Pause, SaveResult, Why};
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

fn build(cx: &mut TestAppContext, bytes: &[u8]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), bytes);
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
    fn ed(&self, cx: &mut TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn text(&self, cx: &mut TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn pause(&self, cx: &mut TestAppContext) -> Option<Pause> {
        let p = self.path();
        self.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone()))
    }
    fn bar(&self, cx: &mut TestAppContext) -> Option<FileBar> {
        self.ws.read_with(cx, |w, cx| w.file_bar(cx))
    }
    fn watcher_event(&self, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
        cx.run_until_parked();
    }
    fn type_x(&self, cx: &mut TestAppContext) {
        self.ed(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
    }
    fn command(&self, id: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    /// Dirty buffer "xA", then an external rewrite noticed: the conflict bar is up.
    fn conflicted(cx: &mut TestAppContext) -> Fx {
        let fx = build(cx, b"* A\n");
        fx.type_x(cx);
        put(&fx.path(), b"* external\n");
        fx.watcher_event(cx);
        assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
        fx
    }
}

fn act(label: &'static str, command: &'static str) -> FileAction {
    FileAction { label, command }
}

#[gpui_kit::test]
fn conflict_bar_text_and_actions(cx: &mut TestAppContext) {
    let fx = Fx::conflicted(cx);
    let bar = fx.bar(cx).expect("bar");
    assert_eq!(bar.text, "a.org changed on disk since you opened it, and you have unsaved changes");
    assert_eq!(
        bar.actions,
        vec![act("Keep mine", "app::keep_mine"), act("Take theirs", "app::take_theirs"), act("Show both", "app::show_both")]
    );
}

#[gpui_kit::test]
fn keep_mine_writes_buffer(cx: &mut TestAppContext) {
    let fx = Fx::conflicted(cx);
    fx.command("app::keep_mine", cx);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"x* A\n");
    assert_eq!(fx.pause(cx), None);
    assert!(fx.bar(cx).is_none());
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
}

#[gpui_kit::test]
fn keep_mine_overwrites_observed_version_only(cx: &mut TestAppContext) {
    let fx = Fx::conflicted(cx);
    put(&fx.path(), b"* second external version\n");
    fx.command("app::keep_mine", cx);
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* second external version\n");
}

#[gpui_kit::test]
fn take_theirs_reloads_and_clears_undo(cx: &mut TestAppContext) {
    let fx = Fx::conflicted(cx);
    fx.command("app::take_theirs", cx);
    assert_eq!(fx.text(cx), "* external\n");
    assert_eq!(fx.pause(cx), None);
    assert!(fx.bar(cx).is_none());
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx) || e.is_dirty(cx)));
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* external\n");
}

#[gpui_kit::test]
fn show_both_opens_read_only_split(cx: &mut TestAppContext) {
    let fx = Fx::conflicted(cx);
    let orig = fx.ed(cx);
    fx.command("app::show_both", cx);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.group_count(cx)), 2);
    let others: Vec<_> = fx.ws.read_with(cx, |w, cx| {
        w.panels_for_test(cx).into_iter().filter(|p| p.read(cx).path().is_none()).map(|p| (p.read(cx).label(cx), p.read(cx).editor().cloned())).collect()
    });
    assert_eq!(others.len(), 1);
    let (label, ed) = &others[0];
    assert_eq!(label, "a.org (on disk)");
    let ed = ed.clone().expect("editor");
    assert!(ed.read_with(cx, |e, cx| e.read_only(cx) && e.path(cx).is_none() && e.text(cx) == "* external\n"));
    assert!(orig.read_with(cx, |e, cx| e.is_dirty(cx)));
    assert_eq!(fx.ed(cx), orig);
    assert!(fx.bar(cx).is_some());
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(_))));
}

#[gpui_kit::test]
fn deleted_file_bar(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    fx.watcher_event(cx);
    let bar = fx.bar(cx).expect("bar");
    assert_eq!(bar.text, "a.org was deleted on disk");
    assert_eq!(bar.actions, vec![act("Keep mine", "app::keep_mine"), act("Close tab", "app::close_file")]);
    // A clean buffer is written too.
    fx.command("app::keep_mine", cx);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* A\n");
    assert_eq!(fx.pause(cx), None);
    // Close tab closes it.
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Missing)));
    fx.command("app::close_tab", cx);
    assert!(fx.ws.read_with(cx, |w, cx| w.tab_paths(cx).is_empty()));
}

#[gpui_kit::test]
fn paused_file_refuses_autosave_kind(cx: &mut TestAppContext) {
    let fx = Fx::conflicted(cx);
    let p = fx.path();
    let r = fx.ws.update(cx, |w, cx| w.save_file(&p, Why::Autosave, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(r), SaveResult::Paused);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* external\n");
}

#[gpui_kit::test]
fn bar_commands_in_mx() {
    for (n, id) in [("keep-mine", "app::keep_mine"), ("take-theirs", "app::take_theirs"), ("show-both", "app::show_both")] {
        assert_eq!(en_ext::command_by_name(n).map(|c| c.id), Some(id));
    }
}
