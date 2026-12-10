//! The colour dots in a sidebar row's right-click menu: real clicks on the dots, every target kind.
use en_app::item_style::{resolve_color, style_of, Swatch};
use en_app::sidebar::label_colour;
use en_app::sidebar_rows::RowKind;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext};
use std::path::{Path, PathBuf};

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    ws: Entity<Workspace>,
    win: AnyWindowHandle,
    root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &[u8])], open: &[&str]) -> Fx {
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
    let fx = Fx { ws, win: win.into(), root, data };
    cx.run_until_parked();
    for n in open {
        let (ws, n) = (fx.ws.clone(), n.to_string());
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fx.ws.update(cx, |w, cx| w.expand_all(cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(en_app::fold_anim::DURATION_MS + 50));
    cx.run_until_parked();
    fx
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.path(n)).unwrap()
    }
    fn buf(&self, cx: &TestAppContext, n: &str) -> String {
        let full = self.path(n);
        let ed = self
            .ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor");
        ed.read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn row_ix(&self, cx: &TestAppContext, pred: impl Fn(&en_app::sidebar_rows::Row) -> bool) -> usize {
        self.ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| pred(r))).expect("row")
    }
    fn file_ix(&self, cx: &TestAppContext, n: &str) -> usize {
        self.row_ix(cx, |r| matches!(&r.kind, RowKind::File { rel } if rel == Path::new(n)))
    }
    fn heading_ix(&self, cx: &TestAppContext, label: &str) -> usize {
        self.row_ix(cx, |r| r.label == label && matches!(r.kind, RowKind::Heading { .. }))
    }
    fn folder_ix(&self, cx: &TestAppContext, n: &str) -> usize {
        self.row_ix(cx, |r| matches!(&r.kind, RowKind::Folder { rel, .. } if rel == Path::new(n)))
    }
    /// The row's name colour is `s` resolved in the current palette.
    fn tinted(&self, cx: &TestAppContext, ix: usize, s: Swatch) -> bool {
        self.ws.read_with(cx, |w, _| {
            let p = w.palette();
            let row = &w.sidebar_rows()[ix];
            label_colour(row, false, &p) == resolve_color(style_of(None, Some(s.name())).unwrap().color.unwrap(), &p)
        })
    }
    fn menu_open(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.row_menu_path().is_some())
    }
}

fn right_click(cx: &mut TestAppContext, fx: &Fx, ix: usize) {
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let sel: &'static str = Box::leak(format!("sidebar-row-{ix}").into_boxed_str());
    let c = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn")).center();
    vcx.simulate_event(MouseDownEvent { position: c, modifiers: Modifiers::none(), button: MouseButton::Right, click_count: 1, first_mouse: false });
    vcx.simulate_event(MouseUpEvent { position: c, modifiers: Modifiers::none(), button: MouseButton::Right, click_count: 1 });
    vcx.run_until_parked();
}

/// A real click on the dot `menu-swatch-<name>`.
fn click_dot(cx: &mut TestAppContext, fx: &Fx, name: &str) {
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let sel: &'static str = Box::leak(format!("menu-swatch-{name}").into_boxed_str());
    let c = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn")).center();
    vcx.simulate_click(c, Modifiers::none());
    vcx.run_until_parked();
}

fn pick(cx: &mut TestAppContext, fx: &Fx, ix: usize, name: &str) {
    right_click(cx, fx, ix);
    assert!(fx.menu_open(cx), "menu open");
    click_dot(cx, fx, name);
    cx.run_until_parked();
    assert!(!fx.menu_open(cx), "menu closed after the click");
}

const AB: &[u8] = b"* A\nbody\n* B\n";

#[gpui_kit::test]
fn menu_swatch_real_click_sets_colour(cx: &mut TestAppContext) {
    // Open file: the buffer gains it, one undo step.
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let ix = fx.file_ix(cx, "a.org");
    pick(cx, &fx, ix, "red");
    assert!(fx.buf(cx, "a.org").contains(":COLOR:    red"), "{}", fx.buf(cx, "a.org"));
    assert!(fx.tinted(cx, ix, Swatch::Red));
    let ed = {
        let full = fx.path("a.org");
        fx.ws.read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned())).unwrap()
    };
    cx.update_window(fx.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org").as_bytes(), AB);

    // Closed file: the disk gains it.
    let fx = build(cx, &[("a.org", AB)], &[]);
    let ix = fx.file_ix(cx, "a.org");
    pick(cx, &fx, ix, "red");
    assert!(String::from_utf8(fx.disk("a.org")).unwrap().contains(":COLOR:    red"));
    assert!(fx.tinted(cx, fx.file_ix(cx, "a.org"), Swatch::Red));

    // Folder: folder-styles.json gains it.
    let fx = build(cx, &[("sub/b.org", b"* B\n")], &[]);
    let ix = fx.folder_ix(cx, "sub");
    pick(cx, &fx, ix, "red");
    let json = std::fs::read_to_string(fx.data.path().join("folder-styles.json")).unwrap();
    assert!(json.contains("red"), "{json}");
    assert!(fx.tinted(cx, fx.folder_ix(cx, "sub"), Swatch::Red));

    // Closed heading: the disk gains it.
    let fx = build(cx, &[("a.org", AB)], &[]);
    let ix = fx.heading_ix(cx, "B");
    pick(cx, &fx, ix, "red");
    assert_eq!(fx.disk("a.org"), b"* A\nbody\n* B\n:PROPERTIES:\n:COLOR:    red\n:END:\n");
    assert!(fx.tinted(cx, fx.heading_ix(cx, "B"), Swatch::Red));

    // Open heading: the buffer gains it.
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let ix = fx.heading_ix(cx, "B");
    pick(cx, &fx, ix, "red");
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n:PROPERTIES:\n:COLOR:    red\n:END:\n");
    assert!(fx.tinted(cx, fx.heading_ix(cx, "B"), Swatch::Red));
}

#[gpui_kit::test]
fn menu_swatch_keeps_icon(cx: &mut TestAppContext) {
    let t: &[u8] = b"* A\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n";
    let fx = build(cx, &[("a.org", t)], &["a.org"]);
    let ix = fx.heading_ix(cx, "B");
    pick(cx, &fx, ix, "blue");
    assert_eq!(fx.buf(cx, "a.org"), "* A\n* B\n:PROPERTIES:\n:ICON:     star\n:COLOR:    blue\n:END:\n");
}

#[gpui_kit::test]
fn menu_swatch_none_removes_colour(cx: &mut TestAppContext) {
    // Colour only: the drawer goes.
    let fx = build(cx, &[("a.org", b"* A\n* B\n:PROPERTIES:\n:COLOR:    red\n:END:\n")], &["a.org"]);
    let ix = fx.heading_ix(cx, "B");
    pick(cx, &fx, ix, "none");
    assert_eq!(fx.buf(cx, "a.org"), "* A\n* B\n");
    // With an icon: only the colour line goes.
    let fx = build(cx, &[("a.org", b"* A\n* B\n:PROPERTIES:\n:ICON:     star\n:COLOR:    red\n:END:\n")], &["a.org"]);
    let ix = fx.heading_ix(cx, "B");
    pick(cx, &fx, ix, "none");
    assert_eq!(fx.buf(cx, "a.org"), "* A\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n");
}

#[gpui_kit::test]
fn menu_swatch_marks_current(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* A\n* B\n:PROPERTIES:\n:COLOR:    teal\n:END:\n")], &[]);
    right_click(cx, &fx, fx.heading_ix(cx, "B"));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.row_menu_swatch()), Some(Some(Swatch::Teal)));
    let fx = build(cx, &[("a.org", AB)], &[]);
    right_click(cx, &fx, fx.heading_ix(cx, "B"));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.row_menu_swatch()), Some(None));
    // A hex set by hand marks none.
    let fx = build(cx, &[("a.org", b"* A\n* B\n:PROPERTIES:\n:COLOR:    #ff0000\n:END:\n")], &[]);
    right_click(cx, &fx, fx.heading_ix(cx, "B"));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.row_menu_swatch()), Some(None));
}

#[gpui_kit::test]
fn menu_swatch_refusal_echoes(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    std::os::unix::fs::symlink("me@host.1234:1700000000", fx.path(".#a.org")).unwrap(); // gate: allowed
    let ix = fx.file_ix(cx, "a.org");
    pick(cx, &fx, ix, "red");
    assert_eq!(fx.echo(cx).as_deref(), Some("a.org is being edited in Emacs; nothing was changed"));
    assert_eq!(fx.disk("a.org"), AB);
}

/// The sidebar has no separate root row: a depth-0 folder is a normal folder (it has "Icon and Colour…", so it
/// has dots). Only a folder with an empty relative path, the root itself, gets none.
#[test]
fn top_folder_has_no_swatches() {
    let k = |rel: &str| RowKind::Folder { rel: rel.into(), top: true };
    assert!(!en_app::workspace::row_has_swatches(&k("")));
    assert!(en_app::workspace::row_has_swatches(&k("sub")));
}
