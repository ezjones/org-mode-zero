use en_app::app_data::AppData;
use en_app::workspace::{Args, PromptKind, Workspace};
use gpui_kit::{AnyWindowHandle, Entity, Task, TestAppContext, VisualTestContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    data: PathBuf,
    _data: tempfile::TempDir,
    other: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext) -> Fx {
    open_with(cx, false)
}

/// `data_in_other`: the app data folder sits inside the `other` folder.
fn open_with(cx: &mut TestAppContext, data_in_other: bool) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\n");
    let data_dir = if data_in_other { other.path().join("appdata") } else { data.path().to_path_buf() };
    put(&other.path().join("x.org"), b"* X\n");
    put(&other.path().join("y.org"), b"* Y\n");
    put(&other.path().join("sub/z.org"), b"* Z\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data_dir.clone()),
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    Fx { win, ws, root, data: data_dir, _data: data, other }
}

/// Injects a dialog that answers with `paths` and records what it was asked.
fn inject(vcx: &mut VisualTestContext, ws: &Entity<Workspace>, paths: Vec<PathBuf>) -> Rc<RefCell<Vec<PromptKind>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let a = asked.clone();
    ws.update(vcx, |w, _| {
        w.set_path_prompt(move |kind, _| {
            a.borrow_mut().push(kind);
            Task::ready(Some(paths.clone()))
        })
    });
    asked
}

#[test]
fn open_dialog_commands_are_bound() {
    let b = en_ext::default_bindings();
    for (keys, cmd) in [("ctrl-shift-o", "app::open_folder")] {
        assert!(b.iter().any(|b| b.keys == keys && b.command == cmd && b.context == "Workspace"), "{keys} -> {cmd}");
    }
    assert!(en_ext::bindings(en_ext::Preset::Windows)
        .iter()
        .any(|b| b.keys == "ctrl-o" && b.command == "app::open_file" && b.context == "Workspace"));
    for id in ["app::open_file", "app::open_folder"] {
        assert!(en_ext::commands().iter().any(|c| c.id == id), "{id} registered");
    }
    assert!(en_ext::conflicts(&b).is_empty());
}

#[gpui_kit::test]
fn the_keys_ask_the_dialog(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let asked = inject(&mut vcx, &fx.ws, vec![]);
    fx.ws.update_in(&mut vcx, |w, window, cx| w.focus_workspace(window, cx));
    for _ in 0..2 {
        fx.ws.update_in(&mut vcx, |w, window, cx| w.run_command("app::open_file", window, cx)).unwrap();
        vcx.run_until_parked();
    }
    vcx.simulate_keystrokes("ctrl-shift-o");
    assert_eq!(*asked.borrow(), vec![PromptKind::Files, PromptKind::Files, PromptKind::Folder]);
}

#[gpui_kit::test]
fn open_file_outside_root_opens_tab(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let (x, y) = (fx.other.path().join("x.org"), fx.other.path().join("y.org"));
    let inside = fx.root.path().join("a.org");
    inject(&mut vcx, &fx.ws, vec![x.clone(), y.clone(), inside.clone()]);
    fx.ws.update_in(&mut vcx, |w, window, cx| w.focus_workspace(window, cx));
    fx.ws.update_in(&mut vcx, |w, window, cx| w.run_command("app::open_file", window, cx)).unwrap();
    vcx.run_until_parked();
    // Files are read in parallel, so tabs may appear in either order.
    let tabs: std::collections::BTreeSet<_> = fx.ws.read_with(&vcx, |w, cx| w.tab_paths(cx)).into_iter().collect();
    assert_eq!(tabs, [x, y, inside].into_iter().collect(), "each chosen file is a tab, outside the root or in it");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.root().to_path_buf()), fx.root.path());
    assert!(!fx.other.path().join(".emacsnext").exists());
}

#[gpui_kit::test]
fn open_folder_switches_root_and_reindexes(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.status().to_string()), "1 file");
    // A tab stays open across the switch.
    let a = fx.root.path().join("a.org");
    fx.ws.update_in(&mut vcx, |w, window, cx| w.open_file(&a, window, cx));
    vcx.run_until_parked();
    let new = fx.other.path().to_path_buf();
    fx.ws.update(&mut vcx, |w, cx| w.open_folder_at(new.clone(), cx));
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.status().to_string()), "Indexing\u{2026}");
    assert!(fx.ws.read_with(&vcx, |w, _| w.sidebar_rows().is_empty()));
    vcx.run_until_parked();
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.status().to_string()), "3 files");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.root().to_path_buf()), new);
    assert!(!fx.ws.read_with(&vcx, |w, _| w.sidebar_rows().is_empty()), "sidebar rebuilt");
    assert_eq!(fx.ws.read_with(&vcx, |w, cx| w.tab_paths(cx)), vec![a]);
    let saved = en_app::settings::load(&AppData::new(fx.data.clone(), &[]).unwrap());
    assert_eq!(saved.root, new, "settings root updated");
}

#[gpui_kit::test]
fn open_folder_through_the_dialog(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let new = fx.other.path().to_path_buf();
    let asked = inject(&mut vcx, &fx.ws, vec![new.clone()]);
    fx.ws.update_in(&mut vcx, |w, window, cx| w.focus_workspace(window, cx));
    vcx.simulate_keystrokes("ctrl-shift-o");
    vcx.run_until_parked();
    assert_eq!(*asked.borrow(), vec![PromptKind::Folder]);
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.root().to_path_buf()), new);
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.status().to_string()), "3 files");
}

#[gpui_kit::test]
fn a_root_holding_the_data_dir_keeps_running_without_saving(cx: &mut TestAppContext) {
    let fx = open_with(cx, true);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let parent = fx.other.path().to_path_buf();
    fx.ws.update(&mut vcx, |w, cx| w.open_folder_at(parent.clone(), cx));
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.root().to_path_buf()), parent);
    let saved = en_app::settings::load(&AppData::new(fx.data.clone(), &[]).unwrap());
    assert_eq!(saved.root, parent, "the root is saved before the data folder stops being usable");
    assert!(fx.ws.read_with(&vcx, |w, _| w.status().contains("Settings are not saved")));
}

#[gpui_kit::test]
fn cancel_changes_nothing(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    fx.ws.update(&mut vcx, |w, _| w.set_path_prompt(|_, _| Task::ready(None)));
    fx.ws.update_in(&mut vcx, |w, window, cx| w.prompt_open_file(window, cx));
    fx.ws.update(&mut vcx, |w, cx| w.prompt_open_folder(cx));
    vcx.run_until_parked();
    assert!(fx.ws.read_with(&vcx, |w, cx| w.tab_paths(cx).is_empty()));
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.root().to_path_buf()), fx.root.path());
}
