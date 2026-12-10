use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};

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

fn build(cx: &mut TestAppContext, text: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("x.org"), text);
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
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("x.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ed(cx);
    cx.update_window(win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.expand_all(cx));
    cx.run_until_parked();
    fx
}

impl Fx {
    fn path(&self) -> PathBuf {
        self.root.path().join("x.org")
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn labels(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect())
    }
}

#[gpui_kit::test]
fn sidebar_follows_move_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n");
    let before = fx.labels(cx);
    let (a, b) = (before.iter().position(|l| l == "A"), before.iter().position(|l| l == "B"));
    assert!(a < b && a.is_some(), "{before:?}");
    fx.ed(cx).update(cx, |e, cx| e.set_point(0, cx));
    fx.keys(cx, "alt-down");
    assert_eq!(fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string()), "* B\n* A\n");
    let after = fx.labels(cx);
    let (a, b) = (after.iter().position(|l| l == "A"), after.iter().position(|l| l == "B"));
    assert!(b < a && b.is_some(), "{after:?}");
}

#[gpui_kit::test]
fn indexed_version_tracks_buffer(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n");
    fx.ed(cx).update(cx, |e, cx| e.set_point(0, cx));
    fx.keys(cx, "alt-down");
    let v = fx.ed(cx).read_with(cx, |e, cx| e.version(cx));
    let p = fx.path();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.indexed_version(&p)), Some(v));
}

#[gpui_kit::test]
fn index_rebuild_resets_indexed_version(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n");
    // A dirty buffer whose text differs from the disk.
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("* Z\n", cx);
    });
    cx.run_until_parked();
    let p = fx.path();
    // The index is read from disk again (as a `todo_keywords` change does).
    let opts = org_index::IndexOptions { root: fx.root.path().to_path_buf(), cache_dir: None, defaults: Default::default(), plain_stamps: false };
    let (index, _) = org_index::Index::open(&opts).unwrap();
    fx.ws.update(cx, |w, cx| w.index_done(Ok(index), cx));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.indexed_version(&p)), None);
    cx.run_until_parked();
    let v = fx.ed(cx).read_with(cx, |e, cx| e.version(cx));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.indexed_version(&p)), Some(v));
    let heads: Vec<String> = fx.ws.read_with(cx, |w, _| {
        w.index_for_test().unwrap().files.values().flat_map(|f| f.headings.iter().map(|h| h.title.clone())).collect()
    });
    assert_eq!(heads, ["Z", "A", "B"]);
}
