//! Heading icons and colours: index entries, sidebar rows, editor bullets, and tinted row names.
use en_app::item_style::{parse_color, resolve_color, ItemColor, Swatch};
use en_app::sidebar::label_colour;
use en_app::sidebar_rows::{Row, RowKind};
use en_app::workspace::{Args, Workspace};
use en_app::{doom, theme};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: PathBuf,
    _r: tempfile::TempDir,
    _d: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, text: &str) -> Fx {
    let r = tempfile::tempdir().unwrap();
    let d = tempfile::tempdir().unwrap();
    put(&r.path().join("a.org"), text);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(r.path().to_path_buf()), data_dir: Some(d.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.expand_all(cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(en_app::fold_anim::DURATION_MS + 50));
    cx.run_until_parked();
    let root = r.path().to_path_buf();
    Fx { win: win.into(), ws, root, _r: r, _d: d }
}

fn row(fx: &Fx, cx: &TestAppContext, label: &str) -> Row {
    fx.ws.read_with(cx, |w, _| w.sidebar_rows().iter().find(|r| r.label == label).cloned()).unwrap_or_else(|| panic!("{label} row"))
}

const TEXT: &str = "* A\n:PROPERTIES:\n:ICON: star\n:COLOR: blue\n:END:\n** B\n";

#[gpui_kit::test]
fn sidebar_heading_row_shows_style(cx: &mut TestAppContext) {
    let fx = build(cx, TEXT);
    let a = row(&fx, cx, "A").style.expect("A styled");
    assert_eq!(a.icon.unwrap().id, "star");
    assert_eq!(a.color, Some(ItemColor::Swatch(Swatch::Blue)));
    assert_eq!(row(&fx, cx, "B").style, None);
}

#[gpui_kit::test]
fn unknown_heading_values_fall_back(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n:PROPERTIES:\n:ICON: nope\n:COLOR: chartreuse\n:END:\n");
    assert_eq!(row(&fx, cx, "A").style, None);
    let (win, ws, a) = (fx.win, fx.ws.clone(), fx.root.join("a.org"));
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&a, window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    assert_eq!(ed.read_with(cx, |e, cx| e.heading_mark(0, cx)), None);
    assert!(!ed.read_with(cx, |e, cx| e.bullet_visible(0, cx)));
}

#[gpui_kit::test]
fn editor_marks_follow_theme(cx: &mut TestAppContext) {
    let fx = build(cx, "* A\n:PROPERTIES:\n:COLOR: red\n:END:\n");
    let (win, ws, a) = (fx.win, fx.ws.clone(), fx.root.join("a.org"));
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&a, window, cx))).unwrap();
    cx.run_until_parked();
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    let red = |id: &str| resolve_color(ItemColor::Swatch(Swatch::Red), &theme::palette_of(doom::theme(id).unwrap()));
    for id in ["doom-one-light", "doom-molokai"] {
        fx.ws.update(cx, |w, cx| w.set_theme(id, cx)).unwrap();
        cx.run_until_parked();
        let m = ed.read_with(cx, |e, cx| e.heading_mark(0, cx)).expect("mark");
        assert_eq!(m.color, Some(red(id)), "{id}");
        assert_eq!(m.icon, None);
    }
}

fn mk(kind: RowKind, color: Option<&str>) -> Row {
    Row {
        key: String::new(),
        kind,
        depth: 1,
        label: "x".into(),
        has_children: false,
        open: false,
        count: None,
        style: color.and_then(|c| en_app::item_style::style_of(None, Some(c))),
    }
}

#[test]
fn label_colour_tints_named_rows() {
    for id in ["doom-one-light", "doom-molokai"] {
        let p = theme::palette_of(doom::theme(id).unwrap());
        let red = resolve_color(parse_color("red").unwrap(), &p);
        let kinds = || {
            [
                RowKind::File { rel: "a.org".into() },
                RowKind::Folder { rel: "d".into(), top: false },
                RowKind::Heading { rel: "a.org".into(), offset: 0, level: 1, todo: None },
            ]
        };
        for k in kinds() {
            for current in [false, true] {
                assert_eq!(label_colour(&mk(k.clone(), Some("red")), current, &p), red, "{id}");
            }
        }
        let file = mk(RowKind::File { rel: "a.org".into() }, None);
        assert_eq!(label_colour(&file, true, &p), p.fg);
        assert_eq!(label_colour(&file, false, &p), p.muted);
        let folder = mk(RowKind::Folder { rel: "d".into(), top: false }, None);
        assert_eq!(label_colour(&folder, false, &p), p.muted);
        let head = mk(RowKind::Heading { rel: "a.org".into(), offset: 0, level: 1, todo: None }, None);
        assert_eq!(label_colour(&head, false, &p), p.muted);
        let top = mk(RowKind::Folder { rel: "".into(), top: true }, None);
        assert_eq!(label_colour(&top, false, &p), p.accent);
    }
}
