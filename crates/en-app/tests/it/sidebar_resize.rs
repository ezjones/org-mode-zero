use en_app::workspace::{Args, Workspace};
use gpui_kit::{point, AnyWindowHandle, Entity, Modifiers, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* A\nbody\n");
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

fn handle_center(vcx: &mut VisualTestContext) -> gpui_kit::Point<gpui_kit::Pixels> {
    vcx.run_until_parked();
    vcx.debug_bounds("sidebar-resize").expect("sidebar-resize drawn").center()
}

fn w(cx: &TestAppContext, ws: &Entity<Workspace>) -> f32 {
    ws.read_with(cx, |w, _| w.sidebar_w())
}

/// Presses on the handle and moves `dx` px; leaves the button down.
fn press_and_move(vcx: &mut VisualTestContext, dx: f32) -> gpui_kit::Point<gpui_kit::Pixels> {
    let c = handle_center(vcx);
    vcx.simulate_mouse_down(c, MouseButton::Left, Modifiers::none());
    let to = point(c.x + gpui_kit::px(dx), c.y);
    vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    to
}

#[gpui_kit::test]
fn drag_handle_resizes_and_saves_once(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let before = w(&vcx, &ws);
    let saves = ws.read_with(&vcx, |w, _| w.resize_saves());
    let to = press_and_move(&mut vcx, 40.0);
    vcx.simulate_mouse_move(point(to.x + gpui_kit::px(60.0), to.y), MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), before + 100.0, "live width");
    assert_eq!(ws.read_with(&vcx, |w, _| w.resize_saves()), saves, "nothing saved while dragging");
    vcx.simulate_mouse_up(point(to.x + gpui_kit::px(60.0), to.y), MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), before + 100.0);
    assert_eq!(ws.read_with(&vcx, |w, _| w.resize_saves()), saves + 1, "one save after mouse-up");
    // A later move without the button changes nothing.
    vcx.simulate_mouse_move(point(to.x + gpui_kit::px(200.0), to.y), None, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), before + 100.0);
    assert_eq!(ws.read_with(&vcx, |w, _| w.resize_saves()), saves + 1);
}

#[gpui_kit::test]
fn resize_is_clamped(cx: &mut TestAppContext) {
    use en_app::settings::{clamp_sidebar_w, DEFAULT_SIDEBAR_W, MAX_SIDEBAR_W, MIN_SIDEBAR_W};
    assert_eq!(clamp_sidebar_w(f32::NAN), DEFAULT_SIDEBAR_W);
    assert_eq!(clamp_sidebar_w(-5.0), DEFAULT_SIDEBAR_W);
    assert_eq!(clamp_sidebar_w(1.0), MIN_SIDEBAR_W);
    assert_eq!(clamp_sidebar_w(9999.0), MAX_SIDEBAR_W);
    let (win, ws, _r, _d) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let to = press_and_move(&mut vcx, 1000.0);
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), MAX_SIDEBAR_W);
    let to = press_and_move(&mut vcx, -400.0);
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), MIN_SIDEBAR_W);
}

#[gpui_kit::test]
fn double_click_resets(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let to = press_and_move(&mut vcx, 90.0);
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_ne!(w(&vcx, &ws), en_app::settings::DEFAULT_SIDEBAR_W);
    let c = handle_center(&mut vcx);
    vcx.simulate_event(MouseDownEvent { position: c, modifiers: Modifiers::none(), button: MouseButton::Left, click_count: 2, first_mouse: false });
    vcx.simulate_mouse_up(c, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), en_app::settings::DEFAULT_SIDEBAR_W);
}

#[gpui_kit::test]
fn escape_cancels_drag(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let before = w(&vcx, &ws);
    let saves = ws.read_with(&vcx, |w, _| w.resize_saves());
    let to = press_and_move(&mut vcx, 80.0);
    assert_eq!(w(&vcx, &ws), before + 80.0);
    ws.update_in(&mut vcx, |w, window, cx| w.focus_workspace(window, cx));
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), before, "width restored");
    // Mouse-up and further moves after the cancel do nothing.
    vcx.simulate_mouse_move(point(to.x + gpui_kit::px(30.0), to.y), MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(w(&vcx, &ws), before);
    assert_eq!(ws.read_with(&vcx, |w, _| w.resize_saves()), saves, "no save");
}
