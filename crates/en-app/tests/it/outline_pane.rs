//! Plan 10, Task 9: the outline pane that follows the caret.
use en_app::outline_pane::OutlinePane;
use en_app::panes::{SplitDir, OUTLINE_PANE_PX};
use en_app::workspace::{Args, Workspace};
use en_editor::{EditKind, OrgEditor};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

const A: &str = "* one\nbody\n* two\nbody\n* three\n";

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `a.org` (`a`) is open and `b.org` exists; autosave is off, the preset is Emacs.
fn build(a: &str, cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), a.as_bytes());
    put(&root.path().join("b.org"), b"* bee\n* sea\n");
    put(&data.path().join("settings.json"), br#"{"autosave":false}"#);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.set_preset(Preset::Emacs, cx));
    let fx = Fx { win: win.into(), ws, _root: root, _data: data };
    // Focus listeners run only in an active window.
    cx.update_window(fx.win, |_, window, _| window.activate_window()).unwrap();
    fx.open("a.org", cx);
    fx
}

impl Fx {
    fn open(&self, n: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn split(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.split_pane(SplitDir::Right, window, cx))).unwrap();
        cx.run_until_parked();
    }
    /// `M-x outline-pane`.
    fn toggle(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("pane::outline", window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, keys: &str, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn editor(&self, cx: &mut TestAppContext) -> Entity<OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("an active editor")
    }
    fn focus(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    /// Puts `ed`'s point at the start of `needle`.
    fn go(&self, ed: &Entity<OrgEditor>, needle: &str, cx: &mut TestAppContext) {
        ed.update(cx, |e, cx| {
            let at = e.text(cx).find(needle).expect("needle");
            e.set_point(at, cx);
        });
        cx.run_until_parked();
    }
    fn insert(&self, ed: &Entity<OrgEditor>, at: usize, text: &str, cx: &mut TestAppContext) {
        ed.update(cx, |e, cx| e.apply(vec![org_core::Splice { from: at, to: at, insert: text.into() }], at, EditKind::Yank, cx));
        cx.run_until_parked();
    }
    fn pane(&self, cx: &mut TestAppContext) -> Option<Entity<OutlinePane>> {
        self.ws.read_with(cx, |w, cx| w.outline_pane(cx))
    }
    fn titles(&self, cx: &mut TestAppContext) -> Vec<String> {
        let p = self.pane(cx).expect("outline pane");
        p.read_with(cx, |p, cx| p.titles(cx))
    }
    fn marked(&self, cx: &mut TestAppContext) -> Option<usize> {
        self.pane(cx).expect("outline pane").read_with(cx, |p, _| p.marked_row())
    }
    fn layout(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.layout_for_test(cx))
    }
}

#[gpui_kit::test]
fn outline_pane_follows_caret(cx: &mut TestAppContext) {
    let fx = build(A, cx);
    let a = fx.editor(cx);
    fx.toggle(cx);
    assert_eq!(fx.titles(cx), ["one", "two", "three"]);
    assert_eq!(fx.editor(cx), a, "focus stays on the file");
    assert_eq!(fx.marked(cx), Some(0));
    fx.go(&a, "* two", cx);
    assert_eq!(fx.marked(cx), Some(1));

    // A follower whose heading's number moved under another view's edit is still heard.
    fx.split(cx);
    let b = fx.ws.read_with(cx, |w, cx| w.panels_for_test(cx).iter().filter_map(|p| p.read(cx).editor().cloned()).find(|e| *e != a));
    let b = b.expect("a second view");
    fx.go(&b, "* three", cx);
    fx.insert(&a, 0, "* zero\n", cx);
    fx.focus(&b, cx);
    assert_eq!(fx.marked(cx), Some(3));
    fx.go(&b, "* two", cx);
    assert_eq!(fx.marked(cx), Some(2));
}

#[gpui_kit::test]
fn outline_pane_switches_with_focus(cx: &mut TestAppContext) {
    let fx = build(A, cx);
    fx.split(cx);
    let a = fx.editor(cx);
    fx.toggle(cx);
    // The other file pane is past the outline.
    fx.keys("ctrl-x o", cx);
    fx.keys("ctrl-x o", cx);
    fx.open("b.org", cx);
    assert_eq!(fx.titles(cx), ["bee", "sea"]);
    fx.focus(&a, cx);
    assert_eq!(fx.titles(cx), ["one", "two", "three"]);
}

#[gpui_kit::test]
fn outline_click_jumps(cx: &mut TestAppContext) {
    let fx = build("* one\n* two\n** three\nbody\n", cx);
    let a = fx.editor(cx);
    fx.keys("shift-tab", cx);
    // Line 2 is `** three`.
    let shown = |cx: &mut TestAppContext| a.read_with(cx, |e, _| e.view().rows().iter().any(|r| r.line == 2));
    assert!(!shown(cx), "folded");
    fx.toggle(cx);
    // The click comes with the focus on the outline pane itself.
    fx.keys("ctrl-x o", cx);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.editor().cloned()), None);
    assert_eq!(fx.titles(cx), ["one", "two", "three"], "still the file focused last");

    let pane = fx.pane(cx).unwrap();
    cx.update_window(fx.win, |_, window, cx| pane.update(cx, |p, cx| p.activate(2, window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(fx.editor(cx), a, "that view is focused");
    a.read_with(cx, |e, cx| assert_eq!(e.point(), e.text(cx).find("** three").unwrap()));
    assert!(shown(cx), "unfolded");
    assert_eq!(fx.marked(cx), Some(2));
}

#[gpui_kit::test]
fn outline_typing_body_no_rebuild(cx: &mut TestAppContext) {
    let fx = build(&format!("#+STARTUP: showall\n{A}"), cx);
    let a = fx.editor(cx);
    fx.go(&a, "body", cx);
    assert!(a.read_with(cx, |e, cx| e.text(cx)[e.point()..].starts_with("body")), "in the body");
    fx.toggle(cx);
    let rebuilds = |cx: &mut TestAppContext| fx.pane(cx).unwrap().read_with(cx, |p, _| p.rebuilds());
    let before = rebuilds(cx);
    for _ in 0..50 {
        a.update(cx, |e, cx| {
            e.insert_at_point("x", cx);
        });
    }
    cx.run_until_parked();
    assert!(a.read_with(cx, |e, cx| e.text(cx).contains(&"x".repeat(50))), "typed");
    assert_eq!(rebuilds(cx), before);
    let end = a.read_with(cx, |e, cx| e.text(cx).len());
    fx.insert(&a, end, "* four\n", cx);
    assert_eq!(rebuilds(cx), before + 1);
    assert_eq!(fx.titles(cx), ["one", "two", "three", "four"]);
}

#[gpui_kit::test]
fn outline_pane_toggles(cx: &mut TestAppContext) {
    let fx = build(A, cx);
    fx.split(cx);
    let a = fx.editor(cx);
    let layout = fx.layout(cx);
    fx.toggle(cx);
    assert_eq!(fx.layout(cx), "row([a.org] [Outline] [a.org])");
    let sizes = fx.ws.read_with(cx, |w, cx| w.split_sizes_for_test(cx));
    assert!(sizes.iter().any(|s| s.get(1) == Some(&Some(OUTLINE_PANE_PX))), "{sizes:?}");
    fx.toggle(cx);
    assert_eq!(fx.layout(cx), layout);
    assert_eq!(fx.editor(cx), a);
    assert!(fx.pane(cx).is_none());

    // `C-x 1` closes it rather than making it a tab of a file pane.
    fx.toggle(cx);
    fx.keys("ctrl-x 1", cx);
    assert!(fx.pane(cx).is_none());
    assert_eq!(fx.layout(cx), "[a.org]");

    // Nor does `C-x 0` move the last file pane's tab into it.
    fx.toggle(cx);
    fx.keys("ctrl-x 0", cx);
    assert_eq!(fx.layout(cx), "row([a.org] [Outline])");
    fx.toggle(cx);

    fx.keys("ctrl-x k", cx);
    fx.toggle(cx);
    assert!(fx.pane(cx).is_none());
    assert_eq!(fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).as_deref(), Some("No file to outline"));
}
