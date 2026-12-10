use en_editor::{EditKind, EditorTheme, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, EntityInputHandler as _, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
    WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Splice, Startup};
use org_view::{Face, InitialFold};

fn faces(_: Face) -> (Hsla, Option<Hsla>, gpui_kit::FontWeight, bool) {
    (gpui_kit::black(), None, gpui_kit::FontWeight::NORMAL, false)
}

fn theme() -> EditorTheme {
    EditorTheme {
        text_font: "Test".into(),
        mono_font: "Test".into(),
        size: px(16.),
        line_height: px(20.),
        fg: gpui_kit::black(),
        bg: gpui_kit::white(),
        faces: std::rc::Rc::new(faces),
        heading_colors: [gpui_kit::black(); 8],
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
    }
}

/// The editor under a preset's key context, as the Workspace's outer node supplies it.
struct Wrap(Entity<OrgEditor>, &'static str);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context(self.1).size_full().child(self.0.clone())
    }
}

fn open_in(cx: &mut TestAppContext, text: &str, s: Startup, preset: &'static str) -> (AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        en_editor::bind_keys(cx);
    });
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))))),
        ..Default::default()
    };
    let (win, wrap) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                let ed = cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx));
                cx.new(|_| Wrap(ed, preset))
            })
        })
        .expect("open window");
    let ed = wrap.read_with(cx, |w, _| w.0.clone());
    cx.update_window(win, |_, w, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(w, cx);
    })
    .unwrap();
    cx.run_until_parked();
    (win, ed)
}

fn open(cx: &mut TestAppContext, text: &str, s: Startup) -> (AnyWindowHandle, Entity<OrgEditor>) {
    open_in(cx, text, s, "preset_emacs")
}

fn text(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

fn point_of(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> usize {
    ed.read_with(cx, |e, _| e.point())
}

fn goto(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, p: usize) {
    ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

fn call<R>(
    cx: &mut TestAppContext,
    win: AnyWindowHandle,
    ed: &Entity<OrgEditor>,
    f: impl FnOnce(&mut OrgEditor, &mut Window, &mut Context<OrgEditor>) -> R,
) -> R {
    cx.update_window(win, |_, w, cx| ed.update(cx, |e, cx| f(e, w, cx))).unwrap()
}

/// Type `s` one character at a time through the input handler.
fn type_str(cx: &mut TestAppContext, win: AnyWindowHandle, ed: &Entity<OrgEditor>, s: &str) {
    for c in s.chars() {
        let c = c.to_string();
        // A real typed key is a keystroke without ctrl first (it clears the editor's ctrl-chord flag).
        cx.simulate_keystrokes(win, "f12");
        call(cx, win, ed, |e, w, cx| e.replace_text_in_range(None, &c, w, cx));
    }
}

fn can_undo(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> bool {
    ed.read_with(cx, |e, cx| e.can_undo(cx))
}

fn dirty(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> bool {
    ed.read_with(cx, |e, cx| e.is_dirty(cx))
}

fn row_texts(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> Vec<String> {
    ed.read_with(cx, |e, _| e.drawn_rows().into_iter().map(|r| r.text).collect())
}

const T: &str = "* A\nbody\n";
const END: usize = 8;

#[gpui_kit::test]
fn typing_groups_up_to_20(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    let typed = "abcdefghijklmnopqrstuvwxy";
    type_str(cx, win, &ed, typed);
    assert_eq!(text(cx, &ed), format!("* A\nbody{typed}\n"));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), format!("* A\nbody{}\n", &typed[..20]));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), T);
    assert!(!can_undo(cx, &ed));
}

#[gpui_kit::test]
fn newline_breaks_group(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    type_str(cx, win, &ed, "ab");
    cx.simulate_keystrokes(win, "enter");
    assert_eq!(text(cx, &ed), "* A\nbodyab\n\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), "* A\nbodyab\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), T);
}

#[gpui_kit::test]
fn motion_breaks_group(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    type_str(cx, win, &ed, "ab");
    cx.simulate_keystrokes(win, "left right");
    type_str(cx, win, &ed, "cd");
    assert_eq!(text(cx, &ed), "* A\nbodyabcd\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), "* A\nbodyab\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), T);
}

#[gpui_kit::test]
fn delete_back_groups(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    cx.simulate_keystrokes(win, "backspace backspace");
    assert_eq!(text(cx, &ed), "* A\nbo\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), T);
    assert_eq!(point_of(cx, &ed), END);
}

#[gpui_kit::test]
fn undo_restores_text_and_point(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    type_str(cx, win, &ed, "xyz");
    assert_eq!(point_of(cx, &ed), 7);
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), T);
    assert_eq!(point_of(cx, &ed), 4);
}

#[gpui_kit::test]
fn redo_after_undo(cx: &mut TestAppContext) {
    for (preset, undo, redos) in [
        ("preset_emacs", "ctrl-/", &["ctrl-?"][..]),
        ("preset_windows", "ctrl-z", &["ctrl-y", "ctrl-shift-z"][..]),
        ("preset_macos", "cmd-z", &["cmd-shift-z"][..]),
    ] {
        for redo in redos {
            let (win, ed) = open_in(cx, T, Startup::ShowAll, preset);
            goto(cx, &ed, 4);
            type_str(cx, win, &ed, "xyz");
            cx.simulate_keystrokes(win, undo);
            assert_eq!(text(cx, &ed), T, "{preset} {undo}");
            assert!(ed.read_with(cx, |e, cx| e.can_redo(cx)));
            cx.simulate_keystrokes(win, redo);
            assert_eq!(text(cx, &ed), "* A\nxyzbody\n", "{preset} {redo}");
            assert_eq!(point_of(cx, &ed), 7);
            assert!(!ed.read_with(cx, |e, cx| e.can_redo(cx)));
        }
    }
}

#[gpui_kit::test]
fn new_edit_clears_redo(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    type_str(cx, win, &ed, "xyz");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert!(ed.read_with(cx, |e, cx| e.can_redo(cx)));
    type_str(cx, win, &ed, "q");
    assert!(!ed.read_with(cx, |e, cx| e.can_redo(cx)));
    cx.simulate_keystrokes(win, "ctrl-?");
    assert_eq!(text(cx, &ed), "* A\nqbody\n");
}

#[gpui_kit::test]
fn undo_reveals_folded_edit(cx: &mut TestAppContext) {
    let (_win, ed) = open(cx, "* A\nbody\n* B\n", Startup::Overview);
    assert!(!row_texts(cx, &ed).iter().any(|t| t.contains("body")));
    ed.update(cx, |e, cx| {
        let s = vec![Splice { from: 4, to: 4, insert: "Z".into() }];
        assert!(e.apply(s, 4, EditKind::Op, cx));
    });
    cx.run_until_parked();
    assert_eq!(text(cx, &ed), "* A\nZbody\n* B\n");
    ed.update(cx, |e, cx| e.undo(cx));
    cx.run_until_parked();
    assert_eq!(text(cx, &ed), "* A\nbody\n* B\n");
    assert!(row_texts(cx, &ed).contains(&"body".to_string()), "{:?}", row_texts(cx, &ed));
}

#[gpui_kit::test]
fn undo_does_not_restore_folds(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, "* A\nbody\n* B\nbbody\n", Startup::ShowAll);
    goto(cx, &ed, "* A\nbody\n* B\nbbody".len());
    type_str(cx, win, &ed, "x");
    goto(cx, &ed, 0);
    cx.simulate_keystrokes(win, "tab");
    assert!(!row_texts(cx, &ed).contains(&"body".to_string()), "{:?}", row_texts(cx, &ed));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), "* A\nbody\n* B\nbbody\n");
    let rows = row_texts(cx, &ed);
    assert!(rows.contains(&"* A …".to_string()), "{rows:?}");
    assert!(!rows.contains(&"body".to_string()), "{rows:?}");
    assert!(rows.contains(&"bbody".to_string()), "{rows:?}");
}

#[gpui_kit::test]
fn dirty_tracks_saved_point(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    type_str(cx, win, &ed, "a");
    assert!(dirty(cx, &ed));
    let id = ed.read_with(cx, |e, cx| e.state_id(cx));
    assert_ne!(id, 0);
    ed.update(cx, |e, cx| e.mark_saved(id, cx));
    assert!(!dirty(cx, &ed));
    type_str(cx, win, &ed, "b");
    assert!(dirty(cx, &ed));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert!(!dirty(cx, &ed));
    assert_eq!(text(cx, &ed), "* A\nbodya\n");
    cx.simulate_keystrokes(win, "ctrl-?");
    assert!(dirty(cx, &ed));
}

#[gpui_kit::test]
fn save_closes_group(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    type_str(cx, win, &ed, "ab");
    let id = ed.read_with(cx, |e, cx| e.state_id(cx));
    ed.update(cx, |e, cx| e.mark_saved(id, cx));
    type_str(cx, win, &ed, "c");
    assert!(dirty(cx, &ed));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), "* A\nbodyab\n");
    assert!(!dirty(cx, &ed));
}

#[gpui_kit::test]
fn compose_is_one_step(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(None, "に", Some(1..1), w, cx));
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(None, "にほ", None, w, cx));
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(None, "日本", w, cx));
    assert_eq!(text(cx, &ed), "* A\n日本body\n");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert_eq!(text(cx, &ed), T);
    assert!(!can_undo(cx, &ed));
}

#[gpui_kit::test]
fn limit_drops_oldest(cx: &mut TestAppContext) {
    let (_win, ed) = open(cx, "x\n", Startup::ShowAll);
    let big = "abc\n".repeat(250_000);
    assert_eq!(big.len(), 1_000_000);
    for _ in 0..3 {
        let b = big.clone();
        ed.update(cx, |e, cx| {
            assert!(e.apply(vec![Splice { from: 0, to: 0, insert: b }], 0, EditKind::Op, cx));
        });
    }
    assert!(can_undo(cx, &ed));
    ed.update(cx, |e, cx| e.undo(cx));
    assert!(can_undo(cx, &ed));
    ed.update(cx, |e, cx| e.undo(cx));
    assert!(!can_undo(cx, &ed));
    assert_eq!(text(cx, &ed).len(), 1_000_000 + 2);
}

#[gpui_kit::test]
fn undo_all_restores_bytes(cx: &mut TestAppContext) {
    let original = format!("\u{FEFF}{}", org_fixtures::journal(60_000, 7).replace("\r\n", "\n").replace('\n', "\r\n"));
    let (_win, ed) = open(cx, &original, Startup::ShowAll);
    let mut state = 11u64;
    for _ in 0..100 {
        ed.update(cx, |e, cx| {
            let (r, ins) = org_fixtures::random_edit(e.text(cx), &mut state);
            let caret = r.start + ins.len();
            assert!(e.apply(vec![Splice { from: r.start, to: r.end, insert: ins }], caret, EditKind::Op, cx));
        });
    }
    assert_ne!(text(cx, &ed), original);
    let mut n = 0;
    while can_undo(cx, &ed) {
        ed.update(cx, |e, cx| e.undo(cx));
        n += 1;
        assert!(n <= 100);
    }
    assert_eq!(n, 100);
    assert_eq!(text(cx, &ed), original);
    assert!(!dirty(cx, &ed));
}

#[gpui_kit::test]
fn replace_document_clears_undo(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, END);
    type_str(cx, win, &ed, "a");
    cx.simulate_keystrokes(win, "ctrl-/");
    assert!(ed.read_with(cx, |e, cx| e.can_redo(cx)));
    type_str(cx, win, &ed, "b");
    assert!(dirty(cx, &ed));
    let doc = Document::parse("* New\n".to_string(), &Defaults::default());
    ed.update(cx, |e, cx| e.reload_document(doc, false, cx));
    assert!(!can_undo(cx, &ed));
    assert!(!ed.read_with(cx, |e, cx| e.can_redo(cx)));
    assert!(!dirty(cx, &ed));
    assert_eq!(ed.read_with(cx, |e, cx| e.state_id(cx)), 0);
}

#[gpui_kit::test]
fn trim_past_saved_point_stays_dirty(cx: &mut TestAppContext) {
    let (win, ed) = open(cx, "* A\n", Startup::ShowAll);
    goto(cx, &ed, 4);
    let big = "y".repeat(en_editor::undo::UNDO_LIMIT_BYTES + 10);
    ed.update(cx, |e, cx| {
        assert!(e.apply(vec![Splice { from: 4, to: 4, insert: big }], 4, EditKind::Yank, cx));
    });
    type_str(cx, win, &ed, "q");
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx)));
    cx.simulate_keystrokes(win, "ctrl-/");
    assert!(ed.read_with(cx, |e, cx| e.is_dirty(cx)), "the trimmed history never reaches the saved point");
}
