use en_app::saving::Why;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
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
    fn labels(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.update(cx, |w, cx| w.expand_all(cx));
        cx.run_until_parked();
        self.ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect())
    }
}

#[gpui_kit::test]
fn save_refreshes_index_and_corpus(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    assert!(!fx.labels(cx).iter().any(|l| l == "NEW"));
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    ed.update(cx, |e, cx| {
        e.set_point(e.text(cx).len(), cx);
        e.insert_at_point("\n* NEW\n", cx);
    });
    let p = fx.path();
    fx.ws.update(cx, |w, cx| w.save_file(&p, Why::Command, cx).detach());
    cx.run_until_parked();
    assert_eq!(std::fs::read(&p).unwrap(), b"* A\n\n* NEW\n");
    assert!(fx.labels(cx).iter().any(|l| l == "NEW"), "{:?}", fx.labels(cx));
    let hits = fx.ws.read_with(cx, |w, _| en_search::text::query(w.corpus().unwrap(), "NEW", 10).len());
    assert!(hits > 0, "search finds the saved text");
}

#[gpui_kit::test]
fn heading_click_in_dirty_buffer_lands_on_heading(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n* B\n");
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    ed.update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("* Z\n", cx);
    });
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx)));
    fx.labels(cx);
    let ix = fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| r.label == "B")).expect("row B");
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
    cx.run_until_parked();
    let (point, want) = ed.read_with(cx, |e, cx| (e.point(), e.text(cx).find("* B").unwrap()));
    assert_eq!(point, want);
}
