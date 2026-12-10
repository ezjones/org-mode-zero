use en_app::sidebar_rows::RowKind;
use en_app::tab_strip::{arrow_target, arrows, clamp_scroll, needs_reveal, reveal_key, reveal_scroll, Arrows, Dir};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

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

fn open(cx: &mut TestAppContext, root: &Path, data: &Path) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.to_path_buf()), data_dir: Some(data.to_path_buf()), files: vec![], ..Default::default() };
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

fn click(cx: &mut TestAppContext, win: AnyWindowHandle, ws: &Entity<Workspace>, rel: &str) {
    // Open the folders above the file first.
    for dir in Path::new(rel).ancestors().skip(1).filter(|d| !d.as_os_str().is_empty()).collect::<Vec<_>>().into_iter().rev() {
        let fix = ws.read_with(cx, |w, _| {
            w.sidebar_rows().iter().position(|r| !r.open && matches!(&r.kind, RowKind::Folder { rel, .. } if rel == dir))
        });
        if let Some(ix) = fix {
            cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
        }
    }
    let ix = ws
        .read_with(cx, |w, _| {
            w.sidebar_rows().iter().position(|r| matches!(&r.kind, RowKind::File { rel: r } if r == Path::new(rel)))
        })
        .unwrap_or_else(|| panic!("{rel} in the tree"));
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
    cx.run_until_parked();
}

fn names(cx: &TestAppContext, ws: &Entity<Workspace>) -> Vec<String> {
    ws.read_with(cx, |w, cx| {
        w.tab_paths(cx).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    })
}

fn active(cx: &TestAppContext, ws: &Entity<Workspace>) -> Option<String> {
    ws.read_with(cx, |w, cx| w.active_path(cx).map(|p| p.file_name().unwrap().to_string_lossy().into_owned()))
}

#[gpui_kit::test]
fn click_file_opens_tab(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    click(cx, win, &ws, "a.org");
    assert_eq!(names(cx, &ws), ["a.org"]);
    click(cx, win, &ws, "d/b.org");
    assert_eq!(names(cx, &ws), ["a.org", "b.org"]);
    assert_eq!(active(cx, &ws).as_deref(), Some("b.org"));
    // Again: focuses the tab, opens no second.
    click(cx, win, &ws, "a.org");
    assert_eq!(names(cx, &ws), ["a.org", "b.org"]);
    assert_eq!(active(cx, &ws).as_deref(), Some("a.org"));
    // Two opens of the same new file before either parse lands still make one tab.
    cx.update_window(win, |_, window, cx| {
        ws.update(cx, |w, cx| {
            w.open_file(Path::new("d/e/c.org"), window, cx);
            w.open_file(Path::new("d/e/c.org"), window, cx);
        })
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(names(cx, &ws), ["a.org", "b.org", "c.org"]);
    let ed = ws.read_with(cx, |w, cx| w.editor().and_then(|e| e.read(cx).path(cx).cloned()));
    assert_eq!(ed, Some(root.path().join("d/e/c.org")));
}

#[gpui_kit::test]
fn close_and_switch_tabs(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    for f in ["a.org", "d/b.org", "d/e/c.org"] {
        click(cx, win, &ws, f);
    }
    assert_eq!(active(cx, &ws).as_deref(), Some("c.org"));
    cx.simulate_keystrokes(win, "ctrl-tab");
    assert_eq!(active(cx, &ws).as_deref(), Some("a.org"), "next wraps");
    cx.simulate_keystrokes(win, "ctrl-shift-tab");
    assert_eq!(active(cx, &ws).as_deref(), Some("c.org"), "prev wraps");
    cx.simulate_keystrokes(win, "ctrl-shift-tab");
    assert_eq!(active(cx, &ws).as_deref(), Some("b.org"));
    cx.simulate_keystrokes(win, "ctrl-x k");
    cx.run_until_parked();
    assert_eq!(names(cx, &ws), ["a.org", "c.org"]);
    assert!(active(cx, &ws).is_some());
    let ed = ws.read_with(cx, |w, cx| w.editor().and_then(|e| e.read(cx).path(cx).cloned()));
    assert_eq!(ed.map(|p| p.file_name().unwrap().to_string_lossy().into_owned()), active(cx, &ws));
    cx.simulate_keystrokes(win, "ctrl-x k ctrl-x k");
    cx.run_until_parked();
    assert!(names(cx, &ws).is_empty());
    assert!(ws.read_with(cx, |w, _| w.editor().is_none()));
    // The dock takes a file again after it was emptied.
    click(cx, win, &ws, "a.org");
    assert_eq!(names(cx, &ws), ["a.org"]);
}

#[gpui_kit::test]
fn split_pane_adds_a_group_of_one_tab(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    click(cx, win, &ws, "a.org");
    click(cx, win, &ws, "d/b.org");
    assert_eq!(ws.read_with(cx, |w, cx| w.group_count(cx)), 1);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.split_pane(en_app::panes::SplitDir::Right, window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(ws.read_with(cx, |w, cx| w.group_count(cx)), 2);
    assert_eq!(names(cx, &ws).len(), 3);
    // Switching stays inside the focused group: the new one holds one tab.
    cx.update_window(win, |_, window, cx| {
        window.activate_window();
        ws.update(cx, |w, cx| w.other_pane(window, cx))
    })
    .unwrap();
    cx.run_until_parked();
    let before = ws.read_with(cx, |w, _| w.editor().map(|e| e.entity_id()));
    assert!(before.is_some());
    cx.simulate_keystrokes(win, "ctrl-tab");
    cx.run_until_parked();
    assert_eq!(ws.read_with(cx, |w, _| w.editor().map(|e| e.entity_id())), before);
}

#[::core::prelude::v1::test]
fn strip_arithmetic() {
    let done = reveal_key(Some("a"), 300.);
    assert!(!needs_reveal(&done, &reveal_key(Some("a"), 300.3)));
    assert!(needs_reveal(&done, &reveal_key(Some("a"), 240.)));
    assert!(needs_reveal(&done, &reveal_key(Some("b"), 300.)));
    assert!(needs_reveal(&None, &reveal_key(Some("a"), 300.)));
    assert_eq!(clamp_scroll(999., 500., 300.), 200.);
    assert_eq!(clamp_scroll(f32::NAN, 500., 300.), 0.);
    assert_eq!(arrows(0., 300., 300.), Arrows { show: false, left: false, right: false });
    assert_eq!(arrows(100., 500., 300.), Arrows { show: true, left: true, right: true });
    assert_eq!(reveal_scroll(300., 450., 100., 900., 300.), 150.);
    let tabs = [(0., 100.), (100., 200.), (200., 300.)];
    assert_eq!(arrow_target(&tabs, 0., 150., 300., Dir::Right), 50.);
    assert_eq!(arrow_target(&tabs, 150., 150., 300., Dir::Left), 100.);
    assert_eq!(arrow_target(&tabs, 0., 150., 300., Dir::Left), 0.);
}


fn titles(cx: &TestAppContext, ws: &Entity<Workspace>) -> Vec<String> {
    ws.read_with(cx, |w, cx| w.tab_titles(cx))
}

fn run(cx: &mut TestAppContext, win: AnyWindowHandle, ws: &Entity<Workspace>, id: &str) {
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn settings_tab_opens_once(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    run(cx, win, &ws, "app::settings");
    run(cx, win, &ws, "app::settings");
    assert_eq!(titles(cx, &ws), ["Settings"]);
    assert!(ws.read_with(cx, |w, cx| w.settings_active(cx)));
}

#[gpui_kit::test]
fn settings_tab_is_not_a_file(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    click(cx, win, &ws, "a.org");
    run(cx, win, &ws, "app::settings");
    assert_eq!(titles(cx, &ws), ["a.org", "Settings"]);
    assert!(ws.read_with(cx, |w, cx| w.settings_active(cx)));
    assert_eq!(active(cx, &ws), None);
    assert_eq!(names(cx, &ws), ["a.org"]);
    assert!(ws.read_with(cx, |w, _| w.editor().is_none()));
    cx.simulate_keystrokes(win, "ctrl-x n s");
    cx.run_until_parked();
    assert!(ws.read_with(cx, |w, _| w.editor().is_none()));
    let r = cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("editor::narrow_subtree", window, cx))).unwrap();
    assert_eq!(r, Err("no editor".to_string()));
}

#[gpui_kit::test]
fn close_and_cycle_include_settings(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    click(cx, win, &ws, "a.org");
    run(cx, win, &ws, "app::settings");
    cx.simulate_keystrokes(win, "ctrl-tab");
    assert_eq!(active(cx, &ws).as_deref(), Some("a.org"), "next wraps to the file");
    cx.simulate_keystrokes(win, "ctrl-tab");
    assert!(ws.read_with(cx, |w, cx| w.settings_active(cx)), "next reaches Settings");
    cx.simulate_keystrokes(win, "ctrl-x k");
    cx.run_until_parked();
    assert_eq!(titles(cx, &ws), ["a.org"]);
    assert_eq!(active(cx, &ws).as_deref(), Some("a.org"));
}

#[gpui_kit::test]
fn back_skips_settings(cx: &mut TestAppContext) {
    let (root, data) = fixture();
    let (win, ws) = open(cx, root.path(), data.path());
    click(cx, win, &ws, "a.org");
    ws.update(cx, |w, cx| w.expand_all(cx));
    cx.run_until_parked();
    let ix = ws
        .read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| matches!(&r.kind, RowKind::Heading { .. })))
        .expect("a heading row");
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
    cx.run_until_parked();
    assert!(ws.read_with(cx, |w, _| w.can_go_back()), "the heading jump is a visit");
    run(cx, win, &ws, "app::settings");
    cx.simulate_keystrokes(win, "alt-[");
    cx.run_until_parked();
    assert_eq!(active(cx, &ws).as_deref(), Some("a.org"));
    assert!(!ws.read_with(cx, |w, cx| w.settings_active(cx)));
}
