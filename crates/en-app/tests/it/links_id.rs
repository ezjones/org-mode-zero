use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `files` are written under the root first; `x.org` is the file opened.
fn build(cx: &mut TestAppContext, files: &[(&str, &str)], preset: Preset) -> Fx {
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
    let fx = Fx { win, ws, root, _data: data };
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.set_preset(preset, cx));
    fx.open(cx, "x.org");
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, rel: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(rel), window, cx))).unwrap();
        cx.run_until_parked();
        let ed = self.ed(cx);
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn point(&self, cx: &TestAppContext) -> usize {
        self.ed(cx).read_with(cx, |e, _| e.point())
    }
    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        self.ed(cx).update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }
    fn path(&self, cx: &TestAppContext) -> String {
        let p = self.ed(cx).read_with(cx, |e, cx| e.path(cx).cloned()).expect("path");
        p.strip_prefix(self.root.path()).unwrap().to_string_lossy().replace('\\', "/")
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn tabs(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.tab_titles(cx))
    }
    fn set(&self, cx: &mut TestAppContext, key: &str, value: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting(key, value, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
}

fn at(text: &str, needle: &str) -> usize {
    text.find(needle).unwrap_or_else(|| panic!("{needle:?} not in text"))
}

const B: &str = "* S\n* T\n:PROPERTIES:\n:ID: X\n:END:\nbody\n";
const LINK: &str = "go [[id:X][there]] now\n";

#[gpui_kit::test]
fn c_c_c_o_follows_id_to_other_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", LINK), ("b.org", B)], Preset::Emacs);
    fx.set_point(cx, 6);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "b.org", "{:?}", fx.echo(cx));
    assert_eq!(fx.point(cx), at(B, "* T"));
    fx.keys(cx, "alt-[");
    assert_eq!(fx.path(cx), "x.org");
    assert_eq!(fx.point(cx), 6);
}

#[gpui_kit::test]
fn id_in_dirty_buffer_uses_live_offset(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", LINK), ("b.org", B)], Preset::Emacs);
    fx.open(cx, "b.org");
    fx.set_point(cx, 0);
    fx.ed(cx).update(cx, |e, cx| e.insert_at_point("* NEW\n", cx));
    cx.run_until_parked();
    fx.open(cx, "x.org");
    fx.set_point(cx, 6);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "b.org", "{:?}", fx.echo(cx));
    let live = fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string());
    assert!(live.starts_with("* NEW\n* S\n"));
    assert_eq!(fx.point(cx), at(&live, "* T"));
}

#[gpui_kit::test]
fn file_level_id_opens_file(cx: &mut TestAppContext) {
    let top = ":PROPERTIES:\n:ID: F\n:END:\n* H\nbody\n";
    let fx = build(cx, &[("x.org", "[[id:F]]\n"), ("f.org", top)], Preset::Emacs);
    fx.set_point(cx, 4);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "f.org", "{:?}", fx.echo(cx));
}

#[gpui_kit::test]
fn duplicate_id_says_so(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", LINK), ("b.org", B), ("c.org", B)], Preset::Emacs);
    fx.set_point(cx, 6);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "b.org");
    let echo = fx.echo(cx).unwrap_or_default();
    assert!(echo.contains("Duplicate ID"), "{echo:?}");
}

#[gpui_kit::test]
fn unknown_id(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", "[[id:nope]]\n")], Preset::Emacs);
    fx.set_point(cx, 4);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.echo(cx).as_deref(), Some("Cannot find entry with ID \"nope\""));
    assert_eq!(fx.tabs(cx), vec!["x.org".to_string()]);
}

#[gpui_kit::test]
fn follow_narrows_when_set(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", LINK), ("b.org", B)], Preset::Emacs);
    fx.set_point(cx, 6);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "b.org");
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.view().narrowed()), None, "off by default");
    fx.open(cx, "x.org");
    fx.set(cx, "follow_link_narrows", "true");
    fx.set_point(cx, 6);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "b.org");
    let r = fx.ed(cx).read_with(cx, |e, _| e.view().narrowed()).expect("narrowed");
    assert_eq!(r.start, at(B, "* T"));
}
