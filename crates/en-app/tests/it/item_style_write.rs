use en_app::file_style::{refusal_text, set_before_door_write, style_changes, StyleChoice, StyleOutcome, StyleTarget};
use en_app::folder_styles::{FolderStyles, Stored, FOLDER_STYLES_FILE};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_store::SaveError;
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
    fx
}

fn choice(icon: Option<&str>, color: Option<&str>) -> StyleChoice {
    StyleChoice { icon: icon.map(Into::into), color: color.map(Into::into) }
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
    fn set(&self, cx: &mut TestAppContext, t: StyleTarget, c: StyleChoice) -> StyleOutcome {
        let task = self.ws.update(cx, |w, cx| w.set_item_style(t, c, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(task)
    }
    fn file(&self, cx: &mut TestAppContext, n: &str, c: StyleChoice) -> StyleOutcome {
        self.set(cx, StyleTarget::File(self.path(n)), c)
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
    fn entry_icon(&self, cx: &TestAppContext, n: &str) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.index_for_test().and_then(|ix| ix.files.get(Path::new(n)).and_then(|f| f.icon.clone())))
    }
}

#[test]
fn refusal_text_words() {
    assert_eq!(refusal_text(&SaveError::Protected("refusing x".into()), "a.org"), "refusing x");
    assert_eq!(refusal_text(&SaveError::Io("disk full".into()), "a.org"), "Could not change a.org: disk full");
    assert_eq!(refusal_text(&SaveError::Lossy, "a.org"), "a.org is not UTF-8; nothing was changed");
    let c = choice(Some("star"), None);
    let sc = style_changes(&c);
    assert_eq!(sc, [("ICON", Some("star")), ("COLOR", None)]);
}

#[gpui_kit::test]
fn closed_file_written_through_door(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n"), ("b.org", b"* B\n")], &[]);
    let b_before = (fx.disk("b.org"), fx.entry_icon(cx, "b.org"));
    assert_eq!(fx.file(cx, "a.org", choice(Some("feather"), None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), b":PROPERTIES:\n:ICON:     feather\n:END:\n#+TITLE: T\n* H\n");
    assert_eq!(fx.entry_icon(cx, "a.org").as_deref(), Some("feather"));
    let row = fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().find(|r| r.label == "T").unwrap().style);
    assert_eq!(row.unwrap().icon.unwrap().id, "feather");
    assert_eq!((fx.disk("b.org"), fx.entry_icon(cx, "b.org")), b_before);
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn closed_hash_conflict_writes_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &[]);
    let p = fx.path("a.org");
    set_before_door_write(Rc::new(move |_| std::fs::write(&p, "* X\n").unwrap())); // gate: allowed
    let r = fx.file(cx, "a.org", choice(Some("feather"), None));
    assert_eq!(r, StyleOutcome::Refused("a.org changed on disk; nothing was changed".into()));
    assert_eq!(fx.disk("a.org"), b"* X\n");
}

#[gpui_kit::test]
fn closed_locked_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n")], &[]);
    fx.lock("a.org");
    let m = fx.mtime("a.org");
    let r = fx.file(cx, "a.org", choice(Some("feather"), None));
    assert_eq!(r, StyleOutcome::Refused("a.org is being edited in Emacs; nothing was changed".into()));
    assert_eq!((fx.disk("a.org"), fx.mtime("a.org")), (b"* H\n".to_vec(), m));
}

#[gpui_kit::test]
fn open_locked_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n")], &["a.org"]);
    fx.lock("a.org");
    let r = fx.file(cx, "a.org", choice(Some("feather"), None));
    assert_eq!(r, StyleOutcome::Refused("a.org is being edited in Emacs; nothing was changed".into()));
    assert_eq!(fx.buf(cx, "a.org"), "* H\n");
}

#[gpui_kit::test]
fn lossy_refused(cx: &mut TestAppContext) {
    let bytes: &[u8] = b"* H \xff\n";
    let fx = build(cx, &[("l.org", bytes)], &[]);
    let r = fx.file(cx, "l.org", choice(Some("feather"), None));
    assert_eq!(r, StyleOutcome::Refused("l.org is not UTF-8; nothing was changed".into()));
    assert_eq!(fx.disk("l.org"), bytes);
}

#[gpui_kit::test]
fn narrowed_tab_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n** S\n")], &["a.org"]);
    fx.ed(cx, "a.org").update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    let r = fx.file(cx, "a.org", choice(Some("feather"), None));
    assert_eq!(r, StyleOutcome::Refused("Widen first to change a.org's icon".into()));
    assert_eq!(fx.buf(cx, "a.org"), "* H\n** S\n");
}

#[gpui_kit::test]
fn closed_crlf_bom_file_kept(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "\u{feff}* H\r\nbody\r\n".as_bytes())], &[]);
    assert_eq!(fx.file(cx, "a.org", choice(None, Some("teal"))), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), "\u{feff}:PROPERTIES:\r\n:COLOR:    teal\r\n:END:\r\n* H\r\nbody\r\n".as_bytes());
}

#[gpui_kit::test]
fn default_removes_drawer(cx: &mut TestAppContext) {
    let fx = build(
        cx,
        &[("a.org", b":PROPERTIES:\n:ICON: scroll\n:COLOR: red\n:END:\n* H\n"), ("b.org", b":PROPERTIES:\n:ICON: scroll\n:ID: x\n:COLOR: red\n:END:\n* H\n")],
        &[],
    );
    assert_eq!(fx.file(cx, "a.org", choice(None, None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("a.org"), b"* H\n");
    assert_eq!(fx.file(cx, "b.org", choice(None, None)), StyleOutcome::Changed);
    assert_eq!(fx.disk("b.org"), b":PROPERTIES:\n:ID: x\n:END:\n* H\n");
}

#[gpui_kit::test]
fn folder_style_written_to_app_data(cx: &mut TestAppContext) {
    let fx = build(cx, &[("proj/c.org", b"* C\n"), ("a.org", b"* H\n")], &[]);
    let listing = |root: &Path| -> Vec<(PathBuf, u64)> {
        let mut v: Vec<_> = walk(root);
        v.sort();
        v
    };
    let before = listing(fx.root.path());
    let r = fx.set(cx, StyleTarget::Folder(PathBuf::from("proj")), choice(Some("star"), None));
    assert_eq!(r, StyleOutcome::Changed);
    let json = std::fs::read_to_string(fx.data.path().join(FOLDER_STYLES_FILE)).unwrap();
    let fs = FolderStyles::from_json(&json);
    assert_eq!(fs.get(fx.root.path(), Path::new("proj")), Some(&Stored { icon: Some("star".into()), color: None }));
    assert_eq!(listing(fx.root.path()), before);
    let row = fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().find(|r| r.label == "proj").unwrap().style);
    assert_eq!(row.unwrap().icon.unwrap().id, "star");
    // current_style_choice starts from the stored one
    let cur = fx.ws.read_with(cx, |w, cx| w.current_style_choice(&StyleTarget::Folder(PathBuf::from("proj")), cx));
    assert_eq!(cur, choice(Some("star"), None));
    // a fresh workspace on the same data dir shows the same style
    let args = Args { root: Some(fx.root.path().to_path_buf()), data_dir: Some(fx.data.path().to_path_buf()), ..Default::default() };
    let (_win2, ws2) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    let row2 = ws2.read_with(cx, |w, _| w.sidebar_rows().iter().find(|r| r.label == "proj").unwrap().style);
    assert_eq!(row2.unwrap().icon.unwrap().id, "star");
}

fn walk(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let md = e.metadata().unwrap();
        out.push((e.path(), md.len()));
        if md.is_dir() {
            out.extend(walk(&e.path()));
        }
    }
    out
}

#[gpui_kit::test]
fn open_file_never_door_written(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &["a.org"]);
    let (bytes, m) = (fx.disk("a.org"), fx.mtime("a.org"));
    assert_eq!(fx.file(cx, "a.org", choice(Some("scroll"), None)), StyleOutcome::Changed);
    assert_eq!(fx.buf(cx, "a.org"), ":PROPERTIES:\n:ICON:     scroll\n:END:\n#+TITLE: T\n* H\n");
    assert_eq!((fx.disk("a.org"), fx.mtime("a.org")), (bytes, m));
    assert_eq!(fx.file(cx, "a.org", choice(Some("scroll"), None)), StyleOutcome::Unchanged);
    let p = fx.path("a.org");
    let t = fx.ws.update(cx, |w, cx| w.save_file(&p, en_app::saving::Why::Command, cx));
    cx.run_until_parked();
    cx.foreground_executor().block_test(t);
    assert_eq!(fx.disk("a.org"), fx.buf(cx, "a.org").into_bytes());
}

#[gpui_kit::test]
fn open_file_one_undo_step(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &["a.org"]);
    assert_eq!(fx.file(cx, "a.org", choice(Some("scroll"), Some("red"))), StyleOutcome::Changed);
    assert_eq!(fx.buf(cx, "a.org"), ":PROPERTIES:\n:ICON:     scroll\n:COLOR:    red\n:END:\n#+TITLE: T\n* H\n");
    let ed = fx.ed(cx, "a.org");
    cx.update_window(fx.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), "#+TITLE: T\n* H\n");
}

fn open_picker(fx: &Fx, cx: &mut TestAppContext, t: StyleTarget) -> Entity<en_app::icon_picker::IconPicker> {
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_style_picker(t, window, cx))).unwrap();
    cx.run_until_parked();
    fx.ws.read_with(cx, |w, _| w.style_picker()).expect("picker open")
}

fn row_menu_labels(fx: &Fx, cx: &mut TestAppContext, pred: impl Fn(&en_app::sidebar_rows::Row) -> bool) -> Vec<String> {
    let ix = fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| pred(r))).expect("row");
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_row_menu(ix, gpui_kit::point(gpui_kit::px(40.), gpui_kit::px(40.)), window, cx))).unwrap();
    cx.run_until_parked();
    fx.ws.read_with(cx, |w, cx| w.row_menu_labels(cx)).expect("menu open")
}

#[gpui_kit::test]
fn row_menu_has_icon_item_for_file_and_folder(cx: &mut TestAppContext) {
    use en_app::sidebar_rows::RowKind;
    let fx = build(cx, &[("a.org", b"* H\n"), ("proj/c.org", b"* C\n"), ("proj/sub/d.org", b"* D\n")], &[]);
    fx.ws.update(cx, |w, cx| w.expand_all(cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(en_app::fold_anim::DURATION_MS + 50));
    cx.run_until_parked();
    let item = "Icon and Colour\u{2026}";
    let file = row_menu_labels(&fx, cx, |r| matches!(&r.kind, RowKind::File { rel } if rel == Path::new("a.org")));
    assert!(file.iter().any(|l| l == item), "{file:?}");
    let folder = row_menu_labels(&fx, cx, |r| matches!(&r.kind, RowKind::Folder { rel, .. } if rel == Path::new("proj")));
    assert!(folder.iter().any(|l| l == item), "{folder:?}");
    let nested = row_menu_labels(&fx, cx, |r| matches!(&r.kind, RowKind::Folder { rel, .. } if rel == Path::new("proj/sub")));
    assert!(nested.iter().any(|l| l == item), "{nested:?}");
    let heading = row_menu_labels(&fx, cx, |r| matches!(&r.kind, RowKind::Heading { .. }));
    assert!(heading.iter().any(|l| l == item), "{heading:?}");
}

#[gpui_kit::test]
fn picker_open_file_one_undo_step(cx: &mut TestAppContext) {
    use en_app::item_style::Swatch;
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &["a.org"]);
    let pk = open_picker(&fx, cx, StyleTarget::File(fx.path("a.org")));
    pk.update(cx, |p, cx| p.pick_icon("scroll", cx));
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), ":PROPERTIES:\n:ICON:     scroll\n:END:\n#+TITLE: T\n* H\n");
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Red, cx));
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), ":PROPERTIES:\n:ICON:     scroll\n:COLOR:    red\n:END:\n#+TITLE: T\n* H\n");
    let ed = fx.ed(cx, "a.org");
    cx.update_window(fx.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.simulate_keystrokes(fx.win, "ctrl-/");
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), "#+TITLE: T\n* H\n");
}

#[gpui_kit::test]
fn picker_closed_file_keeps_other_half_and_default_removes(cx: &mut TestAppContext) {
    use en_app::item_style::Swatch;
    let fx = build(cx, &[("a.org", b"* H\n")], &[]);
    let pk = open_picker(&fx, cx, StyleTarget::File(fx.path("a.org")));
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Blue, cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("a.org"), b":PROPERTIES:\n:ICON:     star\n:COLOR:    blue\n:END:\n* H\n");
    pk.update(cx, |p, cx| p.pick_icon("moon", cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("a.org"), b":PROPERTIES:\n:ICON:     moon\n:COLOR:    blue\n:END:\n* H\n");
    pk.update(cx, |p, cx| p.pick_default(cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("a.org"), b"* H\n");
}

#[gpui_kit::test]
fn picker_folder_sets_and_clears(cx: &mut TestAppContext) {
    use en_app::item_style::Swatch;
    let fx = build(cx, &[("proj/c.org", b"* C\n")], &[]);
    let pk = open_picker(&fx, cx, StyleTarget::Folder(PathBuf::from("proj")));
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Green, cx));
    cx.run_until_parked();
    pk.update(cx, |p, cx| p.pick_icon("star", cx));
    cx.run_until_parked();
    let cur = fx.ws.read_with(cx, |w, cx| w.current_style_choice(&StyleTarget::Folder(PathBuf::from("proj")), cx));
    assert_eq!(cur, choice(Some("star"), Some("green")));
    pk.update(cx, |p, cx| p.pick_default(cx));
    cx.run_until_parked();
    let cur = fx.ws.read_with(cx, |w, cx| w.current_style_choice(&StyleTarget::Folder(PathBuf::from("proj")), cx));
    assert_eq!(cur, choice(None, None));
}

#[gpui_kit::test]
fn mx_without_tab_says_no_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n")], &[]);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("app::icon_and_colour", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    assert_eq!(fx.echo(cx).as_deref(), Some("No file"));
    assert!(fx.ws.read_with(cx, |w, _| w.style_picker()).is_none());
}

#[gpui_kit::test]
fn mx_opens_picker_with_a_tab(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n")], &["a.org"]);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("app::icon_and_colour", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.style_picker()).is_some());
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn escape_closes_picker(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* H\n")], &["a.org"]);
    let _pk = open_picker(&fx, cx, StyleTarget::File(fx.path("a.org")));
    cx.simulate_keystrokes(fx.win, "escape");
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.style_picker()).is_none());
}

#[gpui_kit::test]
fn non_note_files_refused_and_unchanged(cx: &mut TestAppContext) {
    let outside = tempfile::tempdir().unwrap();
    let out = outside.path().join("o.org");
    put(&out, b"* O\n");
    let fx = build(cx, &[("n.txt", b"hello\n"), ("a.org", b"* H\n")], &[]);
    let r = fx.file(cx, "n.txt", choice(Some("feather"), None));
    assert_eq!(r, StyleOutcome::Refused("n.txt is not an Org file in the folder; nothing was changed".into()));
    assert_eq!(fx.disk("n.txt"), b"hello\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("n.txt is not an Org file in the folder; nothing was changed"));
    let r = fx.set(cx, StyleTarget::File(out.clone()), choice(Some("feather"), None));
    assert!(matches!(r, StyleOutcome::Refused(_)), "{r:?}");
    assert_eq!(std::fs::read(&out).unwrap(), b"* O\n");
    // the picker does not open for them either
    let ws = fx.ws.clone();
    for p in [fx.path("n.txt"), out.clone()] {
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_style_picker_for_path(&p, window, cx))).unwrap();
        cx.run_until_parked();
        assert!(fx.ws.read_with(cx, |w, _| w.style_picker()).is_none());
    }
    assert_eq!(fx.disk("n.txt"), b"hello\n");
    assert_eq!(std::fs::read(&out).unwrap(), b"* O\n");
}

#[gpui_kit::test]
fn open_picker_reads_live_buffer_and_sends_one_half(cx: &mut TestAppContext) {
    use en_app::item_style::Swatch;
    let fx = build(cx, &[("a.org", b"#+TITLE: T\n* H\n")], &["a.org"]);
    let t = StyleTarget::File(fx.path("a.org"));
    let pk = open_picker(&fx, cx, t.clone());
    pk.update(cx, |p, cx| p.pick_icon("scroll", cx));
    cx.run_until_parked();
    // a stale picker picking a colour keeps the icon the buffer now has
    pk.update(cx, |p, cx| p.pick_swatch(Swatch::Red, cx));
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), ":PROPERTIES:\n:ICON:     scroll\n:COLOR:    red\n:END:\n#+TITLE: T\n* H\n");
    // a hand-typed colour (buffer only, index stale) is what a new picker shows
    let ed = fx.ed(cx, "a.org");
    let text = fx.buf(cx, "a.org");
    let at = text.find(":COLOR:").unwrap();
    let end = at + text[at..].find('\n').unwrap();
    ed.update(cx, |e, cx| {
        e.apply(vec![org_core::Splice { from: at, to: end, insert: ":COLOR:    blue".into() }], at, en_editor::EditKind::Op, cx)
    });
    cx.run_until_parked();
    assert!(fx.buf(cx, "a.org").contains(":COLOR:    blue"));
    assert_eq!(fx.disk("a.org"), b"#+TITLE: T\n* H\n");
    let cur = fx.ws.read_with(cx, |w, cx| w.current_style_choice(&t, cx));
    assert_eq!(cur, choice(Some("scroll"), Some("blue")));
    let pk = open_picker(&fx, cx, t);
    assert_eq!(pk.read_with(cx, |p, _| p.choice().clone()), choice(Some("scroll"), Some("blue")));
    pk.update(cx, |p, cx| p.pick_icon("feather", cx));
    cx.run_until_parked();
    assert_eq!(fx.buf(cx, "a.org"), ":PROPERTIES:\n:ICON:     feather\n:COLOR:    blue\n:END:\n#+TITLE: T\n* H\n");
}
