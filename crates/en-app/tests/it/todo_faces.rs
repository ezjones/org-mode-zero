use en_app::settings::Settings;
use en_app::theme;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{px, rgb, Entity, FontWeight, Hsla, TestAppContext};
use org_view::{DisplayLine, Face, Span};
use std::path::Path;

fn col(v: u32) -> Hsla {
    rgb(v).into()
}

fn palette() -> theme::Palette {
    theme::palette_of(en_app::doom::theme("doom-one").unwrap())
}

fn editor_theme(s: &Settings) -> en_editor::EditorTheme {
    theme::editor_theme(&palette(), px(16.), &s.todo_faces)
}

/// The drawn run of a one-keyword line.
fn run_of(th: &en_editor::EditorTheme, kw: &str, face: Face) -> gpui_kit::TextRun {
    let line = DisplayLine {
        text: format!("{kw} x"),
        spans: vec![Span { range: 0..kw.len(), face, chip: true }],
        segs: vec![(0, 0, kw.len() + 2)],
        line_start: 0,
    };
    en_editor::runs(&line, th, false, 1.0).into_iter().next().unwrap()
}

#[test]
fn todo_faces_default_colours() {
    let s = Settings::default();
    let th = editor_theme(&s);
    assert_eq!(th.keyword_colors["WAITING"], col(0xff00ff));
    assert_eq!(th.keyword_colors["DONE"], col(0xbebebe));
    assert_eq!(th.keyword_colors["CANCELED"], col(0xa9a9a9));
    assert_eq!(th.keyword_colors["TODO"], col(0xff0000));
    assert_eq!(th.keyword_colors["SELECT"], col(0xffff00));
    let run = run_of(&th, "WAITING", Face::Todo);
    assert_eq!(run.color, col(0xff00ff));
    assert_eq!(run.font.weight, FontWeight::BOLD);
    let (fg, bg, w, _) = th.span_style("WAITING x", &Span { range: 0..7, face: Face::Todo, chip: true });
    assert_eq!((fg, w), (col(0xff00ff), FontWeight::BOLD));
    assert_eq!(bg, Some(col(en_app::doom::blend(0xff00ff, 0x282c34, 0.2))));
    // the chip's display text is padded with a space at each end: the keyword is still found
    let (fg, _, w, _) = th.span_style(" WAITING  x", &Span { range: 0..9, face: Face::Todo, chip: true });
    assert_eq!((fg, w), (col(0xff00ff), FontWeight::BOLD));
    // a keyword with no face keeps the theme's todo face
    let p = palette();
    assert_eq!(run_of(&th, "OTHER", Face::Todo).color, p.org.todo.fg);
    assert_eq!(run_of(&th, "OTHER", Face::Done).color, p.org.done.fg);
}

#[test]
fn custom_face_from_settings() {
    let mut s = Settings::default();
    s.todo_faces.insert("NEXT".into(), "#00aa00".into());
    s.todo_faces.insert("TODO".into(), "Orange".into());
    let th = editor_theme(&s);
    assert_eq!(th.keyword_colors["NEXT"], col(0x00aa00));
    assert_eq!(th.keyword_colors["TODO"], col(0xffa500));
    assert_eq!(run_of(&th, "NEXT", Face::Todo).color, col(0x00aa00));
    // names with spaces and the spelling variants
    assert_eq!(theme::parse_colour("dark gray"), Some(0xa9a9a9));
    assert_eq!(theme::parse_colour("darkgrey"), Some(0xa9a9a9));
    assert_eq!(theme::parse_colour("grey"), Some(0xbebebe));
    assert_eq!(theme::parse_colour("#0a0B0c"), Some(0x0a0b0c));
}

#[test]
fn unknown_colour_skipped() {
    let mut s = Settings::default();
    s.todo_faces.insert("NEXT".into(), "chartreuse".into());
    s.todo_faces.insert("LATER".into(), "#12345".into());
    let th = editor_theme(&s);
    assert!(!th.keyword_colors.contains_key("NEXT"));
    assert!(!th.keyword_colors.contains_key("LATER"));
    assert_eq!(th.keyword_colors["WAITING"], col(0xff00ff));
    assert_eq!(run_of(&th, "NEXT", Face::Todo).color, palette().org.todo.fg);
    // the unknown entry survives a save
    let v: serde_json::Value = serde_json::to_value(&s).unwrap();
    assert_eq!(v["todo_faces"]["NEXT"], "chartreuse");
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn open(cx: &mut TestAppContext, settings: &str) -> (Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), b"* WAITING a\n* NEXT b\n* TODO c\n");
    put(&data.path().join("settings.json"), settings.as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (_, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    (ws, root, data)
}

#[gpui_kit::test]
fn sidebar_chip_uses_face(cx: &mut TestAppContext) {
    let (ws, _r, _d) = open(cx, r##"{"theme":"doom-one","todo_faces":{"NEXT":"#00aa00"}}"##);
    let (p, waiting, next, todo, plain) = ws.read_with(cx, |w, _| {
        (
            w.palette(),
            w.keyword_chip("WAITING", false),
            w.keyword_chip("NEXT", false),
            w.keyword_chip("TODO", false),
            w.keyword_chip("OTHER", false),
        )
    });
    // the defaults are replaced by the file's map, as a whole
    assert_eq!(next.fg, col(0x00aa00));
    assert_eq!(next.bg, col(en_app::doom::blend(0x00aa00, 0x282c34, 0.2)));
    assert_eq!(waiting, p.org.todo, "WAITING is no longer in the user's map");
    assert_eq!(todo, p.org.todo);
    assert_eq!(plain, p.org.todo);
    let (ws, _r, _d) = open(cx, r#"{"theme":"doom-one"}"#);
    let waiting = ws.read_with(cx, |w, _| w.keyword_chip("WAITING", false));
    assert_eq!(waiting.fg, col(0xff00ff));
    assert_eq!(waiting.bg, col(en_app::doom::blend(0xff00ff, 0x282c34, 0.2)));
}
