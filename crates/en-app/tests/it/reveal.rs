use en_app::reveal::{self, Os};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext};
use std::path::{Path, PathBuf};

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

#[test]
fn argv_windows_selects_the_file() {
    let a = reveal::argv(Os::Windows, Path::new(r"C:\Users\user\org\a.org"));
    assert_eq!(a, vec!["explorer.exe".to_string(), r"/select,C:\Users\user\org\a.org".to_string()]);
    let w = reveal::argv(Os::Windows, Path::new(r"\\wsl.localhost\Distro\home\user\org\a.org"));
    assert_eq!(w[1], r"/select,\\wsl.localhost\Distro\home\user\org\a.org");
}

#[test]
fn argv_macos_reveals_the_file() {
    assert_eq!(reveal::argv(Os::MacOs, Path::new("/Users/user/org/a.org")), vec!["open", "-R", "/Users/user/org/a.org"]);
}

#[test]
fn argv_linux_opens_the_parent_dir() {
    assert_eq!(reveal::argv(Os::Linux, Path::new("/home/user/org/a.org")), vec!["xdg-open", "/home/user/org"]);
    // A folder row: its parent is opened too, the folder itself stays selected-by-context only.
    assert_eq!(reveal::argv(Os::Linux, Path::new("/home/user/org/sub")), vec!["xdg-open", "/home/user/org"]);
}

#[test]
fn labels_per_platform() {
    assert_eq!(reveal::label(Os::Windows), "Reveal in File Explorer");
    assert_eq!(reveal::label(Os::MacOs), "Reveal in Finder");
    assert_eq!(reveal::label(Os::Linux), "Open Containing Folder");
}

#[test]
fn command_is_registered_without_a_key() {
    let c = en_ext::command("app::reveal_in_file_manager").expect("registered");
    assert_eq!(c.name, "reveal-in-file-manager");
    for p in [en_ext::Preset::Emacs, en_ext::Preset::Windows, en_ext::Preset::MacOs] {
        assert!(en_ext::key_label(p, "app::reveal_in_file_manager").is_none());
    }
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: PathBuf,
    _r: tempfile::TempDir,
    _d: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext) -> Fx {
    let r = tempfile::tempdir().unwrap();
    let d = tempfile::tempdir().unwrap();
    put(&r.path().join("a.org"), b"* A\n");
    put(&r.path().join("sub/b.org"), b"* B\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(r.path().to_path_buf()), data_dir: Some(d.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.expand_all(cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(en_app::fold_anim::DURATION_MS + 50));
    cx.run_until_parked();
    let root = r.path().to_path_buf();
    Fx { win, ws, root, _r: r, _d: d }
}

fn right_click(cx: &mut TestAppContext, fx: &Fx, ix: usize) {
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let sel: &'static str = Box::leak(format!("sidebar-row-{ix}").into_boxed_str());
    let c = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn")).center();
    vcx.simulate_event(MouseDownEvent { position: c, modifiers: Modifiers::none(), button: MouseButton::Right, click_count: 1, first_mouse: false });
    vcx.simulate_event(MouseUpEvent { position: c, modifiers: Modifiers::none(), button: MouseButton::Right, click_count: 1 });
    vcx.run_until_parked();
}

fn ix_of(cx: &TestAppContext, fx: &Fx, label: &str) -> usize {
    fx.ws
        .read_with(cx, |w, _| {
            w.sidebar_rows().iter().position(|r| match &r.kind {
                en_app::sidebar_rows::RowKind::File { rel } => rel == Path::new(label),
                en_app::sidebar_rows::RowKind::Folder { rel, .. } => rel == Path::new(label),
                _ => false,
            })
        })
        .unwrap_or_else(|| panic!("{label} row"))
}

#[gpui_kit::test]
fn right_click_file_row_opens_menu_with_platform_label(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ix = ix_of(cx, &fx, "a.org");
    right_click(cx, &fx, ix);
    let labels = fx.ws.read_with(cx, |w, cx| w.row_menu_labels(cx)).expect("menu open");
    assert!(labels.iter().any(|l| l == reveal::label(reveal::current_os())), "{labels:?}");
    // The row's Embark actions share the list.
    assert!(labels.iter().any(|l| l == "Open"), "{labels:?}");
    assert!(labels.iter().any(|l| l == "Copy Path"), "{labels:?}");
    // The menu did not open the file: a right click is not a click.
    assert!(fx.ws.read_with(cx, |w, _| w.editor().is_none()));
}

#[gpui_kit::test]
fn right_click_folder_row_opens_menu(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ix = ix_of(cx, &fx, "sub");
    right_click(cx, &fx, ix);
    let labels = fx.ws.read_with(cx, |w, cx| w.row_menu_labels(cx)).expect("menu open");
    assert!(labels.iter().any(|l| l == reveal::label(reveal::current_os())), "{labels:?}");
}

#[gpui_kit::test]
fn row_menu_target_is_the_rows_path(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ix = ix_of(cx, &fx, "a.org");
    right_click(cx, &fx, ix);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.row_menu_path()), Some(fx.root.join("a.org")));
}

#[gpui_kit::test]
fn failed_reveal_shows_in_echo(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.ws.update(cx, |w, cx| w.reveal_spawned(Err("no such program".into()), cx));
    let echo = fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).unwrap();
    assert!(echo.contains("no such program"), "{echo}");
}

#[gpui_kit::test]
fn command_without_a_tab_says_so(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("app::reveal_in_file_manager", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    let echo = fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).unwrap();
    assert!(echo.contains("No file"), "{echo}");
}

/// #232: a click on a menu item runs the handler inside the popup's own update; it must not read the popup.
#[gpui_kit::test]
fn clicking_a_row_menu_item_runs_the_action_and_closes_the_menu(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ix = ix_of(cx, &fx, "a.org");
    right_click(cx, &fx, ix);
    assert!(fx.ws.read_with(cx, |w, _| w.row_menu_path()).is_some(), "menu open");
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let b = vcx.debug_bounds("menu-item-Copy Path").expect("Copy Path item drawn");
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
    assert!(fx.ws.read_with(&vcx, |w, _| w.row_menu_path()).is_none(), "menu closed after the click");
    let clip = vcx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
    assert!(clip.contains("a.org"), "copied path: {clip:?}");
}
