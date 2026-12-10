//! Heading icons and colours: the picker and the writing, open and closed files, narrowing, M-x.
use en_app::file_style::{set_before_door_write, StyleChoice, StyleOutcome, StyleTarget};
use en_app::item_style::Swatch;
use en_app::outline_move::HeadingRef;
use en_app::sidebar_rows::RowKind;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext};
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    ws: Entity<Workspace>,
    win: AnyWindowHandle,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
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
    let fx = Fx { ws, win: win.into(), root, _data: data };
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

fn choice(icon: Option<&str>, color: Option<&str>) -> StyleChoice {
    StyleChoice { icon: icon.map(Into::into), color: color.map(Into::into) }
}

/// Offset and heading index of the line `line` (e.g. `"* B"`, up to its newline) in `text`.
fn locate(text: &str, line: &str) -> (usize, usize) {
    let mut idx = 0;
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        if l.trim_end_matches(['\r', '\n']) == line {
            return (at, idx);
        }
        if l.starts_with('*') && l.trim_start_matches('*').starts_with(' ') {
            idx += 1;
        }
        at += l.len();
    }
    panic!("{line} not in text");
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.path(n)).unwrap()
    }
    fn mtime(&self, n: &str) -> std::time::SystemTime {
        std::fs::metadata(self.path(n)).unwrap().modified().unwrap()
    }
    fn ed(&self, cx: &TestAppContext, n: &str) -> Entity<en_editor::OrgEditor> {
        let full = self.path(n);
        self.ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor")
    }
    fn buf(&self, cx: &TestAppContext, n: &str) -> String {
        self.ed(cx, n).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn lock(&self, n: &str) {
        let link = self.path(&format!(".#{n}"));
        std::os::unix::fs::symlink("me@host.1234:1700000000", link).unwrap(); // gate: allowed
    }
    /// The reference to the heading `line` of `n`: from the buffer when the file is open, else from the index.
    fn href(&self, cx: &TestAppContext, n: &str, line: &str) -> HeadingRef {
        let full = self.path(n);
        let open = self.ws.read_with(cx, |w, cx| w.panels_for_test(cx).iter().any(|p| p.read(cx).path() == Some(full.as_path())));
        if open {
            let (_, idx) = locate(&self.buf(cx, n), line);
            self.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&full, idx, cx)).expect("buffer ref")
        } else {
            let text = String::from_utf8_lossy(&self.disk(n)).into_owned();
            let (off, _) = locate(&text, line);
            self.ws.read_with(cx, |w, cx| w.indexed_heading_ref(Path::new(n), off, cx)).expect("indexed ref")
        }
    }
    fn set(&self, cx: &mut TestAppContext, t: StyleTarget, c: StyleChoice) -> StyleOutcome {
        let task = self.ws.update(cx, |w, cx| w.set_item_style(t, c, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(task)
    }
    fn heading(&self, cx: &mut TestAppContext, n: &str, line: &str, c: StyleChoice) -> StyleOutcome {
        let r = self.href(cx, n, line);
        self.set(cx, StyleTarget::Heading(r), c)
    }
    fn picker(&self, cx: &mut TestAppContext, t: StyleTarget) -> Entity<en_app::icon_picker::IconPicker> {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_style_picker(t, window, cx))).unwrap();
        cx.run_until_parked();
        self.ws.read_with(cx, |w, _| w.style_picker()).expect("picker open")
    }
    fn row_style(&self, cx: &TestAppContext, label: &str) -> Option<en_app::item_style::ItemStyle> {
        self.ws.read_with(cx, |w, _| {
            w.sidebar_rows().iter().find(|r| r.label == label && matches!(r.kind, RowKind::Heading { .. })).unwrap_or_else(|| panic!("{label} heading row")).style
        })
    }
    fn entry_icon(&self, cx: &TestAppContext, n: &str, label: &str) -> Option<String> {
        self.ws.read_with(cx, |w, _| {
            w.index_for_test().and_then(|ix| ix.files.get(Path::new(n))).and_then(|f| f.headings.iter().find(|h| h.olpath.last().map(String::as_str) == Some(label))).and_then(|h| h.icon.clone())
        })
    }
    fn focus_editor(&self, cx: &mut TestAppContext, n: &str) {
        let ed = self.ed(cx, n);
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    /// The app hides leading stars, so a row's display text is `B …`: `label` is matched without its stars.
    fn mark_of(&self, cx: &TestAppContext, n: &str, label: &str) -> Option<en_editor::HeadingMark> {
        let ed = self.ed(cx, n);
        let row = ed.read_with(cx, |e, _| e.drawn_rows().iter().position(|r| r.text.contains(label.trim_start_matches('*').trim()))).expect("row drawn");
        ed.read_with(cx, |e, cx| e.heading_mark(row, cx))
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

const AB: &[u8] = b"* A\nbody\n* B\n";

#[gpui_kit::test]
fn row_menu_heading_item(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    let ix = fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| r.label == "B" && matches!(r.kind, RowKind::Heading { .. }))).expect("B row");
    right_click(cx, &fx, ix);
    let labels = fx.ws.read_with(cx, |w, cx| w.row_menu_labels(cx)).expect("menu open");
    let item = "Icon and Colour\u{2026}";
    assert!(labels.iter().any(|l| l == item), "{labels:?}");
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let b = vcx.debug_bounds("menu-item-Icon and Colour\u{2026}").expect("item drawn");
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
    assert!(fx.ws.read_with(&vcx, |w, _| w.row_menu_path()).is_none(), "menu closed");
    let pk = fx.ws.read_with(&vcx, |w, _| w.style_picker()).expect("picker open");
    let (off, _) = locate("* A\nbody\n* B\n", "* B");
    match pk.read_with(&vcx, |p, _| p.target().clone()) {
        StyleTarget::Heading(r) => assert_eq!(r.offset, off),
        other => panic!("{other:?}"),
    }
}

#[gpui_kit::test]
fn open_heading_one_undo_step(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let pk = fx.picker(cx, StyleTarget::Heading(fx.href(cx, "a.org", "* B")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n");
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Red, cx));
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:COLOR:    red\n:END:\n");
    fx.focus_editor(cx, "a.org");
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n");
}

#[gpui_kit::test]
fn open_heading_never_door_written(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let (bytes, m) = (fx.disk("a.org"), fx.mtime("a.org"));
    assert_eq!(fx.heading(cx, "a.org", "* B", choice(Some("star"), None)), StyleOutcome::Changed);
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n");
    assert_eq!((fx.disk("a.org"), fx.mtime("a.org")), (bytes, m));
    let p = fx.path("a.org");
    let t = fx.ws.update(cx, |w, cx| w.save_file(&p, en_app::saving::Why::Command, cx));
    cx.run_until_parked();
    cx.foreground_executor().block_test(t);
    assert_eq!(fx.disk("a.org"), fx.buf(cx, "a.org").into_bytes());
}

#[gpui_kit::test]
fn heading_pick_shows_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let bytes = fx.disk("a.org");
    let pk = fx.picker(cx, StyleTarget::Heading(fx.href(cx, "a.org", "* B")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    assert_eq!(fx.row_style(cx, "B").and_then(|s| s.icon).map(|i| i.id), Some("star"));
    let m = fx.mark_of(cx, "a.org", "* B").expect("mark set");
    assert!(m.icon.is_some());
    assert_eq!(fx.disk("a.org"), bytes, "no autosave ran");
}

#[gpui_kit::test]
fn heading_undo_shows_at_once(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let bytes = fx.disk("a.org");
    let pk = fx.picker(cx, StyleTarget::Heading(fx.href(cx, "a.org", "* B")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    assert!(fx.row_style(cx, "B").is_some());
    fx.focus_editor(cx, "a.org");
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n");
    assert_eq!(fx.row_style(cx, "B"), None);
    assert_eq!(fx.mark_of(cx, "a.org", "* B"), None);
    assert_eq!(fx.disk("a.org"), bytes);
}

#[gpui_kit::test]
fn closed_heading_written_through_door(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b":PROPERTIES:\n:ICON: scroll\n:END:\n* A\nbody\n* B\n")], &[]);
    assert_eq!(fx.heading(cx, "a.org", "* B", choice(Some("star"), None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), b":PROPERTIES:\n:ICON: scroll\n:END:\n* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n");
    assert_eq!(fx.entry_icon(cx, "a.org", "B").as_deref(), Some("star"));
    assert_eq!(fx.entry_icon(cx, "a.org", "A"), None);
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn closed_heading_two_picks_both_land(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    let pk = fx.picker(cx, StyleTarget::Heading(fx.href(cx, "a.org", "* B")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("a.org"), b"* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n");
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Red, cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("a.org"), b"* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:COLOR:    red\n:END:\n");
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn closed_heading_hash_conflict_writes_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    let p = fx.path("a.org");
    set_before_door_write(Rc::new(move |_| std::fs::write(&p, "* X\n").unwrap())); // gate: allowed
    let r = fx.heading(cx, "a.org", "* B", choice(Some("star"), None));
    assert_eq!(r, StyleOutcome::Refused("a.org changed on disk; nothing was changed".into()));
    assert_eq!(fx.disk("a.org"), b"* X\n");
}

#[gpui_kit::test]
fn closed_heading_stale_basis_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    let r = fx.href(cx, "a.org", "* B");
    let changed: &[u8] = b"* A\nbody\n* B\nmore\n";
    put(&fx.path("a.org"), changed);
    let o = fx.set(cx, StyleTarget::Heading(r), choice(Some("star"), None));
    assert_eq!(o, StyleOutcome::Refused("a.org changed on disk; nothing was changed".into()));
    assert_eq!(fx.disk("a.org"), changed);
    let size = fx.ws.read_with(cx, |w, _| w.index_for_test().and_then(|ix| ix.files.get(Path::new("a.org")).map(|f| f.size)));
    assert_eq!(size, Some(changed.len() as u64), "entry refreshed from the load");
}

#[gpui_kit::test]
fn moved_heading_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    let pk = fx.picker(cx, StyleTarget::Heading(fx.href(cx, "a.org", "* B")));
    let moved: &[u8] = b"* A\nbody\nmore body\n* B\n";
    put(&fx.path("a.org"), moved);
    fx.ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
    cx.run_until_parked();
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    assert_eq!(fx.echo(cx).as_deref(), Some("The outline changed; nothing was changed"));
    assert_eq!(fx.disk("a.org"), moved);
}

#[gpui_kit::test]
fn same_title_twin_untouched(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* T\n* T\n")], &[]);
    let text = "* T\n* T\n";
    let second = fx.ws.read_with(cx, |w, cx| w.indexed_heading_ref(Path::new("a.org"), text.rfind("* T").unwrap(), cx)).expect("second T");
    assert_eq!(fx.set(cx, StyleTarget::Heading(second), choice(Some("star"), None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), b"* T\n* T\n:PROPERTIES:\n:ICON:     star\n:END:\n");
}

#[gpui_kit::test]
fn closed_heading_locked_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &[]);
    fx.lock("a.org");
    let m = fx.mtime("a.org");
    let r = fx.heading(cx, "a.org", "* B", choice(Some("star"), None));
    assert_eq!(r, StyleOutcome::Refused("a.org is being edited in Emacs; nothing was changed".into()));
    assert_eq!((fx.disk("a.org"), fx.mtime("a.org")), (AB.to_vec(), m));
}

#[gpui_kit::test]
fn open_heading_locked_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    fx.lock("a.org");
    let r = fx.heading(cx, "a.org", "* B", choice(Some("star"), None));
    assert_eq!(r, StyleOutcome::Refused("a.org is being edited in Emacs; nothing was changed".into()));
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n");
}

#[gpui_kit::test]
fn heading_lossy_refused(cx: &mut TestAppContext) {
    let bytes: &[u8] = b"* H \xff\n* B\n";
    let fx = build(cx, &[("l.org", bytes)], &[]);
    // a lossy file may have no usable index entry, so the reference is built by hand
    let r = HeadingRef { path: fx.path("l.org"), offset: 6, olpath: vec!["B".into()], basis: en_app::outline_move::Basis::Disk { len: bytes.len() as u64, mtime: (0, 0) } };
    let r = fx.set(cx, StyleTarget::Heading(r), choice(Some("star"), None));
    assert_eq!(r, StyleOutcome::Refused("l.org is not UTF-8; nothing was changed".into()));
    assert_eq!(fx.disk("l.org"), bytes);
}

#[gpui_kit::test]
fn narrowed_inside_allowed(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* A\nbody\n* B\n** C\n")], &["a.org"]);
    let (_, b_idx) = locate("* A\nbody\n* B\n** C\n", "* B");
    fx.ed(cx, "a.org").update(cx, |e, cx| e.narrow_to_heading(b_idx, cx));
    cx.run_until_parked();
    assert_eq!(fx.heading(cx, "a.org", "* B", choice(Some("star"), None)), StyleOutcome::Changed);
    assert_eq!(fx.heading(cx, "a.org", "** C", choice(None, Some("red"))), StyleOutcome::Changed);
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n** C\n:PROPERTIES:\n:COLOR:    red\n:END:\n");
}

#[gpui_kit::test]
fn narrowed_outside_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", AB)], &["a.org"]);
    let (_, b_idx) = locate("* A\nbody\n* B\n", "* B");
    fx.ed(cx, "a.org").update(cx, |e, cx| e.narrow_to_heading(b_idx, cx));
    cx.run_until_parked();
    let r = fx.heading(cx, "a.org", "* A", choice(Some("star"), None));
    assert_eq!(r, StyleOutcome::Refused("Widen first to change A's icon".into()));
    assert_eq!(fx.buf(cx, "a.org"), "* A\nbody\n* B\n");
}

#[gpui_kit::test]
fn closed_heading_crlf_bom_kept(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "\u{feff}* H\r\nbody\r\n".as_bytes())], &[]);
    let r = fx.ws.read_with(cx, |w, cx| w.indexed_heading_ref(Path::new("a.org"), "\u{feff}".len(), cx)).expect("ref");
    assert_eq!(fx.set(cx, StyleTarget::Heading(r), choice(None, Some("teal"))), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), "\u{feff}* H\r\n:PROPERTIES:\r\n:COLOR:    teal\r\n:END:\r\nbody\r\n".as_bytes());
}

#[gpui_kit::test]
fn heading_default_removes_drawer(cx: &mut TestAppContext) {
    let fx = build(
        cx,
        &[("a.org", b"* H\n:PROPERTIES:\n:ICON: scroll\n:END:\nbody\n"), ("b.org", b"* H\n:PROPERTIES:\n:ICON: scroll\n:ID: x\n:END:\nbody\n")],
        &[],
    );
    assert_eq!(fx.heading(cx, "a.org", "* H", choice(None, None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), b"* H\nbody\n");
    assert_eq!(fx.heading(cx, "b.org", "* H", choice(None, None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("b.org"), b"* H\n:PROPERTIES:\n:ID: x\n:END:\nbody\n");
}

#[gpui_kit::test]
fn mx_heading_at_point(cx: &mut TestAppContext) {
    let text = "intro\n* A\nbody\n* B\n";
    let fx = build(cx, &[("a.org", text.as_bytes())], &["a.org"]);
    let ws = fx.ws.clone();
    let run = |cx: &mut TestAppContext| {
        let ws = ws.clone();
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("app::heading_icon_and_colour", window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    };
    // before the first heading
    fx.ed(cx, "a.org").update(cx, |e, cx| e.set_point(0, cx));
    run(cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("No heading at point"));
    assert!(fx.ws.read_with(cx, |w, _| w.style_picker()).is_none());
    // in A's body
    let at = text.find("body").unwrap() + 2;
    fx.ed(cx, "a.org").update(cx, |e, cx| e.set_point(at, cx));
    run(cx);
    let pk = fx.ws.read_with(cx, |w, _| w.style_picker()).expect("picker open");
    match pk.read_with(cx, |p, _| p.target().clone()) {
        StyleTarget::Heading(r) => {
            assert_eq!(r.offset, text.find("* A").unwrap());
            assert_eq!(r.olpath, vec!["A".to_string()]);
        }
        other => panic!("{other:?}"),
    }
}
