use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn open(cx: &mut TestAppContext, root: &Path, data: &Path) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.to_path_buf()),
        data_dir: Some(data.to_path_buf()),
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                Workspace::build(args, window, cx)
            })
        })
        .expect("open window");
    cx.run_until_parked();
    (win, ws)
}

#[gpui_kit::test]
fn record_choice_saves(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (_win, ws) = open(cx, root.path(), data.path());
    ws.update(cx, |w, cx| w.record_choice("M-x", "widen", cx));
    let text = std::fs::read_to_string(data.path().join("minibuffer-history.json")).unwrap();
    let parsed = en_search::sort::Histories::from_json(&text);
    assert_eq!(parsed.get("M-x").unwrap().recent, ["widen"]);
    let want = ws.read_with(cx, |w, _| w.histories().clone());
    assert_eq!(parsed, want);
    let (_win2, ws2) = open(cx, root.path(), data.path());
    assert_eq!(ws2.read_with(cx, |w, _| w.histories().clone()), want);
}

#[gpui_kit::test]
fn opened_files_are_recent(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\n");
    put(&root.path().join("b.org"), b"* B\n");
    let (win, ws) = open(cx, root.path(), data.path());
    for f in ["a.org", "b.org"] {
        cx.update_window(win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_file(Path::new(f), window, cx))
        })
        .unwrap();
        cx.run_until_parked();
    }
    let recent = ws.read_with(cx, |w, _| w.histories().get("file").unwrap().recent.clone());
    let r = root.path();
    assert_eq!(
        recent,
        [
            r.join("b.org").to_string_lossy(),
            r.join("a.org").to_string_lossy()
        ]
    );
}
