use en_app::links::link_home;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{point, px, AnyWindowHandle, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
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
}

fn at(text: &str, needle: &str) -> usize {
    text.find(needle).unwrap_or_else(|| panic!("{needle:?} not in text"))
}

const C: &str = "* One\nl2\nl3\nl4\n* Two\nl6\nl7\nl8\nl9\nl10\nl11\nline12 here\nl13\nl14\nl15\n";
const X: &str = "see [[file:sub/c.org::*Two]] and\n[[./sub/c.org::12]] end\n";

#[gpui_kit::test]
fn file_link_with_heading_search(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", X), ("sub/c.org", C)], Preset::Emacs);
    let first = at(X, "file:sub");
    fx.set_point(cx, first);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "sub/c.org");
    assert_eq!(fx.point(cx), at(C, "* Two"));
    // Back returns to the link.
    fx.keys(cx, "alt-[");
    assert_eq!(fx.path(cx), "x.org");
    assert_eq!(fx.point(cx), first);
    // A digits-only option is a line number.
    let second = at(X, "./sub");
    fx.set_point(cx, second);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "sub/c.org");
    assert_eq!(fx.point(cx), at(C, "line12"));
}

#[gpui_kit::test]
fn ctrl_click_follows_and_keeps_point(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", "see [[file:b.org][site]] now\n"), ("b.org", "* B\n")], Preset::Emacs);
    let x_ed = fx.ed(cx);
    let row = x_ed.read_with(cx, |e, _| e.drawn_rows()[0].clone());
    assert_eq!(row.text, "see site now");
    let pos = point(row.origin.x + px(5.25 * 0.6 * 16.), row.origin.y + px(10.));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.simulate_click(pos, if cfg!(target_os = "macos") { Modifiers::command() } else { Modifiers::control() });
    vcx.run_until_parked();
    assert_eq!(fx.path(&vcx), "b.org");
    assert_eq!(x_ed.read_with(&vcx, |e, _| e.point()), 0, "the linking file's point is unchanged");
}

#[gpui_kit::test]
fn file_link_relative_to_linking_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", "[[file:sub/c.org]]\n"), ("sub/c.org", "[[file:../a.org]]\n"), ("a.org", "* A\n")], Preset::Emacs);
    fx.set_point(cx, 4);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "sub/c.org");
    fx.set_point(cx, 4);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "a.org", "{:?}", fx.echo(cx));
}

#[gpui_kit::test]
fn percent_fallback(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", "[[file:my%20notes.org]]\n"), ("my notes.org", "* N\n")], Preset::Emacs);
    fx.set_point(cx, 4);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.path(cx), "my notes.org");
}

#[gpui_kit::test]
fn missing_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", "[[file:nope.org]]\n")], Preset::Emacs);
    fx.set_point(cx, 4);
    fx.keys(cx, "ctrl-c ctrl-o");
    let want = format!("{} does not exist", fx.root.path().join("nope.org").display());
    assert_eq!(fx.echo(cx), Some(want));
    assert_eq!(fx.tabs(cx), vec!["x.org".to_string()]);
}

#[gpui_kit::test]
fn internal_star_link(cx: &mut TestAppContext) {
    let text = "#+STARTUP: showall\n* One\n[[*Two]] and [[*Nope]]\n* Two\n";
    let fx = build(cx, &[("x.org", text)], Preset::Emacs);
    fx.set_point(cx, at(text, "*Two]]"));
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.point(cx), at(text, "* Two\n"), "{:?}", fx.echo(cx));
    fx.set_point(cx, at(text, "*Nope"));
    fx.keys(cx, "ctrl-c ctrl-o");
    let doc = org_core::Document::parse(text.to_string(), &org_core::Defaults::default());
    let want = org_core::find_search(&doc, "*Nope").unwrap_err();
    assert_eq!(fx.echo(cx), Some(want));
}

#[gpui_kit::test]
fn no_link_found(cx: &mut TestAppContext) {
    let fx = build(cx, &[("x.org", "plain text\n")], Preset::Emacs);
    fx.set_point(cx, 3);
    fx.keys(cx, "ctrl-c ctrl-o");
    assert_eq!(fx.echo(cx).as_deref(), Some("No link found"));
}

#[gpui_kit::test]
fn follow_keys_per_preset(cx: &mut TestAppContext) {
    for (preset, keys) in [(Preset::Windows, "f12"), (Preset::MacOs, "ctrl-c ctrl-o")] {
        let fx = build(cx, &[("x.org", "[[file:b.org]]\n"), ("b.org", "* B\n")], preset);
        fx.set_point(cx, 4);
        fx.keys(cx, keys);
        assert_eq!(fx.path(cx), "b.org", "{keys}");
    }
}

#[test]
fn link_home_wsl() {
    assert_eq!(
        link_home(r"\\wsl.localhost\Distro\home\user\org").as_deref(),
        Some(r"\\wsl.localhost\Distro\home\user")
    );
    assert_eq!(link_home(r"\\wsl$\Distro\home\user\org").as_deref(), Some(r"\\wsl$\Distro\home\user"));
    assert_eq!(link_home(r"C:\Users\user\org"), None);
}
