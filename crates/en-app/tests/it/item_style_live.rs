#![allow(dead_code)]
//! #254: a picker change shows on the row and the tab at once.
use en_app::file_style::{StyleChoice, StyleOutcome, StyleTarget};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use en_app::item_style::Swatch;
use std::path::{Path, PathBuf};

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    ws: Entity<Workspace>,
    win: AnyWindowHandle,
    root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &[u8])], open: &[&str]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { ws, win: win.into(), root, data };
    cx.run_until_parked();
    for n in open {
        let (ws, n) = (fx.ws.clone(), n.to_string());
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fx
}

fn choice(icon: Option<&str>, color: Option<&str>) -> StyleChoice {
    StyleChoice { icon: icon.map(Into::into), color: color.map(Into::into) }
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.path(n)).unwrap()
    }
    fn mtime(&self, n: &str) -> std::time::SystemTime {
        std::fs::metadata(self.path(n)).unwrap().modified().unwrap()
    }
    fn set(&self, cx: &mut TestAppContext, t: StyleTarget, c: StyleChoice) -> StyleOutcome {
        let task = self.ws.update(cx, |w, cx| w.set_item_style(t, c, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(task)
    }
    fn file(&self, cx: &mut TestAppContext, n: &str, c: StyleChoice) -> StyleOutcome {
        self.set(cx, StyleTarget::File(self.path(n)), c)
    }
    fn ed(&self, cx: &TestAppContext, n: &str) -> Entity<en_editor::OrgEditor> {
        let full = self.path(n);
        self.ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor")
    }
    fn buf(&self, cx: &TestAppContext, n: &str) -> String {
        self.ed(cx, n).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn lock(&self, n: &str) {
        let link = self.path(&format!(".#{n}"));
        std::os::unix::fs::symlink("me@host.1234:1700000000", link).unwrap(); // gate: allowed
    }
    fn entry_icon(&self, cx: &TestAppContext, n: &str) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.index_for_test().and_then(|ix| ix.files.get(Path::new(n)).and_then(|f| f.icon.clone())))
    }
}


fn row_style(fx: &Fx, cx: &TestAppContext, label: &str) -> (Option<&'static str>, Option<en_app::item_style::ItemColor>) {
    fx.ws.read_with(cx, |w, _| {
        let r = w.sidebar_rows().iter().find(|r| r.label == label).expect("row");
        (r.style.and_then(|s| s.icon.map(|i| i.id)), r.style.and_then(|s| s.color))
    })
}

fn tab_style(fx: &Fx, cx: &TestAppContext, n: &str) -> (Option<&'static str>, Option<en_app::item_style::ItemColor>) {
    let p = fx.path(n);
    fx.ws.read_with(cx, |w, _| {
        let s = w.tab_style(&p);
        (s.and_then(|s| s.icon.map(|i| i.id)), s.and_then(|s| s.color))
    })
}

fn open_picker(fx: &Fx, cx: &mut TestAppContext, t: StyleTarget) -> Entity<en_app::icon_picker::IconPicker> {
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_style_picker(t, window, cx))).unwrap();
    cx.run_until_parked();
    fx.ws.read_with(cx, |w, _| w.style_picker()).expect("picker open")
}

// No run_until_parked after a pick on an open file: nothing may be needed (no autosave, no re-index).
#[gpui_kit::test]
fn open_file_pick_shows_on_row_and_tab_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &["a.org"]);
    let pk = open_picker(&fx, cx, StyleTarget::File(fx.path("a.org")));
    pk.update(cx, |p, cx| p.pick_icon("scroll", cx));
    assert_eq!(row_style(&fx, cx, "T").0, Some("scroll"));
    assert_eq!(tab_style(&fx, cx, "a.org").0, Some("scroll"));
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Red, cx));
    assert_eq!(row_style(&fx, cx, "T").1, Some(en_app::item_style::ItemColor::Swatch(Swatch::Red)));
    assert_eq!(tab_style(&fx, cx, "a.org").1, Some(en_app::item_style::ItemColor::Swatch(Swatch::Red)));
    pk.update(cx, |p, cx| p.pick_default(cx));
    assert_eq!(row_style(&fx, cx, "T"), (None, None));
    assert_eq!(tab_style(&fx, cx, "a.org"), (None, None));
    assert_eq!(fx.disk("a.org"), b"#+TITLE: T\n* H\n", "nothing written");
}

#[gpui_kit::test]
fn open_file_undo_of_a_pick_shows_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &["a.org"]);
    let pk = open_picker(&fx, cx, StyleTarget::File(fx.path("a.org")));
    pk.update(cx, |p, cx| p.pick_icon("scroll", cx));
    assert_eq!(row_style(&fx, cx, "T").0, Some("scroll"));
    let ed = fx.ed(cx, "a.org");
    cx.update_window(fx.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    assert_eq!(row_style(&fx, cx, "T"), (None, None));
    assert_eq!(tab_style(&fx, cx, "a.org"), (None, None));
}

#[gpui_kit::test]
fn closed_file_pick_shows_once_its_write_resolves(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n")], &[]);
    let pk = open_picker(&fx, cx, StyleTarget::File(fx.path("a.org")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    assert_eq!(row_style(&fx, cx, "a.org").0, Some("star"));
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Blue, cx));
    cx.run_until_parked();
    assert_eq!(row_style(&fx, cx, "a.org").1, Some(en_app::item_style::ItemColor::Swatch(Swatch::Blue)));
    pk.update(cx, |p, cx| p.pick_default(cx));
    cx.run_until_parked();
    assert_eq!(row_style(&fx, cx, "a.org"), (None, None));
}

#[gpui_kit::test]
fn folder_pick_shows_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, &[("proj/c.org", b"* C\n")], &[]);
    let pk = open_picker(&fx, cx, StyleTarget::Folder(PathBuf::from("proj")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    assert_eq!(row_style(&fx, cx, "proj").0, Some("star"));
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Green, cx));
    assert_eq!(row_style(&fx, cx, "proj").1, Some(en_app::item_style::ItemColor::Swatch(Swatch::Green)));
    pk.update(cx, |p, cx| p.pick_default(cx));
    assert_eq!(row_style(&fx, cx, "proj"), (None, None));
}
