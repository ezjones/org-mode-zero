use en_app::outline_move::{set_before_door_write, DestRef, HeadingRef, MoveOutcome};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// A root holding `files`; the ones in `open` are opened in tabs.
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
    let fx = Fx { ws, root, _data: data };
    cx.run_until_parked();
    for n in open {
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
    /// The reference of the heading of `rel` whose title is `title`, from the index (closed) or the buffer (open).
    fn head(&self, cx: &mut TestAppContext, rel: &str, title: &str) -> HeadingRef {
        let full = self.path(rel);
        let open = self.ws.read_with(cx, |w, cx| w.tab_paths(cx).contains(&full));
        if open {
            let ed = self.ws.read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned())).expect("open editor");
            let idx = ed.read_with(cx, |e, cx| {
                let d = e.document(cx);
                d.outline.headlines.iter().position(|h| &d.text[h.title.clone()] == title)
            });
            let idx = idx.expect("heading in buffer");
            self.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&full, idx, cx)).expect("buffer ref")
        } else {
            let offset = self
                .ws
                .read_with(cx, |w, _| {
                    w.index_for_test().and_then(|ix| ix.files.get(Path::new(rel)).and_then(|f| f.headings.iter().find(|h| h.title == title).map(|h| h.offset)))
                })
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
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
}

#[gpui_kit::test]
fn same_file_open_buffer_one_undo(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &["a.org"]);
    let (b, a) = (fx.head(cx, "a.org", "B"), fx.head(cx, "a.org", "A"));
    assert_eq!(fx.mv(cx, b, DestRef::Before(a)), MoveOutcome::Moved);
    let ed = fx.ed(cx);
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "* B\n* A\n");
    assert_eq!(fx.disk("a.org"), "* A\n* B\n", "unsaved");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved B"));
    ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "* A\n* B\n");
}

#[gpui_kit::test]
fn same_file_closed_moves_on_disk(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &[]);
    let (b, a) = (fx.head(cx, "a.org", "B"), fx.head(cx, "a.org", "A"));
    assert_eq!(fx.mv(cx, b, DestRef::Before(a)), MoveOutcome::Moved);
    assert_eq!(fx.disk("a.org"), "* B\n* A\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved B"));
}

#[gpui_kit::test]
fn same_file_closed_door_write_checks_hash(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &[]);
    let (b, a) = (fx.head(cx, "a.org", "B"), fx.head(cx, "a.org", "A"));
    let p = fx.path("a.org");
    set_before_door_write(Rc::new(move |_| std::fs::write(&p, "* external\n").unwrap())); // gate: allowed
    let r = fx.mv(cx, b, DestRef::Before(a));
    assert_eq!(r, MoveOutcome::Refused("a.org changed on disk; nothing was moved".into()));
    assert_eq!(fx.disk("a.org"), "* external\n");
}

#[gpui_kit::test]
fn closed_to_closed_moves(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n:PROPERTIES:\n:ID: x1\n:END:\n* Y\n"), ("b.org", "* T\n")], &[]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert_eq!(fx.disk("b.org"), "* T\n** X\n:PROPERTIES:\n:ID: x1\n:END:\n");
    assert_eq!(fx.disk("a.org"), "* Y\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved X to b.org"));
    let loc = fx.ws.read_with(cx, |w, _| w.index_for_test().and_then(|ix| ix.resolve_id("x1").cloned())).expect("id");
    assert_eq!(loc.rel_path, Path::new("b.org"));
}

#[gpui_kit::test]
fn closed_source_locked_writes_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &[]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    std::os::unix::fs::symlink("user@box.4242:1700000000", fx.path(".#a.org")).unwrap(); // gate: allowed
    let m = |n: &str| std::fs::metadata(fx.path(n)).unwrap().modified().unwrap();
    let (ma, mb) = (m("a.org"), m("b.org"));
    let r = fx.mv(cx, x, DestRef::Into(t));
    assert_eq!(r, MoveOutcome::Refused("a.org is being edited in Emacs; nothing was moved".into()));
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* X\n* Y\n".to_string(), "* T\n".to_string()));
    assert_eq!((m("a.org"), m("b.org")), (ma, mb));
}

#[gpui_kit::test]
fn closed_source_unwritable_dir_duplicates(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let fx = build(cx, &[("src/a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &[]);
    let (x, t) = (fx.head(cx, "src/a.org", "X"), fx.head(cx, "b.org", "T"));
    let dir = fx.path("src");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap(); // gate: allowed
    let r = fx.mv(cx, x, DestRef::Into(t));
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap(); // gate: allowed
    match r {
        MoveOutcome::Duplicated(m) => {
            assert!(m.starts_with("X is now in both b.org and a.org: a.org was not saved ("), "{m}");
            assert!(m.ends_with(')'), "{m}");
            assert_eq!(fx.echo(cx).as_deref(), Some(m.as_str()));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fx.disk("b.org"), "* T\n** X\n");
    assert_eq!(fx.disk("src/a.org"), "* X\n* Y\n");
}

#[gpui_kit::test]
fn stale_buffer_basis_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &["a.org"]);
    let (b, a) = (fx.head(cx, "a.org", "B"), fx.head(cx, "a.org", "A"));
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("* Z\n", cx);
    });
    let before = ed.read_with(cx, |e, cx| e.text(cx).to_string());
    assert_eq!(fx.mv(cx, b, DestRef::Before(a)), MoveOutcome::Refused("The outline changed; nothing was moved".into()));
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), before);
}

#[gpui_kit::test]
fn disk_changed_since_index_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &[]);
    let (b, a) = (fx.head(cx, "a.org", "B"), fx.head(cx, "a.org", "A"));
    put(&fx.path("a.org"), "* Z\n* A\n* B\n");
    assert_eq!(fx.mv(cx, b, DestRef::Before(a)), MoveOutcome::Refused("a.org changed on disk; nothing was moved".into()));
    assert_eq!(fx.disk("a.org"), "* Z\n* A\n* B\n");
}

#[gpui_kit::test]
fn into_own_subtree_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n** a\n* B\n")], &["a.org"]);
    let (a, sub) = (fx.head(cx, "a.org", "A"), fx.head(cx, "a.org", "a"));
    assert_eq!(fx.mv(cx, a, DestRef::Into(sub)), MoveOutcome::Refused("Cannot refile to position inside the tree or region".into()));
    assert_eq!(fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string()), "* A\n** a\n* B\n");
}

#[gpui_kit::test]
fn crlf_target_takes_crlf(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\r\n")], &[]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert_eq!(fx.disk("b.org"), "* T\r\n** X\r\n");
    assert_eq!(fx.disk("a.org"), "* Y\n");
}
