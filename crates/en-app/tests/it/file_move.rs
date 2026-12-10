use en_app::minibuffer::MbRow;
use en_app::saving::{SaveResult, Why, AUTOSAVE_MS};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

const A: &str = "* Hello zebra\n:PROPERTIES:\n:ID: abc-1\n:END:\n** Child\n";

/// A root holding `files`; `open` are opened in order (the last is active, with focus in its editor).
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
    let fx = Fx { win, ws, root, _data: data };
    cx.run_until_parked();
    for n in open {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    if !open.is_empty() {
        let ed = fx.ed(cx);
        cx.update_window(win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fx
}

impl Fx {
    fn p(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn disk(&self, rel: &str) -> String {
        std::fs::read_to_string(self.p(rel)).unwrap()
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn mv(&self, cx: &mut TestAppContext, from: &str, to_dir: &str) {
        let (f, d) = (self.p(from), if to_dir.is_empty() { self.root.path().to_path_buf() } else { self.p(to_dir) });
        self.ws.update(cx, |w, cx| w.move_file_to(&f, &d, cx));
        cx.run_until_parked();
    }
    fn type_x(&self, cx: &mut TestAppContext) {
        self.ed(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
    }
    fn tabs(&self, cx: &TestAppContext) -> Vec<PathBuf> {
        self.ws.read_with(cx, |w, cx| w.tab_paths(cx))
    }
    fn expect(&self, cx: &TestAppContext, rel: &str) -> org_store::Expect {
        let p = self.p(rel);
        self.ws.read_with(cx, |w, _| w.file_state(&p).expect("file state").expect.clone())
    }
}

#[gpui_kit::test]
fn moves_closed_file_and_index(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &[]);
    fx.mv(cx, "a.org", "sub");
    assert_eq!(fx.disk("sub/a.org"), A);
    assert!(!fx.p("a.org").exists());
    fx.ws.read_with(cx, |w, _| {
        let ix = w.index_for_test().expect("index");
        assert!(ix.files.contains_key(Path::new("sub/a.org")));
        assert!(!ix.files.contains_key(Path::new("a.org")));
        assert_eq!(ix.resolve_id("abc-1").map(|l| l.rel_path.clone()), Some(PathBuf::from("sub/a.org")));
        let hits = en_search::text::query(w.corpus().expect("corpus"), "zebra", 10);
        assert_eq!(hits.iter().map(|h| h.rel.clone()).collect::<Vec<_>>(), vec![PathBuf::from("sub/a.org")]);
    });
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved a.org to sub/"));
}

#[gpui_kit::test]
fn refuses_existing_name(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/a.org", "* Other\n")], &[]);
    fx.mv(cx, "a.org", "sub");
    assert_eq!(fx.echo(cx).as_deref(), Some("sub/a.org already exists; nothing was moved"));
    assert_eq!(fx.disk("a.org"), A);
    assert_eq!(fx.disk("sub/a.org"), "* Other\n");
}

#[gpui_kit::test]
fn refuses_locked(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &[]);
    std::os::unix::fs::symlink("user@box.4242:1700000000", fx.p(".#a.org")).unwrap(); // gate: allowed
    fx.mv(cx, "a.org", "sub");
    assert_eq!(fx.echo(cx).as_deref(), Some("a.org is being edited in Emacs; nothing was moved"));
    assert_eq!(fx.disk("a.org"), A);
    assert!(!fx.p("sub/a.org").exists());
}

#[gpui_kit::test]
fn open_tab_saves_to_new_path(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &["a.org"]);
    fx.type_x(cx);
    let before = fx.expect(cx, "a.org");
    fx.mv(cx, "a.org", "sub");
    assert_eq!(fx.tabs(cx), vec![fx.p("sub/a.org")]);
    assert_eq!(fx.expect(cx, "sub/a.org"), before);
    assert!(fx.ws.read_with(cx, |w, _| w.file_state(&fx.p("a.org")).is_none()));
    fx.keys(cx, "alt-s");
    assert_eq!(fx.disk("sub/a.org"), format!("x{A}"));
    assert!(!fx.p("a.org").exists());
}

#[gpui_kit::test]
fn autosave_during_move_waits(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &["a.org"]);
    fx.type_x(cx);
    let (old, dir) = (fx.p("a.org"), fx.p("sub"));
    let t = fx.ws.update(cx, |w, cx| {
        w.move_file_to(&old, &dir, cx);
        w.save_file(&old, Why::Autosave, cx)
    });
    assert_eq!(cx.foreground_executor().block_test(t), SaveResult::Paused);
    cx.run_until_parked();
    assert_eq!(fx.disk("sub/a.org"), format!("x{A}"));
    assert!(!fx.p("a.org").exists());
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    let st = fx.ws.read_with(cx, |w, _| w.file_state(&fx.p("sub/a.org")).cloned().unwrap());
    assert!(st.pause.is_none() && !st.moving);
}

#[gpui_kit::test]
fn idle_timer_saves_new_path(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &["a.org"]);
    fx.type_x(cx);
    fx.mv(cx, "a.org", "sub");
    cx.executor().advance_clock(Duration::from_millis(AUTOSAVE_MS + 1));
    cx.run_until_parked();
    assert_eq!(fx.disk("sub/a.org"), format!("x{A}"));
    assert!(!fx.p("a.org").exists());
}

#[gpui_kit::test]
fn move_open_file_no_deleted_bar(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &["a.org"]);
    fx.mv(cx, "a.org", "sub");
    let old = fx.p("a.org");
    fx.ws.update(cx, |w, cx| {
        w.check_file(&old, true, cx);
        w.file_changed(Path::new("a.org"), cx);
        w.file_changed(Path::new("sub/a.org"), cx);
    });
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, cx| w.file_bar(cx)).is_none());
    assert_eq!(fx.tabs(cx), vec![fx.p("sub/a.org")]);
    assert!(fx.ws.read_with(cx, |w, _| w.file_state(&fx.p("sub/a.org")).unwrap().pause.is_none()));
}

#[gpui_kit::test]
fn dirty_tab_stays_dirty(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &["a.org"]);
    fx.type_x(cx);
    fx.mv(cx, "a.org", "sub");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.tab_titles(cx)), vec!["a.org \u{2022}".to_string()]);
    let ed = fx.ed(cx);
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx) && e.can_undo(cx)));
    ed.update(cx, |e, cx| e.undo(cx));
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), A);
}

#[gpui_kit::test]
fn nav_back_goes_to_new_path(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("b.org", "* B\n"), ("sub/c.org", "* C\n")], &["a.org", "b.org"]);
    fx.mv(cx, "a.org", "sub");
    assert!(fx.ws.read_with(cx, |w, _| w.can_go_back()));
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.go_back(window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), Some(fx.p("sub/a.org")));
    assert_eq!(fx.tabs(cx).len(), 2, "{:?}", fx.tabs(cx));
}

#[gpui_kit::test]
fn sidebar_open_state_follows(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &[]);
    fx.ws.update(cx, |w, cx| w.expand_all(cx));
    cx.run_until_parked();
    let open = fx.ws.read_with(cx, |w, _| w.sidebar_open().clone());
    assert!(open.contains("file:a.org") && open.contains("h:a.org:0"), "{open:?}");
    fx.mv(cx, "a.org", "sub");
    let open = fx.ws.read_with(cx, |w, _| w.sidebar_open().clone());
    assert!(open.contains("file:sub/a.org") && open.contains("h:sub/a.org:0"), "{open:?}");
    assert!(!open.iter().any(|k| k == "file:a.org" || k.starts_with("h:a.org:")), "{open:?}");
    let rows = fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| (r.key.clone(), r.open)).collect::<Vec<_>>());
    assert!(rows.contains(&("file:sub/a.org".to_string(), true)), "{rows:?}");
}

#[gpui_kit::test]
fn m_x_move_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")], &["a.org"]);
    fx.keys(cx, "alt-x");
    cx.simulate_input(fx.win, "move-file");
    cx.run_until_parked();
    fx.keys(cx, "enter");
    let mb = fx.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("folder prompt");
    let rows = mb.read_with(cx, |m, _| m.drawn_rows());
    let cands: Vec<String> = rows.into_iter().filter_map(|r| if let MbRow::Cand { text, .. } = r { Some(text) } else { None }).collect();
    assert!(cands.iter().any(|c| c == "sub/") && cands.iter().any(|c| c == "./"), "{cands:?}");
    cx.simulate_input(fx.win, "sub/");
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    fx.keys(cx, "enter");
    assert_eq!(fx.disk("sub/a.org"), A);
    assert!(!fx.p("a.org").exists());
    assert_eq!(fx.tabs(cx), vec![fx.p("sub/a.org")]);
}
