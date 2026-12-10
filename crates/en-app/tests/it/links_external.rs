use en_app::reveal::{self, Os};
use std::cell::RefCell;
use std::rc::Rc;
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
    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        self.ed(cx).update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}


type Calls = Rc<RefCell<Vec<Vec<String>>>>;

/// Replaces the opener with a recorder: nothing is spawned.
fn record() -> Calls {
    let calls: Calls = Rc::default();
    let c = calls.clone();
    reveal::set_opener(Box::new(move |argv: &[String]| {
        c.borrow_mut().push(argv.to_vec());
        Ok(())
    }));
    calls
}

fn follow_at(fx: &Fx, cx: &mut TestAppContext, p: usize) {
    fx.set_point(cx, p);
    fx.keys(cx, "ctrl-c ctrl-o");
}

fn open(t: &str) -> Vec<String> {
    reveal::open_argv(reveal::current_os(), t)
}

#[test]
fn open_argv_per_platform() {
    assert_eq!(reveal::open_argv(Os::Windows, "a b"), vec!["explorer.exe", "a b"]);
    assert_eq!(reveal::open_argv(Os::MacOs, "a"), vec!["open", "a"]);
    assert_eq!(reveal::open_argv(Os::Linux, "a"), vec!["xdg-open", "a"]);
}

#[gpui_kit::test]
fn web_link_opens_browser(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "see [[https://example.org/a?b=1&c=2%20x][x]] ok\n")], Preset::Emacs);
    follow_at(&fx, cx, 8);
    assert_eq!(*calls.borrow(), vec![open("https://example.org/a?b=1&c=2%20x")], "{:?}", fx.echo(cx));
}

#[gpui_kit::test]
fn url_with_ampersand_one_arg(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "[[https://e.org/?a=1&b=2;rm][x]]\n")], Preset::Emacs);
    follow_at(&fx, cx, 4);
    let c = calls.borrow();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].len(), 2);
    assert_eq!(c[0][1], "https://e.org/?a=1&b=2;rm");
}

#[gpui_kit::test]
fn bad_url_refused(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "[[https://e.org/a\"b][x]]\n[[https://e.org/a b][y]]\n")], Preset::Emacs);
    follow_at(&fx, cx, 4);
    assert!(calls.borrow().is_empty());
    assert!(fx.echo(cx).is_some_and(|e| e.contains("Not opening")), "{:?}", fx.echo(cx));
}

#[gpui_kit::test]
fn pdf_link_opens(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "[[pdf:doc.pdf::3]]\n[[file:doc.pdf]]\n"), ("doc.pdf", "%PDF")], Preset::Emacs);
    let want = open(&fx.root.path().join("doc.pdf").to_string_lossy());
    follow_at(&fx, cx, 4);
    assert_eq!(*calls.borrow(), vec![want.clone()], "{:?}", fx.echo(cx));
    follow_at(&fx, cx, 24);
    assert_eq!(*calls.borrow(), vec![want.clone(), want]);
}

#[gpui_kit::test]
fn exe_link_reveals_not_opens(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "[[file:tool.exe]]\n"), ("tool.exe", "MZ")], Preset::Emacs);
    let full = fx.root.path().join("tool.exe");
    follow_at(&fx, cx, 4);
    assert_eq!(*calls.borrow(), vec![reveal::argv(reveal::current_os(), &full)]);
    assert_ne!(calls.borrow()[0], open(&full.to_string_lossy()));
    assert!(fx.echo(cx).is_some_and(|e| e.contains("shown in the file manager")), "{:?}", fx.echo(cx));
}

#[gpui_kit::test]
fn elisp_link_never_runs(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "[[elisp:(delete-file \"x\")]]\n[[shell:rm x]]\n"), ("x", "keep")], Preset::Emacs);
    follow_at(&fx, cx, 4);
    assert!(fx.echo(cx).is_some_and(|e| e == "Links of type elisp: are not followed yet"), "{:?}", fx.echo(cx));
    follow_at(&fx, cx, 40);
    assert!(fx.echo(cx).is_some_and(|e| e == "Links of type shell: are not followed yet"), "{:?}", fx.echo(cx));
    assert!(calls.borrow().is_empty());
    assert!(fx.root.path().join("x").exists());
}

#[gpui_kit::test]
fn bare_url_follows(cx: &mut TestAppContext) {
    let calls = record();
    let fx = build(cx, &[("x.org", "go to https://example.org/p now\n")], Preset::Emacs);
    follow_at(&fx, cx, 12);
    assert_eq!(*calls.borrow(), vec![open("https://example.org/p")], "{:?}", fx.echo(cx));
}
