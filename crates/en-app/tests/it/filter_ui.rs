use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, Focusable as _, TestAppContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* TODO fix\n* DONE other\n* plain\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    (win, ws, root, data)
}

fn labels(cx: &TestAppContext, ws: &Entity<Workspace>) -> Vec<String> {
    ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect())
}

#[gpui_kit::test]
fn escape_clears_filter_and_chips(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    let chips = ws.read_with(cx, |w, _| w.chips().iter().map(|c| c.keyword.clone()).collect::<Vec<_>>());
    assert_eq!(chips, ["TODO", "DONE"]);
    let input = ws.read_with(cx, |w, _| w.filter_input().clone());
    cx.update_window(win, |_, window, cx| {
        input.update(cx, |i, cx| i.set_value("fix", window, cx));
        let h = input.read(cx).focus_handle(cx);
        h.focus(window, cx);
        ws.update(cx, |w, cx| w.toggle_chip("TODO", cx));
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(labels(cx, &ws), ["t.org", "fix"]);
    assert!(ws.read_with(cx, |w, _| w.filter_chips_on().contains("TODO")));
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(input.read_with(&vcx, |i, _| i.value().to_string()), "");
    assert!(ws.read_with(&vcx, |w, _| w.filter_chips_on().is_empty()));
    assert_eq!(labels(&vcx, &ws), ["t.org"]);
}
