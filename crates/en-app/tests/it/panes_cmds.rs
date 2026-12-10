//! Plan 10, Task 5: the Emacs window commands, driven by their keys.
use en_app::agenda_view::ViewId;
use en_app::panes::SplitDir;
use en_app::saving::writes;
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};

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
    for n in ["a.org", "b.org", "c.org"] {
        put(&root.path().join(n), format!("* {n}\n").as_bytes());
    }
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
    fn agenda(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Todo, window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn panes(&self, cx: &mut TestAppContext) -> usize {
        self.ws.read_with(cx, |w, cx| w.pane_count(cx))
    }
    fn layout(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.layout_for_test(cx))
    }
    /// The open tabs' file names, sorted.
    fn files(&self, cx: &mut TestAppContext) -> Vec<String> {
        let mut v: Vec<String> =
            self.ws.read_with(cx, |w, cx| w.tab_paths(cx).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect());
        v.sort();
        v
    }
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}

#[gpui_kit::test]
fn split_below_and_right(cx: &mut TestAppContext) {
    let fx = build(cx);
    let top = fx.active(cx);
    fx.keys("ctrl-x 2", cx);
    assert_eq!(fx.layout(cx), "col([a.org] [a.org])");
    assert_eq!(fx.panes(cx), 2);
    assert_eq!(fx.active(cx), top, "focus stays in the top pane");
    fx.keys("ctrl-x 3", cx);
    assert_eq!(fx.layout(cx), "col(row([a.org] [a.org]) [a.org])");
    assert_eq!(fx.panes(cx), 3);
    assert_eq!(fx.active(cx), top);

    // From a tab that is not a file the new pane shows the file focused last, and focus stays.
    fx.agenda(cx);
    assert_eq!(fx.active(cx), None, "the agenda is focused");
    fx.keys("ctrl-x 2", cx);
    assert_eq!(fx.panes(cx), 4);
    assert_eq!(fx.views("a.org", cx).len(), 4);
    assert_eq!(fx.active(cx), None, "still the agenda");
}

#[gpui_kit::test]
fn delete_window_moves_tabs_to_neighbour(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    let v = fx.views("a.org", cx);
    fx.focus(&v[1], cx);
    // The closed view is of a dirty file.
    v[1].update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("x", cx);
    });
    fx.open("b.org", cx);
    assert_eq!(fx.panes(cx), 2);
    let before = writes();

    fx.keys("ctrl-x 0", cx);
    assert_eq!(fx.panes(cx), 1);
    assert_eq!(fx.files(cx), ["a.org", "b.org"]);
    assert!(!cx.has_pending_prompt(), "nothing is asked");
    assert_eq!(writes(), before, "nothing is saved");
    assert_eq!(fx.active(cx), Some(v[0].entity_id()), "focus is on the neighbour's active tab");
    assert!(v[0].read_with(cx, |e, cx| e.is_dirty(cx) && e.text(cx).starts_with('x')));

    fx.keys("ctrl-x 0", cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("Attempt to delete minibuffer or sole ordinary window"));
    assert_eq!(fx.files(cx), ["a.org", "b.org"]);
}

#[gpui_kit::test]
fn delete_other_windows_merges(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    let a = fx.views("a.org", cx);
    fx.focus(&a[1], cx);
    fx.open("b.org", cx);
    fx.split(cx);
    let b = fx.views("b.org", cx);
    fx.focus(&b[1], cx);
    fx.open("c.org", cx);
    assert_eq!(fx.panes(cx), 3);
    fx.focus(&b[0], cx);

    fx.keys("ctrl-x 1", cx);
    assert_eq!(fx.panes(cx), 1);
    assert_eq!(fx.files(cx), ["a.org", "b.org", "c.org"]);
    assert_eq!(fx.active(cx), Some(b[0].entity_id()), "the kept pane's tab stays active");
}

#[gpui_kit::test]
fn other_window_cycles_layout_order(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.split(cx);
    // The right pane ends up holding only the agenda.
    let v = fx.views("a.org", cx);
    fx.focus(&v[1], cx);
    fx.agenda(cx);
    fx.keys("ctrl-tab", cx);
    assert_eq!(fx.active(cx), Some(v[1].entity_id()), "back on the pane's file tab");
    fx.keys("ctrl-x k", cx);
    fx.focus(&v[0], cx);
    fx.keys("ctrl-x 2", cx);
    let v = fx.views("a.org", cx);
    assert_eq!(fx.panes(cx), 3, "{}", fx.layout(cx));
    let (top, bottom) = (v[0].entity_id(), v[1].entity_id());
    assert_eq!(fx.active(cx), Some(top));

    fx.keys("ctrl-x o", cx);
    assert_eq!(fx.active(cx), Some(bottom), "the pane below comes next");
    fx.keys("ctrl-x o", cx);
    assert_eq!(fx.active(cx), None, "then the agenda's pane");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), None);
    fx.keys("ctrl-x o", cx);
    assert_eq!(fx.active(cx), Some(top), "and back to the first");
}
