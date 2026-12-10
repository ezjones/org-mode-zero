use en_app::saving::{Pause, Why};
use en_app::workspace::{Args, Workspace};
use en_editor::actions::CycleLocal;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use org_store::OnDisk;
use org_view::RowKind;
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
    assert!(!args.watch);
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

const RELOADED: &str = "Reloaded a.org from disk";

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
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn pause(&self, cx: &mut TestAppContext) -> Option<Pause> {
        let p = self.path();
        self.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone()))
    }
    fn focus(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.win, cx).deactivate_window();
        cx.run_until_parked();
        cx.update_window(self.win, |_, w, _| w.activate_window()).unwrap();
        cx.run_until_parked();
    }
    fn watcher_event(&self, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
        cx.run_until_parked();
    }
    fn folded_rows(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ed(cx).read_with(cx, |e, cx| {
            let lines = org_view::classify(e.document(cx));
            e.view()
                .rows()
                .iter()
                .filter(|r| r.kind == RowKind::FoldedHeading)
                .map(|r| {
                    let l = lines.lines[r.line];
                    e.text(cx)[l.start..l.end].to_string()
                })
                .collect()
        })
    }
    fn type_x(&self, cx: &mut TestAppContext) {
        self.ed(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
    }
}

#[gpui_kit::test]
fn clean_tab_reloads_on_focus(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    put(&fx.path(), b"* A\n* New\n");
    fx.focus(cx);
    assert_eq!(fx.text(cx), "* A\n* New\n");
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)));
    assert_eq!(fx.echo(cx).as_deref(), Some(RELOADED));
}

#[gpui_kit::test]
fn reload_keeps_folds_by_path(cx: &mut TestAppContext) {
    let fx = build(cx, b"#+STARTUP: showall\n* A\n** A1\n* B\n** B1\n");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| {
        let at = e.text(cx).find("* B").unwrap();
        e.set_point(at, cx);
    });
    let fh = ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(fx.win, |_, w, cx| fh.dispatch_action(&CycleLocal, w, cx)).unwrap();
    assert_eq!(fx.folded_rows(cx), vec!["* B".to_string()]);
    put(&fx.path(), b"#+STARTUP: showall\n* Z\n* A\n** A1\n* B\n** B1\n");
    fx.focus(cx);
    assert!(fx.text(cx).contains("* Z\n"));
    let folded = fx.folded_rows(cx);
    assert!(folded.contains(&"* B".to_string()), "{folded:?}");
    assert!(!folded.contains(&"* A".to_string()), "{folded:?}");
}

#[gpui_kit::test]
fn reload_keeps_point_in_heading(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n* B\ntext\n");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| {
        let at = e.text(cx).find("* B").unwrap() + 2;
        e.set_point(at, cx);
    });
    put(&fx.path(), b"* Z\n* A\n* B\ntext more\n");
    fx.focus(cx);
    let (p, t) = ed.read_with(cx, |e, cx| (e.point(), e.text(cx).to_string()));
    assert_eq!(p, t.find("* B").unwrap() + 2);
}

#[gpui_kit::test]
fn reload_keeps_narrowing(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n* B\nbody\n");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    assert!(ed.read_with(cx, |e, _| e.view().narrowed().is_some()));
    put(&fx.path(), b"* A\n* B\nbody changed\n");
    fx.focus(cx);
    let (range, t) = ed.read_with(cx, |e, cx| (e.view().narrowed(), e.text(cx).to_string()));
    let range = range.expect("still narrowed");
    assert_eq!(&t[range], "* B\nbody changed\n");
}

#[gpui_kit::test]
fn own_save_echo_ignored(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    let p = fx.path();
    fx.ws.update(cx, |w, cx| w.save_file(&p, Why::Command, cx).detach());
    cx.run_until_parked();
    fx.watcher_event(cx);
    assert_ne!(fx.echo(cx).as_deref(), Some(RELOADED));
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn watcher_event_reloads(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    put(&fx.path(), b"* A\n* From Emacs\n");
    fx.watcher_event(cx);
    assert_eq!(fx.text(cx), "* A\n* From Emacs\n");
    assert_eq!(fx.echo(cx).as_deref(), Some(RELOADED));
}

#[gpui_kit::test]
fn dirty_tab_conflicts_instead_of_reloading(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    put(&fx.path(), b"* external\n");
    fx.focus(cx);
    assert!(fx.text(cx).starts_with('x'));
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* external\n");
}

#[gpui_kit::test]
fn conflict_pause_keeps_its_version(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    put(&fx.path(), b"* first external\n");
    fx.focus(cx);
    let first = match fx.pause(cx) {
        Some(Pause::Conflict(OnDisk::Changed(l))) => l.disk,
        other => panic!("{other:?}"),
    };
    put(&fx.path(), b"* second external version\n");
    fx.watcher_event(cx);
    match fx.pause(cx) {
        Some(Pause::Conflict(OnDisk::Changed(l))) => assert_eq!(l.disk, first),
        other => panic!("{other:?}"),
    }
}

#[gpui_kit::test]
fn deleted_file_is_a_conflict(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Missing)));
    assert_eq!(fx.text(cx), "* A\n");
}

#[gpui_kit::test]
fn deleted_then_back_reloads_clean_tab(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Missing)));
    put(&fx.path(), b"* Back again\n");
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), None);
    assert_eq!(fx.text(cx), "* Back again\n");
}

#[gpui_kit::test]
fn external_non_utf8_becomes_read_only(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    put(&fx.path(), b"* A\n\xff\xfe bad\n");
    fx.watcher_event(cx);
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.read_only(cx)));
    assert!(fx.ws.read_with(cx, |w, _| w.lossy_bar().is_some()));
}
