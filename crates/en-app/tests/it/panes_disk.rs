//! Plan 10, Task 4b: conflicts, locks, reload, deletion, lossy and file moves act once per buffer.
use en_app::panes::SplitDir;
use en_app::saving::{writes, Pause, SaveResult, Why, AUTOSAVE_MS};
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_store::OnDisk;
use org_view::Local;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MANUAL: Option<&str> = Some(r#"{"autosave":false}"#);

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

/// A root holding `a.org` with `bytes` (and `sub/b.org`), `a.org` open. `settings` is the content of `settings.json`.
fn build(cx: &mut TestAppContext, settings: Option<&str>, bytes: &[u8]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), bytes);
    put(&root.path().join("sub/b.org"), b"* B\n");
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
    // Focus listeners run only in an active window.
    cx.update_window(win, |_, window, _| window.activate_window()).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn path(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }
    fn disk(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.path(rel)).unwrap()
    }
    /// Splits the focused view of `a.org` to the right and returns both views; the first keeps focus.
    fn split(&self, cx: &mut TestAppContext) -> (Entity<OrgEditor>, Entity<OrgEditor>) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.split_pane(SplitDir::Right, window, cx))).unwrap();
        cx.run_until_parked();
        let p = self.path("a.org");
        let v: Vec<Entity<OrgEditor>> =
            self.ws.read_with(cx, |w, cx| w.views_of(&p, cx).iter().map(|t| t.read(cx).editor().cloned().expect("editor")).collect());
        assert_eq!(v.len(), 2, "two views of a.org");
        (v[0].clone(), v[1].clone())
    }
    fn assert_active(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        let active = self.ws.read_with(cx, |w, _| w.editor().map(|e| e.entity_id()));
        assert_eq!(active, Some(ed.entity_id()), "that view is the active one");
    }
    fn focus(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        self.assert_active(ed, cx);
    }
    /// A watcher event for `a.org`, and focus moves to `to` before the check's answer arrives.
    fn check_while_focus_moves(&self, to: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| {
            ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
            let h = to.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        self.assert_active(to, cx);
    }
    fn watcher_event(&self, rel: &str, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.file_changed(Path::new(rel), cx));
        cx.run_until_parked();
    }
    fn type_x(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> bool {
        let done = ed.update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx)
        });
        cx.run_until_parked();
        done
    }
    fn command(&self, id: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    fn save(&self, rel: &str, why: Why, cx: &mut TestAppContext) -> SaveResult {
        let p = self.path(rel);
        let t = self.ws.update(cx, |w, cx| w.save_file(&p, why, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(t)
    }
    fn wait(&self, ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    fn pause(&self, rel: &str, cx: &mut TestAppContext) -> Option<Pause> {
        let p = self.path(rel);
        self.ws.read_with(cx, |w, _| w.file_state(&p).expect("file state").pause.clone())
    }
    /// The bar shown with the active view.
    fn bar(&self, cx: &mut TestAppContext) -> Option<en_app::file_bar::FileBar> {
        self.ws.read_with(cx, |w, cx| w.file_bar(cx))
    }
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn labels(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.panels_for_test(cx).iter().map(|p| p.read(cx).label(cx)).collect())
    }
    fn tabs(&self, cx: &mut TestAppContext) -> Vec<PathBuf> {
        self.ws.read_with(cx, |w, cx| w.tab_paths(cx))
    }
}

fn text(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

/// This view's fold state of heading `i`.
fn fold_of(ed: &Entity<OrgEditor>, i: usize, cx: &mut TestAppContext) -> Local {
    ed.read_with(cx, |e, _| e.view().head_folds(i..i + 1)[0].local)
}

#[gpui_kit::test]
fn conflict_pauses_both_views(cx: &mut TestAppContext) {
    let fx = build(cx, MANUAL, b"* A\n");
    let (a, b) = fx.split(cx);
    fx.type_x(&a, cx);
    fx.focus(&a, cx);
    put(&fx.path("a.org"), b"* external\n");
    // Focus moving to the other view must not lose the check's answer.
    fx.check_while_focus_moves(&b, cx);
    let pause = fx.pause("a.org", cx);
    assert!(matches!(pause, Some(Pause::Conflict(OnDisk::Changed(_)))), "{pause:?}");

    let before = writes();
    for ed in [&b, &a] {
        fx.focus(ed, cx);
        assert!(fx.bar(cx).expect("bar on this view").text.contains("changed on disk"));
        fx.command("app::save", cx);
        assert_eq!(fx.save("a.org", Why::Command, cx), SaveResult::Paused);
    }
    assert_eq!(writes(), before);
    assert_eq!(fx.disk("a.org"), b"* external\n");

    // Keep mine from pane 2 adopts the version the bar was raised for: the open-time one would conflict again.
    fx.focus(&b, cx);
    fx.command("app::keep_mine", cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), b"x* A\n");
    assert_eq!(fx.pause("a.org", cx), None);
    assert!(fx.bar(cx).is_none());
    let labels = fx.labels(cx);
    assert!(labels.len() == 2 && labels.iter().all(|l| !l.contains('•')), "{labels:?}");
}

#[gpui_kit::test]
fn clean_reload_updates_both_views_keeps_each_fold(cx: &mut TestAppContext) {
    let fx = build(cx, None, b"#+STARTUP: showall\n* A\nbody a\n* B\nbody b\n");
    let (a, b) = fx.split(cx);
    a.update(cx, |e, cx| e.fold_heads(0..1, cx));
    b.update(cx, |e, cx| e.fold_heads(1..2, cx));
    cx.run_until_parked();
    fx.focus(&a, cx);
    let new = "#+STARTUP: showall\n* A\nnew a\n* B\nnew b\n";
    put(&fx.path("a.org"), new.as_bytes());
    fx.check_while_focus_moves(&b, cx);

    assert_eq!(text(&a, cx), new);
    assert_eq!(text(&b, cx), new);
    assert_eq!(fold_of(&a, 0, cx), Local::Folded);
    assert_ne!(fold_of(&a, 1, cx), Local::Folded);
    assert_ne!(fold_of(&b, 0, cx), Local::Folded);
    assert_eq!(fold_of(&b, 1, cx), Local::Folded);
    assert_eq!(fx.echo(cx).as_deref(), Some("Reloaded a.org from disk"));
    assert_eq!(fx.pause("a.org", cx), None);
}

#[gpui_kit::test]
fn lock_blocks_saves_from_both_views(cx: &mut TestAppContext) {
    let fx = build(cx, None, b"* A\n");
    std::os::unix::fs::symlink("user@box.4242:1700000000", fx.path(".#a.org")).unwrap(); // gate: allowed
    let p = fx.path("a.org");
    fx.ws.update(cx, |w, cx| w.check_lock(&p, cx));
    cx.run_until_parked();
    let (a, b) = fx.split(cx);
    let before = writes();
    fx.type_x(&b, cx);
    fx.wait(AUTOSAVE_MS, cx);
    for ed in [&a, &b] {
        fx.focus(ed, cx);
        assert!(fx.bar(cx).expect("banner on this view").text.contains("is locked by"));
        fx.command("app::save", cx);
        assert_eq!(fx.save("a.org", Why::Command, cx), SaveResult::Paused);
    }
    assert_eq!(writes(), before);
    assert_eq!(fx.disk("a.org"), b"* A\n");
    assert_eq!(fx.pause("a.org", cx), Some(Pause::Locked));

    fx.focus(&b, cx);
    fx.command("app::save_anyway", cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), b"x* A\n");
}

#[gpui_kit::test]
fn lossy_file_read_only_in_both_views(cx: &mut TestAppContext) {
    let bytes: &[u8] = b"* A \xff\n";
    let fx = build(cx, None, bytes);
    let (a, b) = fx.split(cx);
    let shown = text(&a, cx);
    let before = writes();
    for ed in [&b, &a] {
        fx.focus(ed, cx);
        assert!(fx.ws.read_with(cx, |w, _| w.lossy_bar().is_some_and(|s| s.starts_with("Not UTF-8: a.org"))), "bar on this view");
        assert!(!fx.type_x(ed, cx), "typing is refused");
        assert_eq!(fx.echo(cx).as_deref(), Some("Buffer is read-only"));
        let r = fx.save("a.org", Why::Command, cx);
        assert!(matches!(r, SaveResult::Refused(_)), "{r:?}");
    }
    assert_eq!(text(&a, cx), shown);
    assert_eq!(text(&b, cx), shown);
    assert_eq!(writes(), before);
    assert_eq!(fx.disk("a.org"), bytes);
}

#[gpui_kit::test]
fn moved_file_both_views_follow(cx: &mut TestAppContext) {
    let fx = build(cx, MANUAL, b"* A\n");
    let (a, b) = fx.split(cx);
    fx.focus(&b, cx);
    let (old, new, dir) = (fx.path("a.org"), fx.path("sub/a.org"), fx.path("sub"));
    fx.ws.update(cx, |w, cx| w.move_file_to(&old, &dir, cx));
    cx.run_until_parked();
    assert_eq!(fx.tabs(cx), vec![new.clone(), new.clone()]);
    fx.watcher_event("a.org", cx);
    fx.watcher_event("sub/a.org", cx);
    for ed in [&a, &b] {
        fx.focus(ed, cx);
        assert_eq!(ed.read_with(cx, |e, cx| e.path(cx).cloned()), Some(new.clone()));
        assert!(fx.bar(cx).is_none(), "no deleted bar after a move");
    }
    fx.type_x(&a, cx);
    fx.command("app::save", cx);
    assert_eq!(fx.disk("sub/a.org"), b"x* A\n");
    assert!(!old.exists());

    // Deleted on disk: the bar is on every view, and its "Close tab" closes every view of the file.
    std::fs::remove_file(&new).unwrap(); // gate: allowed
    fx.watcher_event("sub/a.org", cx);
    for ed in [&b, &a] {
        fx.focus(ed, cx);
        assert_eq!(fx.bar(cx).expect("bar on this view").text, "a.org was deleted on disk");
    }
    let close = fx.bar(cx).unwrap().actions.into_iter().find(|x| x.label == "Close tab").expect("Close tab").command;
    fx.command(close, cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(fx.tabs(cx), Vec::<PathBuf>::new(), "every view of the deleted file is closed");
    assert!(!new.exists(), "closing writes nothing back");
}
