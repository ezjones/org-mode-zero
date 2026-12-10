use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

const D: &str = "pre\n* A\na body\n:LOGBOOK:\nx\n:END:\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

/// A workspace with `text` open as `t.org` (default fold: OVERVIEW).
fn open(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), text.as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data.path().to_path_buf()),
        files: vec![Path::new("t.org").to_path_buf()],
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
    (win, ws, root, data)
}

fn goto(cx: &mut TestAppContext, ws: &Entity<Workspace>, p: usize) {
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

fn props(cx: &TestAppContext, ws: &Entity<Workspace>) -> Vec<String> {
    ws.read_with(cx, |w, cx| w.properties_lines(cx))
}

#[gpui_kit::test]
fn properties_follow_point(cx: &mut TestAppContext) {
    let text = "#+PROPERTY: owner me\n* A\n:PROPERTIES:\n:ID: 1\n:END:\nbody\n* B\n";
    let (_win, ws, _r, _d) = open(cx, text);
    assert!(!ws.read_with(cx, |w, _| w.panel_open()));
    ws.update(cx, |w, cx| w.toggle_properties(cx));
    assert!(ws.read_with(cx, |w, _| w.panel_open()));
    goto(cx, &ws, text.find("* A").unwrap());
    let lines = props(cx, &ws);
    assert!(lines.contains(&"A".to_string()), "{lines:?}");
    assert!(lines.contains(&"ID 1".to_string()), "{lines:?}");
    assert!(lines.contains(&"owner me (file)".to_string()), "{lines:?}");
    // The preamble has no heading: only the file values.
    goto(cx, &ws, 0);
    let lines = props(cx, &ws);
    assert!(!lines.iter().any(|l| l.starts_with("ID")), "{lines:?}");
    assert!(lines.contains(&"owner me (file)".to_string()), "{lines:?}");
    // A heading with nothing of its own still shows the file values; a file with none says so.
    goto(cx, &ws, text.find("* B").unwrap());
    assert!(props(cx, &ws).contains(&"owner me (file)".to_string()));
    ws.update(cx, |w, cx| w.toggle_properties(cx));
    assert!(!ws.read_with(cx, |w, _| w.panel_open()));
}

#[gpui_kit::test]
fn no_properties_says_so(cx: &mut TestAppContext) {
    let (_win, ws, _r, _d) = open(cx, "* A\nbody\n");
    goto(cx, &ws, 0);
    assert!(props(cx, &ws).contains(&"No properties".to_string()));
}

#[gpui_kit::test]
fn narrowing_state_shows_and_hides(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, D);
    assert_eq!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)), None);
    // OVERVIEW hides `** A1`; jumping to it reveals it and puts point there.
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| {
        ed.update(cx, |e, cx| e.jump_to_heading(1, cx));
        ed.read(cx).focus_handle().clone().focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(win, "ctrl-x n s");
    assert_eq!(
        ws.read_with(cx, |w, cx| w.narrowed_to(cx)).as_deref(),
        Some("A1")
    );
    cx.simulate_keystrokes(win, "ctrl-x n w");
    assert_eq!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)), None);
}

#[gpui_kit::test]
fn no_narrow_bar_and_echo_says_narrowed(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, D);
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| {
        ed.update(cx, |e, cx| e.jump_to_heading(1, cx));
        ed.read(cx).focus_handle().clone().focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(win, "ctrl-x n s");
    cx.run_until_parked();
    assert_eq!(ws.read_with(cx, |w, cx| w.narrowed_to(cx)).as_deref(), Some("A1"));
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    assert!(vcx.debug_bounds("narrow-bar").is_none());
    assert_eq!(ws.read_with(&vcx, |w, _| w.echo().map(|s| s.to_string())).as_deref(), Some("Narrowed to A1"));
    drop(vcx);
    cx.simulate_keystrokes(win, "ctrl-x n w");
    cx.run_until_parked();
    assert_eq!(ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).as_deref(), Some("Widened"));
}
