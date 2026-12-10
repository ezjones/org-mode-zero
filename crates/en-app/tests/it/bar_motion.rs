//! Plan 8, Task 9: bars and toasts. Assertions are on state, effect entries and the running count,
//! never pixels.
use en_app::bar_motion::{BarFx, BarKind};
use en_app::motion::tokens::{FAST, MID};
use en_app::motion::Motion;
use en_app::saving::Pause;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use org_store::OnDisk;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `a.org` plain, `l.org` under an Emacs lock, `u.org` not UTF-8; nothing is open yet.
fn build(cx: &mut TestAppContext, motion: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\n");
    put(&root.path().join("l.org"), b"* L\n");
    put(&root.path().join("u.org"), b"* U \xff\n");
    std::os::unix::fs::symlink("user@box.4242:1700000000", root.path().join(".#l.org")).unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    let fx = Fx { win, ws, root, _data: data };
    fx.with(cx, |w, window, cx| {
        w.set_preset(Preset::Emacs, cx);
        w.set_setting("motion", motion, window, cx).unwrap();
    });
    fx
}

impl Fx {
    fn with<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }
    fn open(&self, cx: &mut TestAppContext, name: &str) {
        self.with(cx, |w, window, cx| w.open_file(Path::new(name), window, cx));
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| ed.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
        cx.run_until_parked();
    }
    fn command(&self, cx: &mut TestAppContext, id: &str) {
        self.with(cx, |w, window, cx| w.run_command(id, window, cx).unwrap());
    }
    fn type_x(&self, cx: &mut TestAppContext) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        ed.update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
        cx.run_until_parked();
    }
    fn external(&self, cx: &mut TestAppContext, bytes: Option<&[u8]>) {
        match bytes {
            Some(b) => put(&self.path("a.org"), b),
            None => std::fs::remove_file(self.path("a.org")).unwrap(), // gate: allowed
        }
        self.ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
        cx.run_until_parked();
    }
    /// A dirty `a.org` and an external rewrite: the conflict bar.
    fn conflict(&self, cx: &mut TestAppContext) {
        self.open(cx, "a.org");
        self.type_x(cx);
        self.external(cx, Some(b"* external\n"));
        assert!(matches!(self.pause(cx, "a.org"), Some(Pause::Conflict(OnDisk::Changed(_)))));
    }
    fn pause(&self, cx: &mut TestAppContext, name: &str) -> Option<Pause> {
        let p = self.path(name);
        self.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone()))
    }
    fn message(&self, cx: &mut TestAppContext, text: &'static str) {
        self.with(cx, |w, _, cx| w.message(text, cx));
    }
    fn effects(&self, cx: &mut TestAppContext) -> Vec<BarFx> {
        self.ws.read_with(cx, |w, _| w.bar_effects())
    }
    /// The effects of `kind` as `leaving` flags.
    fn of(&self, cx: &mut TestAppContext, kind: BarKind) -> Vec<bool> {
        self.effects(cx).iter().filter(|e| e.kind == kind).map(|e| e.leaving).collect()
    }
    fn click(&self, cx: &mut TestAppContext, selector: &'static str) {
        let mut vcx = VisualTestContext::from_window(self.win, cx);
        let b = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn"));
        vcx.simulate_click(b.center(), Default::default());
        cx.run_until_parked();
    }
    fn drawn(&self, cx: &mut TestAppContext, selector: &'static str) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
        VisualTestContext::from_window(self.win, cx).debug_bounds(selector)
    }
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

fn ms(cx: &mut TestAppContext, n: u64) {
    cx.executor().advance_clock(Duration::from_millis(n));
    cx.run_until_parked();
}

/// Lets every effect finish.
fn settle(fx: &Fx, cx: &mut TestAppContext) {
    ms(cx, 2000);
    cx.update_window(fx.win, |_, window, cx| window.simulate_next_frame(cx)).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn bar_slides_down_and_pushes(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    let check = |fx: &Fx, cx: &mut TestAppContext, kind: BarKind| {
        assert_eq!(fx.of(cx, kind), [false], "{kind:?} enters");
        assert!(running(cx) >= 1, "{kind:?}");
        ms(cx, MID + 20);
        assert!(fx.effects(cx).iter().all(|e| e.kind != kind), "{kind:?} done after MID");
        settle(fx, cx);
        assert_eq!(running(cx), 0, "{kind:?} idle");
    };
    fx.open(cx, "l.org");
    // Laid out at full size at the event, as when it has landed.
    let at_event = fx.drawn(cx, "file-bar").expect("in the layout");
    check(&fx, cx, BarKind::Locked);
    assert_eq!(fx.drawn(cx, "file-bar"), Some(at_event));

    fx.open(cx, "u.org");
    assert!(fx.ws.read_with(cx, |w, _| w.lossy_bar().is_some()));
    check(&fx, cx, BarKind::Lossy);

    fx.conflict(cx);
    check(&fx, cx, BarKind::Conflict);

    fx.command(cx, "app::take_theirs");
    settle(&fx, cx);
    fx.external(cx, None);
    assert_eq!(fx.pause(cx, "a.org"), Some(Pause::Conflict(OnDisk::Missing)));
    check(&fx, cx, BarKind::Deleted);

    fx.with(cx, |w, window, cx| w.open_find(true, window, cx));
    assert!(fx.ws.read_with(cx, |w, _| w.find_bar().is_some()));
    check(&fx, cx, BarKind::Find);

    fx.message(cx, "hello");
    check(&fx, cx, BarKind::Toast);
}

#[gpui_kit::test]
fn bar_dismiss_reverses(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.conflict(cx);
    settle(&fx, cx);

    // A newer change on disk, then keep mine: the new conflict's bar restarts, one effect.
    put(&fx.path("a.org"), b"* newer\n");
    let before = fx.effects(cx);
    assert!(before.is_empty());
    fx.command(cx, "app::keep_mine");
    assert!(matches!(fx.pause(cx, "a.org"), Some(Pause::Conflict(_))));
    assert_eq!(fx.of(cx, BarKind::Conflict), [false], "replaced, not stacked");
    settle(&fx, cx);

    // Resolved: gone from the model at once, a ghost without buttons shrinks away.
    fx.command(cx, "app::keep_mine");
    assert_eq!(fx.pause(cx, "a.org"), None);
    assert!(fx.ws.read_with(cx, |w, cx| w.file_bar(cx).is_none()));
    assert_eq!(fx.of(cx, BarKind::Conflict), [true]);
    assert!(fx.drawn(cx, "bar-ghost").is_some(), "still painted");
    assert_eq!(fx.drawn(cx, "file-bar-app::keep_mine"), None, "no live button");
    assert!(running(cx) >= 1);
    ms(cx, FAST + 20);
    assert!(fx.of(cx, BarKind::Conflict).is_empty());
    settle(&fx, cx);
    assert_eq!(fx.drawn(cx, "bar-ghost"), None);
    assert_eq!(running(cx), 0);

    // The find bar dismisses the same way.
    fx.with(cx, |w, window, cx| w.open_find(true, window, cx));
    settle(&fx, cx);
    cx.simulate_keystrokes(fx.win, "ctrl-g");
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.find_bar().is_none()));
    assert_eq!(fx.of(cx, BarKind::Find), [true]);
    ms(cx, FAST + 20);
    assert!(fx.of(cx, BarKind::Find).is_empty());
}

#[gpui_kit::test]
fn safety_bars_never_delay(cx: &mut TestAppContext) {
    // No clock advance anywhere: the bars are still animating.
    let fx = build(cx, "full");
    fx.open(cx, "l.org");
    fx.type_x(cx);
    assert_eq!(fx.of(cx, BarKind::Locked), [false]);
    fx.click(cx, "file-bar-app::save_anyway");
    assert_eq!(std::fs::read(fx.path("l.org")).unwrap(), b"x* L\n");

    fx.conflict(cx);
    assert_eq!(fx.of(cx, BarKind::Conflict), [false]);
    fx.click(cx, "file-bar-app::keep_mine");
    assert_eq!(std::fs::read(fx.path("a.org")).unwrap(), b"x* A\n");
    assert_eq!(fx.pause(cx, "a.org"), None);
}

#[gpui_kit::test]
fn toast_slides_and_fades_out(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open(cx, "a.org");
    settle(&fx, cx);
    fx.message(cx, "one");
    assert_eq!(fx.of(cx, BarKind::Toast), [false]);
    let first = fx.effects(cx)[0].serial;
    fx.message(cx, "two");
    assert_eq!(fx.of(cx, BarKind::Toast), [false], "replaced");
    assert_ne!(fx.effects(cx)[0].serial, first, "restarted");
    assert_eq!(running(cx), 1);
    settle(&fx, cx);
    assert!(fx.effects(cx).is_empty());
    assert_eq!(fx.ws.read_with(cx, |w, _| w.echo().cloned()).as_deref(), Some("two"), "the lifetime is unchanged");

    // The next key ends the lifetime: cleared at once, the old line fades out.
    cx.simulate_keystrokes(fx.win, "right");
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.echo().is_none()));
    assert_eq!(fx.of(cx, BarKind::Toast), [true]);
    assert!(fx.drawn(cx, "toast-ghost").is_some());
    // A new message replaces the fading one.
    fx.message(cx, "three");
    assert_eq!(fx.of(cx, BarKind::Toast), [false]);
    assert_eq!(fx.drawn(cx, "toast-ghost"), None);
    cx.simulate_keystrokes(fx.win, "right");
    cx.run_until_parked();
    ms(cx, FAST + 20);
    assert!(fx.effects(cx).is_empty());
    settle(&fx, cx);
    assert_eq!(running(cx), 0);
}

#[gpui_kit::test]
fn bars_off_no_effect(cx: &mut TestAppContext) {
    let fx = build(cx, "off");
    let none = |fx: &Fx, cx: &mut TestAppContext| {
        assert!(fx.effects(cx).is_empty(), "{:?}", fx.effects(cx));
        assert_eq!(running(cx), 0);
        assert_eq!(fx.drawn(cx, "bar-ghost"), None);
        assert_eq!(fx.drawn(cx, "toast-ghost"), None);
    };
    fx.open(cx, "l.org");
    assert!(fx.drawn(cx, "file-bar").is_some());
    none(&fx, cx);
    fx.open(cx, "u.org");
    none(&fx, cx);
    fx.conflict(cx);
    assert!(fx.drawn(cx, "file-bar").is_some());
    none(&fx, cx);
    fx.command(cx, "app::keep_mine");
    assert_eq!(fx.drawn(cx, "file-bar"), None);
    none(&fx, cx);
    fx.with(cx, |w, window, cx| w.open_find(true, window, cx));
    none(&fx, cx);
    cx.simulate_keystrokes(fx.win, "ctrl-g");
    cx.run_until_parked();
    none(&fx, cx);
    fx.message(cx, "hello");
    none(&fx, cx);
    cx.simulate_keystrokes(fx.win, "right");
    cx.run_until_parked();
    none(&fx, cx);
}
