use en_app::minibuffer::MbRow;
use en_app::settings::Settings;
use en_app::settings_page::value_text;
use en_app::workspace::{Args, Workspace};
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
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// A root holding `files`; `open` are opened in order (the last is active). `scope` is the `refile_scope` value.
fn build(cx: &mut TestAppContext, files: &[(&str, &str)], open: &[&str], scope: Option<&str>) -> Fx {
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
    if let Some(v) = scope {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("refile_scope", v, window, cx))).unwrap().unwrap();
    }
    for n in open {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
        cx.run_until_parked();
    }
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
    fn disk(&self, n: &str) -> String {
        std::fs::read_to_string(self.root.path().join(n)).unwrap()
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn selected(&self, cx: &TestAppContext) -> Option<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows()).into_iter().find_map(|r| match r {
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
    /// Point on the first heading of the active buffer, then the refile picker.
    fn refile(&self, cx: &mut TestAppContext) {
        self.ed(cx).update(cx, |e, cx| e.set_point(0, cx));
        cx.run_until_parked();
        self.keys(cx, "ctrl-c ctrl-w");
    }
}

#[gpui_kit::test]
fn file_scope_default_lists_only_current(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* S\n* X\n"), ("b.org", "* T\n")], &["a.org"], None);
    fx.refile(cx);
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "a.org/X"), "{c:?}");
    assert!(!c.iter().any(|t| t.starts_with("b.org")), "{c:?}");
}

#[gpui_kit::test]
fn folder_scope_lists_other_files(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* S\n* X\n"), ("b.org", "* T\n")], &["a.org"], Some("folder"));
    fx.refile(cx);
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "b.org"), "{c:?}");
    assert!(c.iter().any(|t| t == "b.org/T"), "{c:?}");
    assert!(c.iter().any(|t| t == "a.org/X"), "{c:?}");
}

#[gpui_kit::test]
fn own_subtree_not_listed_folder(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* S\n** s\n* X\n"), ("b.org", "* T\n")], &["a.org"], Some("folder"));
    fx.refile(cx);
    let c = fx.cands(cx);
    assert!(c.iter().any(|t| t == "a.org/X"), "{c:?}");
    assert!(c.iter().any(|t| t == "b.org/T"), "{c:?}");
    assert!(!c.iter().any(|t| t == "a.org/S" || t == "a.org/S/s"), "{c:?}");
}

#[gpui_kit::test]
fn refile_to_other_closed_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* S\n* X\n"), ("b.org", "* T\n")], &["a.org"], Some("folder"));
    fx.refile(cx);
    fx.type_(cx, "b.org/T");
    assert_eq!(fx.selected(cx).as_deref(), Some("b.org/T"), "{:?}", fx.cands(cx));
    fx.keys(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fx.disk("b.org"), "* T\n** S\n");
    assert_eq!(fx.text(cx), "* X\n");
    assert_eq!(fx.disk("a.org"), "* X\n", "the source is saved");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved S to b.org"));
}

#[gpui_kit::test]
fn refile_to_other_open_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* S\n* X\n"), ("b.org", "* T\n")], &["b.org", "a.org"], Some("folder"));
    fx.refile(cx);
    fx.type_(cx, "b.org/T");
    fx.keys(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fx.disk("b.org"), "* T\n** S\n", "the target is saved");
    assert_eq!(fx.disk("a.org"), "* X\n");
    assert_eq!(fx.text(cx), "* X\n");
}

#[test]
fn refile_scope_setting_is_lenient() {
    let s: Settings = serde_json::from_str(r#"{"refile_scope":"bogus"}"#).unwrap();
    assert_eq!(value_text(&s, "refile_scope").as_deref(), Some("This file"));
    let s: Settings = serde_json::from_str(r#"{"refile_scope":"folder"}"#).unwrap();
    assert_eq!(value_text(&s, "refile_scope").as_deref(), Some("Whole folder"));
    assert_eq!(value_text(&Settings::default(), "refile_scope").as_deref(), Some("This file"));
}
