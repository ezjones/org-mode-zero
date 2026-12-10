use en_app::file_bar::FileBar;
use en_app::saving::{Pause, LOCK_POLL_MS};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_store::OnDisk;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

const OWNER: &str = "user@box.4242";

fn make_lock(dir: &Path) {
    std::os::unix::fs::symlink(format!("{OWNER}:1700000000"), dir.join(".#a.org")).unwrap(); // gate: allowed
}

fn unlock(dir: &Path) {
    std::fs::remove_file(dir.join(".#a.org")).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `pre` runs on the root before the file is opened.
fn build(cx: &mut TestAppContext, bytes: &[u8], pre: impl FnOnce(&Path)) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), bytes);
    pre(root.path());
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
    fn pause(&self, cx: &mut TestAppContext) -> Option<Pause> {
        let p = self.path();
        self.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone()))
    }
    fn bar(&self, cx: &mut TestAppContext) -> Option<FileBar> {
        self.ws.read_with(cx, |w, cx| w.file_bar(cx))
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
    fn poll(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(LOCK_POLL_MS));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn lock_banner_on_open(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n", make_lock);
    assert_eq!(fx.pause(cx), Some(Pause::Locked));
    let bar = fx.bar(cx).expect("bar");
    assert!(bar.text.contains(OWNER), "{}", bar.text);
    assert!(bar.actions.iter().any(|a| a.command == "app::save_anyway"));
}

#[gpui_kit::test]
fn lock_blocks_command_save(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n", make_lock);
    fx.type_x(cx);
    fx.command("app::save", cx);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* A\n");
    assert!(fx.bar(cx).is_some());
    assert_eq!(fx.pause(cx), Some(Pause::Locked));
}

#[gpui_kit::test]
fn save_anyway_still_checks_hash(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n", make_lock);
    fx.type_x(cx);
    fx.command("app::save_anyway", cx);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"x* A\n");
    assert_eq!(fx.pause(cx), None);

    let fx = build(cx, b"* A\n", make_lock);
    fx.type_x(cx);
    put(&fx.path(), b"* external\n");
    fx.command("app::save_anyway", cx);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* external\n");
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
    assert!(fx.bar(cx).expect("bar").text.contains("changed on disk"));
}

#[gpui_kit::test]
fn lock_gone_clears_banner_and_resumes(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n", make_lock);
    fx.type_x(cx);
    fx.poll(cx);
    assert!(fx.bar(cx).is_some(), "lock still there");
    unlock(fx.root.path());
    fx.poll(cx);
    assert!(fx.bar(cx).is_none());
    assert_eq!(fx.pause(cx), None);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"x* A\n");
}

#[gpui_kit::test]
fn lock_regular_file_windows_style(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n", |d| put(&d.join(".#a.org"), format!("{OWNER}:1700000000").as_bytes()));
    assert_eq!(fx.pause(cx), Some(Pause::Locked));
    assert!(fx.bar(cx).expect("bar").text.contains(OWNER));
    fx.type_x(cx);
    fx.command("app::save", cx);
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* A\n");
}

#[gpui_kit::test]
fn lock_untouched_by_app(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n", make_lock);
    let lock = fx.root.path().join(".#a.org");
    let target = std::fs::read_link(&lock).unwrap();
    fx.type_x(cx);
    fx.command("app::save", cx);
    fx.command("app::save_anyway", cx);
    fx.command("app::close_tab", cx);
    assert_eq!(std::fs::read_link(&lock).unwrap(), target);
}
