use en_app::sidebar_rows::RowKind;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext};
use std::path::Path;

const D: &str = "pre\n* A\na body\n:LOGBOOK:\nx\n:END:\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

/// A workspace over a root holding only `t.org` = D; nothing opened, sidebar fully expanded.
fn open_t(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), D.as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.expand_all(cx));
    // Let the fold motion end: rows grown from nothing are clipped until then.
    cx.executor().advance_clock(std::time::Duration::from_millis(en_app::fold_anim::DURATION_MS + 50));
    cx.run_until_parked();
    (win, ws, root, data)
}

fn row_ix(cx: &TestAppContext, ws: &Entity<Workspace>, label: &str) -> usize {
    ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| r.label == label)).unwrap_or_else(|| panic!("{label} in the sidebar"))
}

fn click_icon(cx: &mut TestAppContext, win: AnyWindowHandle, ix: usize) {
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.run_until_parked();
    let sel: &'static str = Box::leak(format!("sidebar-narrow-{ix}").into_boxed_str());
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn narrow_icon_narrows_to_heading(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx);
    let ix = row_ix(cx, &ws, "A1");
    // The file is not open yet: the narrow waits for the editor through the pending jump.
    click_icon(cx, win, ix);
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("file opened");
    let sub = D.find("** A1").unwrap()..D.find("** A2").unwrap();
    assert_eq!(ed.read_with(cx, |e, _| e.view().narrowed()), Some(sub));
    // The default fold (OVERVIEW) keeps A1's children folded, so the subtree shows as its one heading row,
    // line 6 of the file, and no row of the rest of the file.
    let lines: Vec<usize> = ed.read_with(cx, |e, _| e.view().rows().iter().map(|r| r.line).collect());
    assert_eq!(lines, vec![6]);
    assert_eq!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)).as_deref(), Some("A1"));
}

#[gpui_kit::test]
fn file_icon_widens(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx);
    click_icon(cx, win, row_ix(cx, &ws, "A1"));
    assert!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)).is_some());
    let file = ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| matches!(r.kind, RowKind::File { .. }))).unwrap();
    click_icon(cx, win, file);
    assert_eq!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)), None);
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    assert_eq!(ed.read_with(cx, |e, _| e.view().narrowed()), None);
}

#[gpui_kit::test]
fn icon_click_does_not_toggle_fold(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx);
    let ix = row_ix(cx, &ws, "A");
    assert!(ws.read_with(cx, |w, _| w.sidebar_rows()[ix].has_children));
    let open_before = ws.read_with(cx, |w, _| w.sidebar_open().clone());
    let labels_before: Vec<String> = ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect());
    click_icon(cx, win, ix);
    assert_eq!(ws.read_with(cx, |w, _| w.sidebar_open().clone()), open_before);
    let labels_after: Vec<String> = ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect());
    assert_eq!(labels_after, labels_before);
    // The press did not fall through to the row: nothing jumped, only the narrow ran.
    assert!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)).is_some());
}
