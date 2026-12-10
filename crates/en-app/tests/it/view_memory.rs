use en_app::app_data::AppData;
use en_app::view_memory::{initial_for, load, record, save};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::{Defaults, Document, Startup};
use org_view::{classify, InitialFold, Local, View};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn data() -> (tempfile::TempDir, AppData) {
    let t = tempfile::tempdir().unwrap();
    let d = AppData::new(t.path().to_path_buf(), &[]).unwrap();
    (t, d)
}

fn view_of(text: &str, initial: InitialFold) -> View {
    let doc = Document::parse(text.to_string(), &Defaults::default());
    View::new(&doc, &classify(&doc), initial)
}

#[test]
fn precedence() {
    let root = Path::new("/r");
    let rel = Path::new("a.org");
    let text = "#+STARTUP: showall\n* A\n** B\n";
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let v = view_of(text, InitialFold::Startup(Startup::Overview));
    let mut m = load(&data().1);
    record(&mut m, root, rel, text, &v);
    let rem = v.remember();
    assert_eq!(initial_for(&m, root, rel, text, &doc.settings, Startup::Content), InitialFold::Remembered(rem));

    let changed = "#+STARTUP: showall\n* A\n** C\n";
    let doc2 = Document::parse(changed.to_string(), &Defaults::default());
    assert_eq!(initial_for(&m, root, rel, changed, &doc2.settings, Startup::Content), InitialFold::Startup(Startup::ShowAll));

    let plain = "* A\n** B\n";
    let doc3 = Document::parse(plain.to_string(), &Defaults::default());
    assert_eq!(initial_for(&m, root, rel, plain, &doc3.settings, Startup::Content), InitialFold::Startup(Startup::Content));
    // Another file or root has no memory.
    assert_eq!(initial_for(&m, root, Path::new("b.org"), text, &doc.settings, Startup::Content), InitialFold::Startup(Startup::ShowAll));
    assert_eq!(initial_for(&m, Path::new("/o"), rel, text, &doc.settings, Startup::Content), InitialFold::Startup(Startup::ShowAll));
}

#[test]
fn memory_survives_save_and_load() {
    let (_t, d) = data();
    let text = "* A\n** B\n";
    let v = view_of(text, InitialFold::Startup(Startup::Overview));
    let mut m = load(&d);
    record(&mut m, Path::new("/r"), Path::new("a.org"), text, &v);
    save(&d, &m).unwrap();
    assert!(d.read("view-state.json").is_some());
    let m2 = load(&d);
    let s = Document::parse(text.to_string(), &Defaults::default()).settings;
    assert_eq!(
        initial_for(&m2, Path::new("/r"), Path::new("a.org"), text, &s, Startup::ShowAll),
        InitialFold::Remembered(v.remember())
    );
    assert!(v.remember().locals.contains(&Local::Folded) || !v.remember().locals.is_empty());
}

#[test]
fn cap_500() {
    let (_t, d) = data();
    let v = view_of("* A\n", InitialFold::Startup(Startup::Overview));
    let mut m = load(&d);
    for i in 0..510 {
        record(&mut m, Path::new("/r"), Path::new(&format!("f{i}.org")), &format!("* A{i}\n"), &v);
    }
    save(&d, &m).unwrap();
    let m2 = load(&d);
    let known = |i: usize| {
        let text = format!("* A{i}\n");
        let s = Document::parse(text.clone(), &Defaults::default()).settings;
        matches!(
            initial_for(&m2, Path::new("/r"), Path::new(&format!("f{i}.org")), &text, &s, Startup::ShowAll),
            InitialFold::Remembered(_)
        )
    };
    assert!((0..10).all(|i| !known(i)), "the least recently recorded are dropped");
    assert!((10..510).all(known), "the newest 500 are kept");
}

#[test]
fn unreadable_memory_is_kept() {
    let (t, d) = data();
    put(&t.path().join("view-state.json"), b"{ not json");
    let mut m = load(&d);
    let text = "* A\n";
    let s = Document::parse(text.to_string(), &Defaults::default()).settings;
    assert_eq!(initial_for(&m, Path::new("/r"), Path::new("a.org"), text, &s, Startup::Overview), InitialFold::Startup(Startup::Overview));
    let v = view_of(text, InitialFold::Startup(Startup::Overview));
    record(&mut m, Path::new("/r"), Path::new("a.org"), text, &v);
    assert!(save(&d, &m).is_err());
    assert_eq!(d.read("view-state.json").as_deref(), Some("{ not json"));
}

fn open(cx: &mut TestAppContext, root: &Path, data: &Path) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.to_path_buf()),
        data_dir: Some(data.to_path_buf()),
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
    (win, ws)
}

fn rows(cx: &TestAppContext, ws: &Entity<Workspace>) -> Vec<(usize, org_view::RowKind)> {
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    ed.read_with(cx, |e, _| e.view().rows().iter().map(|r| (r.line, r.kind)).collect())
}

#[gpui_kit::test]
fn close_and_reopen_keeps_folds(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* A\n** B\nb body\n* C\nc body\n");
    let (win, ws) = open(cx, root.path(), data.path());
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    let before = rows(cx, &ws);
    // Default fold is OVERVIEW: Tab on `* A` shows its children.
    cx.update_window(win, |_, window, cx| {
        ed.read(cx).focus_handle().clone().focus(window, cx);
    })
    .unwrap();
    ed.update(cx, |e, cx| e.set_point(0, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes(win, "tab");
    let folded = rows(cx, &ws);
    assert_ne!(folded, before, "Tab changed the rows");
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.close_tab(window, cx))).unwrap();
    cx.run_until_parked();
    assert!(data.path().join("view-state.json").exists());
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("t.org"), window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(rows(cx, &ws), folded, "the reopened tab has the same rows");
}

fn tab_on_first_heading(cx: &mut TestAppContext, win: AnyWindowHandle, ws: &Entity<Workspace>) {
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| {
        ed.read(cx).focus_handle().clone().focus(window, cx);
    })
    .unwrap();
    ed.update(cx, |e, cx| e.set_point(0, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes(win, "tab");
}

#[gpui_kit::test]
fn tab_toggles_one_level_by_default(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* A\n** B\nb body\n* C\nc body\n");
    let (win, ws) = open(cx, root.path(), data.path());
    let before = rows(cx, &ws);
    tab_on_first_heading(cx, win, &ws);
    let opened = rows(cx, &ws);
    assert_ne!(opened, before);
    cx.simulate_keystrokes(win, "tab");
    assert_eq!(rows(cx, &ws), before, "the second Tab folds again");
}

#[gpui_kit::test]
fn tab_cycles_in_org_mode(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* A\n** B\nb body\n* C\nc body\n");
    let (win, ws) = open(cx, root.path(), data.path());
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("tab_fold", "org", window, cx)))
        .unwrap()
        .unwrap();
    let before = rows(cx, &ws);
    tab_on_first_heading(cx, win, &ws);
    let children = rows(cx, &ws);
    cx.simulate_keystrokes(win, "tab");
    let subtree = rows(cx, &ws);
    assert_ne!(subtree, children, "the second Tab shows the whole subtree");
    cx.simulate_keystrokes(win, "tab");
    assert_eq!(rows(cx, &ws), before, "the third Tab folds");
}
