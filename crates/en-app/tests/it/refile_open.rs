use en_app::outline_move::{set_before_door_write, write_log, DestRef, HeadingRef, MoveOutcome, Via};
use en_app::saving::{writes, Pause};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_store::OnDisk;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    ws: Entity<Workspace>,
    win: AnyWindowHandle,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &str)], open: &[&str]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { ws, win: win.into(), root, _data: data };
    cx.run_until_parked();
    for n in open {
        fx.open(cx, n);
    }
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, n: &str) {
        let ws = self.ws.clone();
        let n = n.to_string();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> String {
        std::fs::read_to_string(self.path(n)).unwrap()
    }
    fn ed_of(&self, cx: &TestAppContext, rel: &str) -> Entity<en_editor::OrgEditor> {
        let full = self.path(rel);
        self.ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor")
    }
    fn buf(&self, cx: &TestAppContext, rel: &str) -> String {
        self.ed_of(cx, rel).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn dirty(&self, cx: &TestAppContext, rel: &str) -> bool {
        self.ed_of(cx, rel).read_with(cx, |e, cx| e.is_dirty(cx))
    }
    fn head(&self, cx: &mut TestAppContext, rel: &str, title: &str) -> HeadingRef {
        let full = self.path(rel);
        let open = self.ws.read_with(cx, |w, cx| w.tab_paths(cx).contains(&full));
        if open {
            let idx = self.ed_of(cx, rel).read_with(cx, |e, cx| {
                let d = e.document(cx);
                d.outline.headlines.iter().position(|h| &d.text[h.title.clone()] == title)
            });
            self.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&full, idx.expect("heading"), cx)).expect("buffer ref")
        } else {
            let offset = self
                .ws
                .read_with(cx, |w, _| w.index_for_test().and_then(|ix| ix.files.get(Path::new(rel)).and_then(|f| f.headings.iter().find(|h| h.title == title).map(|h| h.offset))))
                .expect("heading in index");
            self.ws.read_with(cx, |w, cx| w.indexed_heading_ref(Path::new(rel), offset, cx)).expect("indexed ref")
        }
    }
    fn mv(&self, cx: &mut TestAppContext, from: HeadingRef, to: DestRef) -> MoveOutcome {
        let t = self.ws.update(cx, |w, cx| w.move_heading(from, to, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(t)
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}

#[gpui_kit::test]
fn open_source_closed_target(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert_eq!(fx.disk("b.org"), "* T\n** X\n");
    assert_eq!(fx.buf(cx, "a.org"), "* Y\n");
    assert_eq!(fx.disk("a.org"), "* Y\n");
    assert!(!fx.dirty(cx, "a.org"), "saved, no bullet");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved X to b.org"));
    fx.ed_of(cx, "a.org").update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.buf(cx, "a.org"), "* X\n* Y\n", "one undo puts X back: a duplicate");
    assert_eq!(fx.disk("b.org"), "* T\n** X\n");
}

#[gpui_kit::test]
fn open_target_closed_source(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\nbody\n* Y\n"), ("b.org", "* T\n")], &["b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert_eq!(fx.buf(cx, "b.org"), "* T\n** X\nbody\n");
    assert_eq!(fx.disk("b.org"), "* T\n** X\nbody\n");
    assert!(!fx.dirty(cx, "b.org"));
    assert_eq!(fx.disk("a.org"), "* Y\n");
    assert_eq!(write_log(), vec![(fx.path("b.org"), Via::Buffer), (fx.path("a.org"), Via::Door)]);
    let folded = fx.ed_of(cx, "b.org").read_with(cx, |e, _| e.view().head_folds(1..2));
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].local, org_view::Local::Folded, "the arrival is folded");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved X to b.org"));
}

#[gpui_kit::test]
fn open_target_save_fails_source_untouched(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("dst/b.org", "* T\n")], &["dst/b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "dst/b.org", "T"));
    let dir = fx.path("dst");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap(); // gate: allowed
    let r = fx.mv(cx, x, DestRef::Into(t));
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap(); // gate: allowed
    match r {
        MoveOutcome::Duplicated(m) => {
            assert!(m.starts_with("X is now in b.org (not saved: "), "{m}");
            assert!(m.ends_with(") and still in a.org"), "{m}");
            assert_eq!(fx.echo(cx).as_deref(), Some(m.as_str()));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fx.disk("a.org"), "* X\n* Y\n");
    assert_eq!(fx.buf(cx, "dst/b.org"), "* T\n** X\n");
    assert_eq!(fx.disk("dst/b.org"), "* T\n");
}

#[gpui_kit::test]
fn open_target_paused_refuses_before_any_write(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    let p = fx.path("b.org");
    fx.ws.update(cx, |w, _| w.file_state_mut(&p).expect("state").pause = Some(Pause::Conflict(OnDisk::Missing)));
    let r = fx.mv(cx, x, DestRef::Into(t));
    assert_eq!(r, MoveOutcome::Refused("b.org has unresolved changes on disk; nothing was moved".into()));
    assert_eq!((fx.disk("a.org"), fx.disk("b.org"), fx.buf(cx, "b.org")), ("* X\n* Y\n".into(), "* T\n".into(), "* T\n".to_string()));
    assert!(write_log().is_empty());
}

#[gpui_kit::test]
fn open_source_locked_refuses(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    std::os::unix::fs::symlink("user@box.4242:1700000000", fx.path(".#a.org")).unwrap(); // gate: allowed
    assert!(fx.ws.read_with(cx, |w, _| w.file_state(&fx.path("a.org")).unwrap().lock.is_none()), "cached lock is empty");
    let r = fx.mv(cx, x, DestRef::Into(t));
    assert_eq!(r, MoveOutcome::Refused("a.org is being edited in Emacs; nothing was moved".into()));
    assert_eq!((fx.disk("a.org"), fx.disk("b.org"), fx.buf(cx, "a.org")), ("* X\n* Y\n".into(), "* T\n".into(), "* X\n* Y\n".to_string()));
    assert!(write_log().is_empty());
}

#[gpui_kit::test]
fn tab_opened_during_move_not_door_written(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    let (ws, win, c2) = (fx.ws.clone(), fx.win, cx.clone());
    let b = fx.path("b.org");
    set_before_door_write(Rc::new(move |p| {
        if p == b {
            let mut c = c2.clone();
            c.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("b.org"), window, cx))).unwrap();
        }
    }));
    let r = fx.mv(cx, x, DestRef::Into(t));
    assert_eq!(r, MoveOutcome::Refused("b.org is being opened; try again".into()));
    assert_eq!(fx.disk("b.org"), "* T\n");
    assert_eq!(fx.disk("a.org"), "* X\n* Y\n");
}

#[gpui_kit::test]
fn open_file_never_door_written(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    let before = writes();
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert!(fx.buf(cx, "b.org").contains("** X\n"));
    assert_eq!(writes(), before + 1);
    let log = write_log();
    assert!(log.contains(&(fx.path("b.org"), Via::Buffer)));
    assert!(!log.contains(&(fx.path("b.org"), Via::Door)));
}
