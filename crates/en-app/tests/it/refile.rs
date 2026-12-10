use en_app::completing::Payload;
use en_app::minibuffer::MbRow;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
use std::time::Duration;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, text: &str, preset: Preset) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("x.org"), text);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, _root: root, _data: data };
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.set_preset(preset, cx));
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("x.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ed(cx);
    cx.update_window(win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn type_(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.win, text);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn text(&self, cx: &mut TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        self.ed(cx).update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn prompt(&self, cx: &TestAppContext) -> Option<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned())?;
        Some(mb.read_with(cx, |m, _| m.prompt_line()))
    }
    fn selected(&self, cx: &TestAppContext) -> Option<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
            .into_iter()
            .find_map(|r| match r {
                MbRow::Cand { text, selected: true, .. } => Some(text),
                _ => None,
            })
    }
    fn cands(&self, cx: &TestAppContext) -> Vec<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, .. } => Some(text),
                MbRow::Header(_) => None,
            })
            .collect()
    }
}

#[gpui_kit::test]
fn refile_into_heading(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n** b\n* C\n", Preset::Emacs);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-c ctrl-w");
    assert!(fx.prompt(cx).expect("picker").contains("Refile to: "));
    fx.type_(cx, "x.org/B");
    assert_eq!(fx.selected(cx).as_deref(), Some("x.org/B"), "{:?}", fx.cands(cx));
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "* B\n** b\n** A\n* C\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved A"));
    fx.keys(cx, "ctrl-/");
    assert_eq!(fx.text(cx), "* A\n* B\n** b\n* C\n");
}

#[gpui_kit::test]
fn refile_to_file_top(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n** b\n* C\n", Preset::Emacs);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-c ctrl-w");
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "x.org"), "{c:?}");
    fx.type_(cx, "x.org");
    assert_eq!(fx.selected(cx).as_deref(), Some("x.org"));
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "* B\n** b\n* C\n* A\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved A"));
}

#[gpui_kit::test]
fn own_subtree_not_listed(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n** a\n* B\n", Preset::Emacs);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-c ctrl-w");
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "x.org/B"), "{c:?}");
    assert!(!c.iter().any(|t| t == "x.org/A" || t == "x.org/A/a"), "{c:?}");
    let _ = Payload::None;
}

#[gpui_kit::test]
fn refile_stale_version_refused(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n", Preset::Emacs);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-c ctrl-w");
    fx.type_(cx, "x.org/B");
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(e.text(cx).len(), cx);
        e.insert_at_point("z", cx);
    });
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "* A\n* B\nz");
    assert_eq!(fx.echo(cx).as_deref(), Some("The outline changed; nothing was moved"));
}

#[gpui_kit::test]
fn refile_keys_per_preset(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n* B\n", Preset::Windows);
    fx.set_point(cx, 0);
    fx.keys(cx, "ctrl-shift-r");
    assert!(fx.prompt(cx).is_some_and(|p| p.contains("Refile to: ")));
    fx.keys(cx, "escape");
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::MacOs, cx));
    fx.keys(cx, "ctrl-c ctrl-w");
    assert!(fx.prompt(cx).is_some_and(|p| p.contains("Refile to: ")));
}

#[gpui_kit::test]
fn refile_needs_a_heading(cx: &mut TestAppContext) {
    let fx = build(cx, "pre\n* A\n", Preset::Emacs);
    fx.set_point(cx, 1);
    fx.keys(cx, "ctrl-c ctrl-w");
    assert!(fx.prompt(cx).is_none());
    assert_eq!(fx.echo(cx).as_deref(), Some("Not on a heading"));
}
