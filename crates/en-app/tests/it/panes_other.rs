//! Plan 10, Task 6: the other pane, opening in the focused pane, and pane resize.
use en_app::agenda_view::ViewId;
use en_app::minibuffer::MbRow;
use en_app::panes::SplitDir;
use en_app::sidebar_rows::RowKind;
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::path::{Path, PathBuf};

const A: &str = "* Intro\n* TODO Child\nbody\n";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `a.org`, `b.org` and `c.org` exist, `a.org` is open, autosave is off, the preset is Emacs.
fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A.as_bytes());
    put(&root.path().join("b.org"), b"* B\n");
    put(&root.path().join("c.org"), b"* C\n");
    put(&data.path().join("settings.json"), br#"{"autosave":false,"minibuffer_reverse":false}"#);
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
    let fx = Fx { win: win.into(), ws, root, _data: data };
    // Focus listeners run only in an active window.
    cx.update_window(fx.win, |_, window, _| window.activate_window()).unwrap();
    fx.open("a.org", cx);
    fx
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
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
    fn keys(&self, keys: &str, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn type_(&self, text: &str, cx: &mut TestAppContext) {
        cx.simulate_input(self.win, text);
        cx.run_until_parked();
    }
    fn views(&self, n: &str, cx: &mut TestAppContext) -> Vec<Entity<OrgEditor>> {
        let p = self.path(n);
        self.ws.read_with(cx, |w, cx| w.views_of(&p, cx).iter().map(|t| t.read(cx).editor().cloned().expect("editor")).collect())
    }
    fn focus(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(self.active(cx), Some(ed.entity_id()), "that view is the active one");
    }
    fn active(&self, cx: &mut TestAppContext) -> Option<gpui_kit::EntityId> {
        self.ws.read_with(cx, |w, _| w.editor().map(|e| e.entity_id()))
    }
    fn active_path(&self, cx: &mut TestAppContext) -> Option<PathBuf> {
        self.ws.read_with(cx, |w, cx| w.active_path(cx))
    }
    fn layout(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.layout_for_test(cx))
    }
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn candidates(&self, cx: &mut TestAppContext) -> Vec<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, .. } => Some(text),
                MbRow::Header(_) => None,
            })
            .collect()
    }
    /// `C-x 4 f`, the file's name typed after the offered directory, Enter.
    fn find_file_other(&self, n: &str, cx: &mut TestAppContext) {
        self.keys("ctrl-x 4 f", cx);
        assert!(self.ws.read_with(cx, |w, _| w.minibuffer().is_some()), "a prompt opens");
        self.type_(n, cx);
        self.keys("enter", cx);
    }
}

#[gpui_kit::test]
fn find_file_other_window(cx: &mut TestAppContext) {
    let fx = build(cx);
    let left = fx.views("a.org", cx)[0].clone();
    fx.find_file_other("b.org", cx);
    assert_eq!(fx.layout(cx), "row([a.org] [b.org])");
    assert_eq!(fx.active_path(cx), Some(fx.path("b.org")), "the new pane is focused");
    assert_eq!(left.read_with(cx, |e, cx| (e.text(cx).to_string(), e.point())), (A.to_string(), 0));

    fx.focus(&left, cx);
    fx.find_file_other("c.org", cx);
    assert_eq!(fx.layout(cx), "row([a.org] [b.org c.org])", "the same right pane");
    assert_eq!(fx.active_path(cx), Some(fx.path("c.org")));
}

#[gpui_kit::test]
fn switch_buffer_other_window(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    assert_eq!(fx.views("a.org", cx).len(), 2);
    let v = fx.views("a.org", cx);
    fx.focus(&v[0], cx);
    fx.keys("ctrl-x 4 b", cx);
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_some()), "a prompt opens");
    assert_eq!(fx.candidates(cx).iter().filter(|t| *t == "a.org").count(), 1, "{:?}", fx.candidates(cx));
    fx.type_("a.org", cx);
    fx.keys("enter", cx);
    assert_eq!(fx.layout(cx), "row([a.org] [a.org])", "the other pane already shows it");
    assert_eq!(fx.active(cx), Some(v[1].entity_id()));
}

#[gpui_kit::test]
fn open_file_shows_in_focused_pane(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    let a = fx.views("a.org", cx);
    fx.focus(&a[1], cx);
    fx.open("b.org", cx);
    fx.focus(&a[0], cx);
    assert_eq!(fx.layout(cx), "row([a.org] [a.org b.org])");

    let b = fx.path("b.org");
    let expect = |fx: &Fx, cx: &mut TestAppContext| fx.ws.read_with(cx, |w, _| format!("{:?}", w.file_state(&b).map(|f| &f.expect)));
    let before = expect(&fx, cx);
    // The disk moves on unseen: a second read, or a second file state, would show it.
    put(&b, b"* changed on disk\n");
    let ix = fx
        .ws
        .read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| matches!(&r.kind, RowKind::File { rel } if rel == Path::new("b.org"))))
        .expect("b.org in the tree");
    let ws = fx.ws.clone();
    // Checked before anything else runs: a pending read would not have a view yet.
    let views = cx
        .update_window(fx.win, |_, window, cx| {
            ws.update(cx, |w, cx| {
                w.click_row(ix, window, cx);
                w.views_of(&b, cx).len()
            })
        })
        .unwrap();
    assert_eq!(views, 2, "the view is there at once: b.org was never pending");
    cx.run_until_parked();
    assert_eq!(fx.layout(cx), "row([a.org b.org] [a.org b.org])");
    assert_eq!(fx.active_path(cx), Some(b.clone()));
    assert_eq!(expect(&fx, cx), before, "one file state");
    for v in fx.views("b.org", cx) {
        assert_eq!(v.read_with(cx, |e, cx| e.text(cx).to_string()), "* B\n");
    }
}

#[gpui_kit::test]
fn agenda_tab_uses_other_pane(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    let a = fx.views("a.org", cx);
    fx.focus(&a[1], cx);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Todo, window, cx))).unwrap();
    cx.run_until_parked();
    let layout = fx.layout(cx);
    assert_eq!(layout, "row([a.org] [a.org *All TODOs* (1)])");

    fx.keys("tab", cx);
    assert_eq!(fx.layout(cx), layout, "the agenda's pane is as it was");
    assert_eq!(fx.active(cx), Some(a[0].entity_id()), "the other pane's view is focused");
    assert_eq!(a[0].read_with(cx, |e, _| e.point()), A.find("* TODO Child").unwrap());
    assert_eq!(a[1].read_with(cx, |e, _| e.point()), 0, "the agenda pane's view did not move");
}

#[gpui_kit::test]
fn resize_and_balance(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    // One frame at a known size, so the panes have bounds before the first key.
    let vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(800.)));
    vcx.run_until_parked();
    // The left pane's share of the side-by-side split (an unsized split is shared equally).
    let share = |cx: &mut TestAppContext| {
        let sizes = fx.ws.read_with(cx, |w, cx| w.split_sizes_for_test(cx));
        assert_eq!(sizes.len(), 1, "one split: {sizes:?}");
        match sizes[0][..] {
            [Some(a), Some(b)] => a / (a + b),
            [None, None] => 0.5,
            _ => panic!("{sizes:?}"),
        }
    };
    fx.keys("ctrl-x } ctrl-x }", cx);
    let wide = share(cx);
    assert!((wide - 0.6).abs() < 0.01, "two steps of 5%: {wide}");
    fx.keys("ctrl-x +", cx);
    let even = share(cx);
    assert!((even - 0.5).abs() < 0.01, "balanced: {even}");
    fx.keys("ctrl-x ^", cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("No pane to resize against"));
}
