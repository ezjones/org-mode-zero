use en_app::workspace::{Args, Workspace};
use gpui_kit::{rgb, AnyWindowHandle, AppContext as _, Entity, Hsla, TestAppContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    _win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext, settings: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\nbody\n");
    put(&data.path().join("settings.json"), settings.as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    cx.update_window(win, |_, window, cx| {
        ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    Fx { _win: win, ws, _root: root, data }
}

impl Fx {
    fn level1(&self, cx: &mut TestAppContext) -> Hsla {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.read_with(cx, |e, _| e.theme().heading(1).1)
    }
    fn saved(&self) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(self.data.path().join("settings.json")).unwrap()).unwrap()
    }
}

#[gpui_kit::test]
fn set_theme_applies_and_saves(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    fx.ws.update(cx, |w, cx| w.set_theme("doom-dracula", cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.theme_id()), "doom-dracula");
    assert_eq!(fx.level1(cx), Hsla::from(rgb(0xff79c6)));
    assert_eq!(fx.saved()["theme"], "doom-dracula");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).as_deref(), Some("Theme: Doom Dracula"));
}

#[gpui_kit::test]
fn preview_then_restore(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    fx.ws.update(cx, |w, cx| w.preview_theme("doom-gruvbox", cx)).unwrap();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.theme_id()), "doom-gruvbox");
    assert_eq!(fx.saved()["theme"], "doom-one");
    fx.ws.update(cx, |w, cx| w.restore_theme(cx));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.theme_id()), "doom-one");
    assert_eq!(fx.level1(cx), Hsla::from(rgb(0x51afef)));
}

#[gpui_kit::test]
fn system_follows_appearance(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"system"}"#);
    fx.ws.update(cx, |w, cx| w.appearance_changed(false, cx));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.theme_id()), "doom-one-light");
    fx.ws.update(cx, |w, cx| w.appearance_changed(true, cx));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.theme_id()), "doom-molokai");
}

#[gpui_kit::test]
fn bad_theme_is_err(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    let r = fx.ws.update(cx, |w, cx| w.set_theme("nope", cx));
    assert_eq!(r, Err("no theme nope".to_string()));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.theme_id()), "doom-one");
    assert_eq!(fx.saved()["theme"], "doom-one");
}
