use en_app::minibuffer::MbRow;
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
    _home: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("notes/roof.org"), "* Roof\n");
    put(&root.path().join("a.org"), "* A\n");
    put(&root.path().join("b.org"), "* B\n");
    put(&data.path().join("settings.json"), r#"{"minibuffer_reverse": false}"#);
    put(&home.path().join("hfile.org"), "* H\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data.path().to_path_buf()),
        home: Some(home.path().to_path_buf()),
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, root, _home: home, _data: data };
    cx.run_until_parked();
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.focus_workspace(window, cx))).unwrap();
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
        self.park(cx);
    }
    fn park(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn open(&self, cx: &mut TestAppContext, name: &str) {
        let ws = self.ws.clone();
        let name = name.to_string();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&name), window, cx))).unwrap();
        self.park(cx);
    }
    fn run(&self, cx: &mut TestAppContext, id: &'static str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx)).unwrap()).unwrap();
        self.park(cx);
    }
    fn rows(&self, cx: &TestAppContext) -> Vec<MbRow> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
    }
    fn cand_texts(&self, cx: &TestAppContext) -> Vec<String> {
        self.rows(cx)
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, .. } => Some(text),
                MbRow::Header(_) => None,
            })
            .collect()
    }
    fn headers(&self, cx: &TestAppContext) -> Vec<String> {
        self.rows(cx)
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Header(h) => Some(h),
                MbRow::Cand { .. } => None,
            })
            .collect()
    }
    fn input(&self, cx: &TestAppContext) -> String {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, cx| m.input_text(cx))
    }
    /// Candidate texts with the input's directory part removed.
    fn names(&self, cx: &TestAppContext) -> Vec<String> {
        let input = self.input(cx);
        let dir = en_app::paths::split_dir(&input).0.to_string();
        self.cand_texts(cx).into_iter().map(|t| t.strip_prefix(&dir).unwrap_or(&t).to_string()).collect()
    }
    fn tabs(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| {
            w.tab_paths(cx).iter().map(|p| p.strip_prefix(w.root()).unwrap_or(p).to_string_lossy().into_owned()).collect()
        })
    }
    fn active(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, cx| w.active_path(cx).map(|p| p.strip_prefix(w.root()).unwrap_or(&p).to_string_lossy().into_owned()))
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}

#[gpui_kit::test]
fn find_file_lists_and_opens(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-x ctrl-f");
    let root = fx.root.path().to_string_lossy().into_owned();
    assert_eq!(fx.input(cx), format!("{root}/"));
    fx.type_(cx, "no");
    assert_eq!(fx.names(cx), ["notes/"]);
    fx.keys(cx, "tab");
    assert_eq!(fx.input(cx), format!("{root}/notes/"));
    assert_eq!(fx.names(cx), ["roof.org"]);
    fx.keys(cx, "enter");
    fx.park(cx);
    assert_eq!(fx.active(cx).as_deref(), Some("notes/roof.org"));
}

#[gpui_kit::test]
fn enter_on_a_folder_inserts_it(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-x ctrl-f");
    fx.type_(cx, "no");
    fx.keys(cx, "enter");
    let root = fx.root.path().to_string_lossy().into_owned();
    assert_eq!(fx.input(cx), format!("{root}/notes/"));
    assert!(fx.tabs(cx).is_empty());
}

#[gpui_kit::test]
fn backspace_deletes_a_component(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-x ctrl-f");
    let root = fx.root.path().to_string_lossy().into_owned();
    fx.type_(cx, "notes/");
    assert_eq!(fx.input(cx), format!("{root}/notes/"));
    fx.keys(cx, "backspace");
    assert_eq!(fx.input(cx), format!("{root}/"));
    fx.type_(cx, "x");
    fx.keys(cx, "backspace");
    assert_eq!(fx.input(cx), format!("{root}/"));
}

#[gpui_kit::test]
fn tilde_goes_home(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-x ctrl-f");
    fx.type_(cx, "~/");
    assert_eq!(fx.names(cx), ["hfile.org"]);
}

#[gpui_kit::test]
fn missing_file_is_a_message(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.keys(cx, "ctrl-x ctrl-f");
    fx.type_(cx, "nope.org");
    fx.keys(cx, "alt-enter");
    let root = fx.root.path().to_string_lossy().into_owned();
    assert_eq!(fx.echo(cx), Some(format!("No such file: {root}/nope.org")));
    assert!(!fx.root.path().join("nope.org").exists());
    assert!(fx.tabs(cx).is_empty());
}

#[gpui_kit::test]
fn open_folder_sets_root(cx: &mut TestAppContext) {
    let fx = build(cx);
    let other = tempfile::tempdir().unwrap();
    put(&other.path().join("z.org"), "* Z\n");
    fx.keys(cx, "ctrl-x d");
    fx.type_(cx, &format!("{}/", other.path().display()));
    assert!(fx.names(cx)[0] == "./", "{:?}", fx.names(cx));
    fx.keys(cx, "enter");
    fx.park(cx);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.root().to_path_buf()), other.path());
}

#[gpui_kit::test]
fn switch_buffer_groups(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.open(cx, "a.org");
    fx.open(cx, "b.org");
    fx.run(cx, "app::close_tab");
    assert_eq!(fx.tabs(cx), ["a.org"]);
    fx.keys(cx, "ctrl-x b");
    assert_eq!(fx.headers(cx), ["Tabs", "Recent files", "Files"]);
    let mut groups: Vec<Vec<String>> = Vec::new();
    for r in fx.rows(cx) {
        match r {
            MbRow::Header(_) => groups.push(Vec::new()),
            MbRow::Cand { text, .. } => groups.last_mut().unwrap().push(text),
        }
    }
    assert_eq!(groups, [vec!["a.org"], vec!["b.org"], vec!["notes/roof.org"]]);
    fx.type_(cx, "r ");
    assert_eq!(fx.cand_texts(cx), ["b.org"]);
    fx.keys(cx, "enter");
    fx.park(cx);
    assert_eq!(fx.active(cx).as_deref(), Some("b.org"));
}
