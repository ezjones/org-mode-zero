use en_app::outline_move::{set_after_target_applied, write_log, DestRef, HeadingRef, MoveOutcome, Via};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};
use std::cell::RefCell;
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


fn type_into(fx: &Fx, cx: &mut TestAppContext, rel: &str, s: &str) {
    fx.ed_of(cx, rel).update(cx, |e, cx| {
        e.insert_at_point(s, cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn both_open_source_removal_waits_for_target_save(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org", "b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    let seen: Rc<RefCell<Option<(String, String)>>> = Rc::default();
    let (s2, c2, ap, bp) = (seen.clone(), cx.clone(), fx.ws.clone(), fx.path("a.org"));
    set_after_target_applied(Rc::new(move |_| {
        let ed = ap.read_with(&c2, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(bp.as_path())).and_then(|p| p.read(cx).editor().cloned())).unwrap();
        let buf = ed.read_with(&c2, |e, cx| e.text(cx).to_string());
        *s2.borrow_mut() = Some((buf, std::fs::read_to_string(&bp).unwrap()));
    }));
    let task = fx.ws.update(cx, |w, cx| w.move_heading(x, DestRef::Into(t), cx));
    assert_eq!(fx.buf(cx, "a.org"), "* X\n* Y\n", "straight after move_heading returns, S is untouched");
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), MoveOutcome::Moved);
    assert_eq!(seen.borrow().clone(), Some(("* X\n* Y\n".to_string(), "* X\n* Y\n".to_string())), "S untouched while T saves");
    assert_eq!(write_log(), vec![(fx.path("b.org"), Via::Buffer), (fx.path("a.org"), Via::Buffer)]);
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* Y\n".into(), "* T\n** X\n".into()));
    assert_eq!((fx.buf(cx, "a.org"), fx.buf(cx, "b.org")), ("* Y\n".into(), "* T\n** X\n".into()));
    assert!(!fx.dirty(cx, "a.org") && !fx.dirty(cx, "b.org"));
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved X to b.org"));
}

#[gpui_kit::test]
fn open_target_save_fails_open_source_untouched(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("dst/b.org", "* T\n")], &["a.org", "dst/b.org"]);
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
    assert_eq!(fx.buf(cx, "a.org"), "* X\n* Y\n");
    assert_eq!(fx.disk("a.org"), "* X\n* Y\n");
    assert_eq!(fx.buf(cx, "dst/b.org"), "* T\n** X\n");
    assert_eq!(fx.disk("dst/b.org"), "* T\n");
}

#[gpui_kit::test]
fn typing_in_source_during_target_save_duplicates(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org", "b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    let (c2, ed) = (cx.clone(), fx.ed_of(cx, "a.org"));
    set_after_target_applied(Rc::new(move |_| {
        let mut c = c2.clone();
        ed.update(&mut c, |e, cx| {
            e.insert_at_point("zz", cx);
        });
    }));
    match fx.mv(cx, x, DestRef::Into(t)) {
        MoveOutcome::Duplicated(m) => {
            assert!(m.starts_with("X is now in both b.org and a.org: a.org was not saved ("), "{m}");
            assert_eq!(fx.echo(cx).as_deref(), Some(m.as_str()));
        }
        other => panic!("{other:?}"),
    }
    let a = fx.buf(cx, "a.org");
    assert!(a.contains("zz") && a.contains("* X"), "{a}");
    assert_eq!(fx.disk("b.org"), "* T\n** X\n");
}

#[gpui_kit::test]
fn also_saved_note(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org", "b.org"]);
    type_into(&fx, cx, "b.org", "# note\n");
    assert!(fx.dirty(cx, "b.org"));
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved X to b.org (also saved other changes in b.org)"));
    assert_eq!(fx.disk("b.org"), "# note\n* T\n** X\n");
}

#[gpui_kit::test]
fn autosave_off_still_saves_both(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org", "b.org"]);
    let (ws, win) = (fx.ws.clone(), fx.win);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("autosave", "false", window, cx))).unwrap().unwrap();
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* Y\n".into(), "* T\n** X\n".into()));
    assert!(!fx.dirty(cx, "a.org") && !fx.dirty(cx, "b.org"));
}

#[gpui_kit::test]
fn undo_arrival_keeps_subtree(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &["a.org", "b.org"]);
    let (x, t) = (fx.head(cx, "a.org", "X"), fx.head(cx, "b.org", "T"));
    assert_eq!(fx.mv(cx, x, DestRef::Into(t)), MoveOutcome::Moved);
    let paste = fx.ws.read_with(cx, |w, _| en_ext::key_label(w.preset(), "editor::paste")).expect("paste key");
    fx.open(cx, "b.org");
    let ed = fx.ed_of(cx, "b.org");
    cx.update_window(fx.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "b.org"), "* T\n", "the arrival is undone");
    assert_eq!(fx.echo(cx), Some(format!("Undo removed X, which was moved here from a.org; it is on the kill ring ({paste})")));
    assert_eq!((fx.buf(cx, "a.org"), fx.disk("a.org")), ("* Y\n".into(), "* Y\n".into()), "a.org is unchanged by the undo");
    cx.simulate_keystrokes(fx.win, "ctrl-y");
    cx.run_until_parked();
    assert!(fx.buf(cx, "b.org").contains("** X\n"), "{}", fx.buf(cx, "b.org"));
}
