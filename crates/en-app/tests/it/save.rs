use en_app::saving::{self, Why};
use en_app::workspace::{Args, Workspace};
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

fn build(cx: &mut TestAppContext, bytes: &[u8]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), bytes);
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
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn path(&self) -> PathBuf {
        self.root.path().join("a.org")
    }
    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap()
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn type_text(&self, cx: &mut TestAppContext, s: &str) {
        cx.simulate_input(self.win, s);
    }
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn label(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.tab_titles(cx).into_iter().next().unwrap())
    }
    fn dirty(&self, cx: &mut TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap().read_with(cx, |e, cx| e.is_dirty(cx))
    }
    fn save(&self, cx: &mut TestAppContext, why: Why) {
        let p = self.path();
        self.ws.update(cx, |w, cx| w.save_file(&p, why, cx).detach());
    }
}

#[gpui_kit::test]
fn save_writes_and_marks_clean(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\nbody\n");
    fx.keys(cx, "ctrl-a");
    fx.type_text(cx, "x");
    cx.run_until_parked();
    assert!(fx.dirty(cx));
    assert!(fx.label(cx).ends_with(" \u{2022}"), "{}", fx.label(cx));
    fx.keys(cx, "alt-s");
    assert_eq!(fx.bytes(), b"x* A\nbody\n");
    assert_eq!(fx.label(cx), "a.org");
    assert!(!fx.dirty(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Wrote a.org"));
}

#[gpui_kit::test]
fn keys_save_per_preset(cx: &mut TestAppContext) {
    for (preset, keys) in [(Preset::Emacs, "ctrl-x ctrl-s"), (Preset::Windows, "ctrl-s"), (Preset::MacOs, "cmd-s")] {
        let fx = build(cx, b"* A\n");
        fx.ws.update(cx, |w, cx| w.set_preset(preset, cx));
        cx.run_until_parked();
        fx.type_text(cx, "x");
        cx.run_until_parked();
        assert!(fx.dirty(cx));
        fx.keys(cx, keys);
        assert_eq!(fx.bytes(), b"x* A\n", "{keys}");
        assert!(!fx.dirty(cx), "{keys}");
    }
}

#[gpui_kit::test]
fn unedited_save_touches_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    let mtime = std::fs::metadata(fx.path()).unwrap().modified().unwrap();
    let listing = |fx: &Fx| {
        let mut v: Vec<_> = std::fs::read_dir(fx.root.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        v.sort();
        v
    };
    let before = listing(&fx);
    fx.keys(cx, "alt-s");
    assert_eq!(fx.echo(cx).as_deref(), Some("(No changes need to be saved)"));
    assert_eq!(std::fs::metadata(fx.path()).unwrap().modified().unwrap(), mtime);
    assert_eq!(listing(&fx), before);
}

#[gpui_kit::test]
fn crlf_bom_round_trip_bytes(cx: &mut TestAppContext) {
    let original = b"\xEF\xBB\xBF* A\r\nbody\r\n".to_vec();
    let fx = build(cx, &original);
    fx.keys(cx, "ctrl-a");
    fx.type_text(cx, "x");
    cx.run_until_parked();
    assert!(fx.dirty(cx));
    let t = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap().read_with(cx, |e, cx| (e.text(cx).to_string(), e.point()));
    assert_eq!(t.0, "\u{feff}x* A\r\nbody\r\n", "{t:?}");
    fx.keys(cx, "backspace");
    fx.keys(cx, "alt-s");
    assert_eq!(fx.bytes(), original);
}

#[gpui_kit::test]
fn lossy_tab_never_saves(cx: &mut TestAppContext) {
    let original = b"* A\n\xff\n".to_vec();
    let fx = build(cx, &original);
    fx.type_text(cx, "x");
    cx.run_until_parked();
    assert!(!fx.dirty(cx));
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("app::save", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    assert_eq!(fx.bytes(), original);
    fx.save(cx, Why::Command);
    cx.run_until_parked();
    assert_eq!(fx.bytes(), original);
}

#[gpui_kit::test]
fn edits_during_save_stay_dirty(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.keys(cx, "ctrl-a");
    fx.type_text(cx, "a");
    fx.save(cx, Why::Command);
    fx.type_text(cx, "b");
    cx.run_until_parked();
    assert_eq!(fx.bytes(), b"a* A\n");
    assert!(fx.dirty(cx));
    assert!(fx.label(cx).ends_with(" \u{2022}"));
}

#[gpui_kit::test]
fn second_save_queued_not_parallel(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.keys(cx, "ctrl-a");
    let before = saving::writes();
    fx.type_text(cx, "a");
    fx.save(cx, Why::Command);
    fx.type_text(cx, "b");
    fx.save(cx, Why::Command);
    cx.run_until_parked();
    assert_eq!(fx.bytes(), b"ab* A\n");
    assert_eq!(saving::writes() - before, 2);
    assert!(!fx.dirty(cx));
}

#[gpui_kit::test]
fn keep_mine_kind_writes_clean_buffer(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    let p = fx.path();
    fx.ws.update(cx, |w, _| w.file_state_mut(&p).unwrap().expect = org_store::Expect::Absent);
    fx.save(cx, Why::KeepMine);
    cx.run_until_parked();
    assert_eq!(fx.bytes(), b"* A\n");
}
