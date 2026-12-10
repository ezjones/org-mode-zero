use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.focus_workspace(window, cx))).unwrap();
    cx.run_until_parked();
    (win, ws, root, data)
}

fn click(vcx: &mut VisualTestContext) {
    let b = vcx.debug_bounds("sidebar-toggle").expect("sidebar-toggle drawn");
    assert!(b.size.width >= gpui_kit::px(24.) && b.size.height >= gpui_kit::px(24.), "hit target at least 24px: {b:?}");
    vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn button_exists_open_and_closed(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    assert!(vcx.debug_bounds("sidebar-toggle").is_some(), "drawn with the sidebar open");
    ws.update_in(&mut vcx, |w, window, cx| w.run_command("app::toggle_sidebar", window, cx)).unwrap();
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("sidebar").is_none());
    assert!(vcx.debug_bounds("sidebar-toggle").is_some(), "still drawn with the sidebar hidden");
}

#[gpui_kit::test]
fn click_toggles_both_ways(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    assert!(ws.read_with(&vcx, |w, _| w.sidebar_visible()));
    click(&mut vcx);
    assert!(!ws.read_with(&vcx, |w, _| w.sidebar_visible()));
    click(&mut vcx);
    assert!(ws.read_with(&vcx, |w, _| w.sidebar_visible()));
}

#[gpui_kit::test]
fn tooltip_names_the_key_per_preset(cx: &mut TestAppContext) {
    let (_win, ws, _r, _d) = open(cx);
    for (p, key) in [(Preset::Emacs, "C-c b"), (Preset::Windows, "Ctrl+B"), (Preset::MacOs, "⌘B")] {
        ws.update(cx, |w, cx| w.set_preset(p, cx));
        cx.run_until_parked();
        let want = en_ext::key_label(p, "app::toggle_sidebar").unwrap();
        assert_eq!(want, key, "registry label for {p:?}");
        assert_eq!(ws.read_with(cx, |w, _| w.sidebar_toggle_tip()), format!("Hide sidebar ({key})"));
    }
    ws.update(cx, |w, cx| w.toggle_sidebar(cx));
    assert_eq!(ws.read_with(cx, |w, _| w.sidebar_toggle_tip()), "Show sidebar (⌘B)");
}

#[gpui_kit::test]
fn command_still_works_from_key_and_mx(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    cx.simulate_keystrokes(win, "ctrl-c b");
    cx.run_until_parked();
    assert!(!ws.read_with(cx, |w, _| w.sidebar_visible()), "key hid it");
    cx.simulate_keystrokes(win, "alt-x");
    cx.simulate_input(win, "toggle-sidebar");
    cx.simulate_keystrokes(win, "enter");
    cx.run_until_parked();
    assert!(ws.read_with(cx, |w, _| w.sidebar_visible()), "M-x showed it");
}
