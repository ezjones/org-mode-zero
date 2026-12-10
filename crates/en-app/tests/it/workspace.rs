use en_app::fold_anim::DURATION_MS;
use en_app::sidebar_rows::RowKind;
use en_app::open::read_document;
use en_app::workspace::{parse_args, Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn fixture() -> (tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\nbody\n");
    put(&root.path().join("d/b.org"), b"#+TITLE: Bee\n* B\n");
    put(&root.path().join("d/e/c.org"), b"* C\n");
    (root, tempfile::tempdir().unwrap())
}

fn open(cx: &mut TestAppContext, args: Args) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let (win, ws) = cx
        .update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                Workspace::build(args, window, cx)
            })
        })
        .expect("open window");
    (win, ws)
}

fn args(root: &Path, data: &Path) -> Args {
    Args { root: Some(root.to_path_buf()), data_dir: Some(data.to_path_buf()), files: vec![], ..Default::default() }
}

fn status(cx: &TestAppContext, ws: &Entity<Workspace>) -> String {
    ws.read_with(cx, |w, _| w.status().to_string())
}

#[gpui_kit::test]
fn window_opens_before_index(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (_win, ws) = open(cx, args(root.path(), data.path()));
    assert_eq!(status(cx, &ws), "Indexing…");
    cx.run_until_parked();
    assert_eq!(status(cx, &ws), "3 files");
    let cached = std::fs::read_dir(data.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().starts_with("index-"));
    assert!(cached, "index cache written to the data dir");
}

#[gpui_kit::test]
fn click_file_opens_it(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, args(root.path(), data.path()));
    cx.run_until_parked();
    assert!(ws.read_with(cx, |w, _| w.editor().is_none()));
    let ix = ws
        .read_with(cx, |w, _| {
            w.sidebar_rows().iter().position(|r| matches!(&r.kind, RowKind::File { rel } if rel == Path::new("a.org")))
        })
        .expect("a.org in the tree");
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
    cx.run_until_parked();
    let path = ws.read_with(cx, |w, cx| w.editor().and_then(|e| e.read(cx).path(cx).cloned()));
    assert_eq!(path, Some(root.path().join("a.org")));
}

#[gpui_kit::test]
fn missing_root_and_bad_file(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let gone: PathBuf = root.path().join("nope");
    let bad = root.path().join("bad.org");
    put(&bad, b"* ok\n\xff\xfe broken\n");
    let mut a = args(&gone, data.path());
    a.files = vec![bad.clone()];
    let (_win, ws) = open(cx, a);
    cx.run_until_parked();
    assert!(ws.read_with(cx, |w, _| w.index_status().to_string()).starts_with("Folder not found: "));
    assert_eq!(status(cx, &ws), "Not UTF-8: bad.org");
    assert!(ws.read_with(cx, |w, _| w.lossy_bar().is_some_and(|b| b.starts_with("Not UTF-8: bad.org"))));
    assert!(ws.read_with(cx, |w, _| w.editor().is_some()));
}

#[gpui_kit::test]
fn cli_files_open_relative_to_root(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let mut a = args(root.path(), data.path());
    a.files = vec![PathBuf::from("d/b.org")];
    let (_win, ws) = open(cx, a);
    cx.run_until_parked();
    let path = ws.read_with(cx, |w, cx| w.editor().and_then(|e| e.read(cx).path(cx).cloned()));
    assert_eq!(path, Some(root.path().join("d/b.org")));
}

#[::core::prelude::v1::test]
fn read_document_flags_lossy() {
    let (root, _d) = fixture();
    let good = read_document(&root.path().join("a.org"), &Default::default()).unwrap();
    assert!(!good.lossy);
    let bad = root.path().join("bad.org");
    put(&bad, b"* x\xff\n");
    let o = read_document(&bad, &Default::default()).unwrap();
    assert!(o.lossy);
    assert!(o.doc.text.contains('\u{FFFD}'));
    assert!(read_document(&root.path().join("missing.org"), &Default::default()).is_err());
}

#[::core::prelude::v1::test]
fn cli_parsing() {
    let a = parse_args(["--root", "/r", "--data-dir", "/d", "x.org", "y.org"].map(String::from)).unwrap();
    assert_eq!(a.root, Some(PathBuf::from("/r")));
    assert_eq!(a.data_dir, Some(PathBuf::from("/d")));
    assert_eq!(a.files, vec![PathBuf::from("x.org"), PathBuf::from("y.org")]);
    assert!(parse_args(["--root"].map(String::from)).is_err());
    assert!(parse_args(["--wat"].map(String::from)).is_err());
}

#[gpui_kit::test]
fn long_title_row_stays_one_line(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"#+TITLE: Short\n* A\n");
    let long = format!("#+TITLE: {}\n* B\n", "Very long title ".repeat(13));
    put(&root.path().join("b.org"), long.as_bytes());
    let (win, ws) = open(cx, args(root.path(), data.path()));
    cx.run_until_parked();
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.run_until_parked();
    let long_len = ws.read_with(&vcx, |w, _| {
        w.sidebar_rows().iter().filter(|r| matches!(r.kind, RowKind::File { .. })).map(|r| r.label.len()).max()
    });
    assert!(long_len.unwrap() >= 200);
    let a = vcx.debug_bounds("sidebar-row-0").expect("row 0 laid out");
    let b = vcx.debug_bounds("sidebar-row-1").expect("row 1 laid out");
    assert_eq!(a.size.height, b.size.height, "long title wraps");
    assert!(b.origin.y >= a.bottom(), "rows overlap");
    assert!(a.size.height < gpui_kit::px(40.), "single line height, got {:?}", a.size.height);
}

const D: &str = "pre\n* A\na body\n:LOGBOOK:\nx\n:END:\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n";

/// A workspace over a root holding only `t.org` = `text`; nothing opened.
fn open_t(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), text.as_bytes());
    let (win, ws) = open(cx, args(root.path(), data.path()));
    cx.run_until_parked();
    (win, ws, root, data)
}

fn row_ix(cx: &TestAppContext, ws: &Entity<Workspace>, label: &str) -> usize {
    ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| r.label == label))
        .unwrap_or_else(|| panic!("{label} in the sidebar"))
}

fn click_ix(cx: &mut TestAppContext, win: AnyWindowHandle, ws: &Entity<Workspace>, ix: usize) {
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
    cx.run_until_parked();
}

/// Moves the fake clock past a fold's motion and lets the window settle.
fn settle(cx: &TestAppContext) {
    cx.executor().advance_clock(std::time::Duration::from_millis(DURATION_MS + 50));
    cx.run_until_parked();
}

fn labels(cx: &TestAppContext, ws: &Entity<Workspace>) -> Vec<String> {
    ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect())
}

fn click_button(cx: &mut TestAppContext, win: AnyWindowHandle, selector: &'static str) {
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.run_until_parked();
    let b = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn"));
    vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
    vcx.run_until_parked();
}

fn selected_label(cx: &TestAppContext, ws: &Entity<Workspace>) -> Option<String> {
    ws.read_with(cx, |w, _| w.selected_row().map(|i| w.sidebar_rows()[i].label.clone()))
}

#[gpui_kit::test]
fn clicking_a_heading_row_jumps_there(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx, D);
    ws.update(cx, |w, cx| w.expand_all(cx));
    let ix = row_ix(cx, &ws, "A1a");
    // The file is not open yet: the click opens it and the jump waits for the editor.
    click_ix(cx, win, &ws, ix);
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("file opened");
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.run_until_parked();
    assert_eq!(ed.read_with(&vcx, |e, _| e.point()), D.find("*** A1a").unwrap());
    assert!(ed.read_with(&vcx, |e, _| e.drawn_rows()).iter().any(|r| r.text == "A1a"));
    // With the tab already open, a second heading click jumps at once.
    let ix = row_ix(&vcx, &ws, "A2");
    vcx.update(|window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx)));
    vcx.run_until_parked();
    assert_eq!(ed.read_with(&vcx, |e, _| e.point()), D.find("** A2").unwrap());
}

#[gpui_kit::test]
fn selected_row_follows_caret(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx, D);
    ws.update(cx, |w, cx| w.expand_all(cx));
    click_ix(cx, win, &ws, row_ix(cx, &ws, "t.org"));
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    // OVERVIEW hides A1a and lifts a caret placed there; jumping reveals it.
    ed.update(cx, |e, cx| e.jump_to_heading(2, cx));
    cx.run_until_parked();
    assert_eq!(selected_label(cx, &ws).as_deref(), Some("A1a"));
    ed.update(cx, |e, cx| e.jump_to_heading(3, cx));
    cx.run_until_parked();
    assert_eq!(selected_label(cx, &ws).as_deref(), Some("A2"));
    // Close `A1`'s parent `A`: the caret in A2 is hidden, so `A` is selected.
    ws.update(cx, |w, cx| {
        let ix = w.sidebar_rows().iter().position(|r| r.label == "A").unwrap();
        w.toggle_row(ix, cx);
    });
    settle(cx);
    assert_eq!(selected_label(cx, &ws).as_deref(), Some("A"));
    // The preamble belongs to the file row.
    ed.update(cx, |e, cx| e.set_point(0, cx));
    cx.run_until_parked();
    assert_eq!(selected_label(cx, &ws).as_deref(), Some("t.org"));
}

#[gpui_kit::test]
fn fold_keeps_scroll(cx: &mut TestAppContext) {
    let mut text = String::new();
    for i in 0..120 {
        text.push_str(&format!("* H{i}\n** c{i}\n"));
    }
    let (win, ws, _r, _d) = open_t(cx, &text);
    ws.update(cx, |w, cx| w.expand_all(cx));
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.run_until_parked();
    let list = ws.read_with(&vcx, |w, _| w.sidebar_list().clone());
    list.scroll_to(gpui_kit::ListOffset { item_ix: 40, offset_in_item: gpui_kit::px(0.) });
    vcx.run_until_parked();
    assert_eq!(list.logical_scroll_top().item_ix, 40);
    let ix = row_ix(&vcx, &ws, "H50");
    let before = ws.read_with(&vcx, |w, _| w.sidebar_rows().len());
    vcx.update(|_, cx| ws.update(cx, |w, cx| w.toggle_row(ix, cx)));
    settle(&vcx);
    assert_eq!(ws.read_with(&vcx, |w, _| w.sidebar_rows().len()), before - 1, "c50 hidden");
    assert_eq!(list.logical_scroll_top().item_ix, 40, "a fold keeps the scroll position");
}

#[gpui_kit::test]
fn open_rows_are_saved_on_close_pruned_and_restored(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), D.as_bytes());
    // A key left by an older run: `h:` offsets go stale, files go away.
    let stale = serde_json::json!({"sidebar_open": ["file:t.org", "h:t.org:99999", "file:gone.org"]});
    put(&data.path().join("settings.json"), stale.to_string().as_bytes());
    let (_win, ws) = open(cx, args(root.path(), data.path()));
    cx.run_until_parked();
    let labels = |cx: &TestAppContext| ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect::<Vec<_>>());
    assert_eq!(labels(cx), ["t.org", "A", "B"], "restored: the file is open, headings closed");
    ws.update(cx, |w, cx| w.expand_all(cx));
    // Nothing is written per click.
    let on_disk = |d: &Path| std::fs::read_to_string(d.join("settings.json")).unwrap();
    assert!(on_disk(data.path()).contains("gone.org"));
    ws.update(cx, |w, _| w.save_state());
    let saved: serde_json::Value = serde_json::from_str(&on_disk(data.path())).unwrap();
    let keys: Vec<String> = saved["sidebar_open"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    assert!(keys.contains(&"file:t.org".to_string()));
    assert!(keys.contains(&format!("h:t.org:{}", D.find("* A\n").unwrap())));
    assert!(!keys.iter().any(|k| k.contains("gone") || k.contains("99999")), "{keys:?}");
}

#[gpui_kit::test]
fn expand_all_button_opens_every_row(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx, D);
    assert_eq!(labels(cx, &ws), ["t.org"]);
    click_button(cx, win, "sidebar-expand-all");
    settle(cx);
    assert_eq!(labels(cx, &ws), ["t.org", "A", "A1", "A1a", "A2", "B"]);
    assert!(ws.read_with(cx, |w, _| w.sidebar_rows().iter().all(|r| !r.has_children || r.open)));
}

#[gpui_kit::test]
fn collapse_all_button_closes_them(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open_t(cx, D);
    ws.update(cx, |w, cx| w.expand_all(cx));
    settle(cx);
    assert_eq!(ws.read_with(cx, |w, _| w.sidebar_rows().len()), 6);
    click_button(cx, win, "sidebar-collapse-all");
    settle(cx);
    assert_eq!(labels(cx, &ws), ["t.org"]);
    assert!(ws.read_with(cx, |w, _| w.sidebar_open().is_empty()));
}

#[gpui_kit::test]
fn closing_fold_drops_its_rows(cx: &mut TestAppContext) {
    let (_win, ws, _r, _d) = open_t(cx, D);
    ws.update(cx, |w, cx| w.expand_all(cx));
    settle(cx);
    let a = row_ix(cx, &ws, "A");
    ws.update(cx, |w, cx| w.toggle_row(a, cx));
    cx.run_until_parked();
    // Mid-motion the children stay, clipped: the rows under A are shorter than a row.
    assert_eq!(labels(cx, &ws), ["t.org", "A", "A1", "A1a", "A2", "B"]);
    cx.executor().advance_clock(std::time::Duration::from_millis(DURATION_MS / 2));
    cx.run_until_parked();
    let h = ws.read_with(cx, |w, cx| w.sidebar_row_heights(cx));
    assert_eq!(h[0], 24.);
    assert!(h[2] < 24. && h[2] > 0., "A1 is mid-fold: {h:?}");
    settle(cx);
    assert_eq!(labels(cx, &ws), ["t.org", "A", "B"]);
    let h = ws.read_with(cx, |w, cx| w.sidebar_row_heights(cx));
    assert!(h.iter().all(|&x| x == 24.), "every row is ROW_H tall: {h:?}");
}

#[gpui_kit::test]
fn back_and_forward_reopen_places(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let b_text = "* B1\nx\n* B2\ny\n";
    put(&root.path().join("a.org"), b"* A\n");
    put(&root.path().join("b.org"), b_text.as_bytes());
    let (win, ws) = open(cx, args(root.path(), data.path()));
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.expand_all(cx));
    let active = |cx: &TestAppContext| ws.read_with(cx, |w, cx| w.active_path(cx).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())));
    let point = |cx: &TestAppContext| ws.read_with(cx, |w, cx| w.editor().map(|e| e.read(cx).point()));
    let go = |cx: &mut TestAppContext, fwd: bool| {
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| if fwd { w.go_forward(window, cx) } else { w.go_back(window, cx) })).unwrap();
        cx.run_until_parked();
    };
    assert!(!ws.read_with(cx, |w, _| w.can_go_back() || w.can_go_forward()));
    // a.org, then b.org, then b.org's second heading.
    let ix = row_ix(cx, &ws, "a.org");
    click_ix(cx, win, &ws, ix);
    let ix = row_ix(cx, &ws, "b.org");
    click_ix(cx, win, &ws, ix);
    let ix = row_ix(cx, &ws, "B2");
    click_ix(cx, win, &ws, ix);
    let b2 = b_text.find("* B2").unwrap();
    assert_eq!(point(cx), Some(b2));
    assert!(ws.read_with(cx, |w, _| w.can_go_back() && !w.can_go_forward()));
    // Clicking a tab-already-open file, or moving the caret, records nothing.
    let ix = row_ix(cx, &ws, "a.org");
    click_ix(cx, win, &ws, ix);
    let ix = row_ix(cx, &ws, "b.org");
    click_ix(cx, win, &ws, ix);
    go(cx, false);
    assert_eq!(active(cx).as_deref(), Some("b.org"), "the plain visit of b.org");
    go(cx, false);
    assert_eq!(active(cx).as_deref(), Some("a.org"));
    assert!(ws.read_with(cx, |w, _| !w.can_go_back() && w.can_go_forward()));
    go(cx, true);
    assert_eq!(active(cx).as_deref(), Some("b.org"));
    go(cx, true);
    assert_eq!(active(cx).as_deref(), Some("b.org"));
    assert_eq!(point(cx), Some(b2));
    assert!(ws.read_with(cx, |w, _| !w.can_go_forward()));
    // Close b.org: back re-opens it (no new visit), forward re-opens it at the heading.
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.close_tab(window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(ws.read_with(cx, |w, cx| w.tab_paths(cx).len()), 1);
    go(cx, false);
    assert_eq!(active(cx).as_deref(), Some("b.org"));
    assert_eq!(ws.read_with(cx, |w, cx| w.tab_paths(cx).len()), 2);
    assert!(ws.read_with(cx, |w, _| w.can_go_forward()), "re-opening by back adds no visit");
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.close_tab(window, cx))).unwrap();
    cx.run_until_parked();
    go(cx, true);
    assert_eq!(active(cx).as_deref(), Some("b.org"));
    assert_eq!(point(cx), Some(b2), "the jump waited for the file to open");
    assert!(ws.read_with(cx, |w, _| w.can_go_back() && !w.can_go_forward()));
}

#[gpui_kit::test]
fn toggle_markup_flips_and_saves(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* A\nbody\n");
    put(&root.path().join("u.org"), b"* U\n");
    let mut a = args(root.path(), data.path());
    a.files = vec![PathBuf::from("t.org")];
    let (win, ws) = open(cx, a);
    cx.run_until_parked();
    let ed = |cx: &TestAppContext| ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    let on_disk = || {
        let d = en_app::app_data::AppData::new(data.path().to_path_buf(), &[]).unwrap();
        en_app::settings::load(&d).show_markup
    };
    assert!(!ws.read_with(cx, |w, _| w.show_markup()));
    // New tabs start rendered: stars hidden, markup not shown.
    let rendered = org_view::DisplayOptions { hide_stars: true, show_markup: false };
    let markup = org_view::DisplayOptions { hide_stars: false, show_markup: true };
    assert_eq!(ed(cx).read_with(cx, |e, _| e.display()), rendered);
    let e = ed(cx);
    cx.update_window(win, |_, window, cx| e.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
    cx.simulate_keystrokes(win, "ctrl-c m");
    cx.run_until_parked();
    assert!(ws.read_with(cx, |w, _| w.show_markup()));
    assert!(on_disk());
    assert_eq!(ed(cx).read_with(cx, |e, _| e.display()), markup);
    // A tab opened afterwards uses the new options.
    let u = root.path().join("u.org");
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&u, window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(ed(cx).read_with(cx, |e, _| e.display()), markup);
    cx.simulate_keystrokes(win, "ctrl-c m");
    cx.run_until_parked();
    assert!(!on_disk());
}
