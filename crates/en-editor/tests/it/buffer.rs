//! The shared buffer (plan 10, Task 1): plain struct calls, no window.
use en_editor::buffer::{map_view_point, Buffer};
use en_editor::EditKind;
use org_core::{Defaults, Document, Splice};
use org_view::LinesChange;

fn buffer(text: &str) -> Buffer {
    let d = Defaults::default();
    Buffer::new(Document::parse(text.to_string(), &d), None, d)
}

fn splice(from: usize, to: usize, insert: &str) -> Splice {
    Splice { from, to, insert: insert.to_string() }
}

/// One typed `s` at `at` from view `origin`.
fn type_at(b: &mut Buffer, at: usize, s: &str, origin: u64) {
    b.edit(vec![splice(at, at, s)], EditKind::Typing, origin, at, at + s.len());
}

#[test]
fn edit_returns_change_and_bumps_version() {
    let mut b = buffer("* A\nbody\n");
    assert_eq!(b.version(), 0);
    assert!(!b.is_dirty());
    let c = b.edit(vec![splice(5, 5, "x")], EditKind::Typing, 7, 5, 6);
    assert_eq!(b.version(), 1);
    assert_eq!(b.text(), "* A\nbxody\n");
    assert_eq!(c.version, 1);
    assert_eq!(c.origin, 7);
    assert_eq!(c.splices, vec![splice(5, 5, "x")]);
    assert!(c.moved.is_empty());
    // The re-scanned unit is the owning heading's section: its two lines, no more.
    assert_eq!(c.lines, LinesChange { old: 0..2, new_len: 2 });
    assert!(b.is_dirty());
    assert_eq!(b.last_change(), Some(&c));
    assert_eq!(c.reparse.heads.len(), c.reparse.new_heads);
    assert_eq!(b.document().outline.headlines.len(), 1);
    assert_eq!(b.document().outline.headlines[0].level, 1);
}

#[test]
fn undo_merges_only_same_origin() {
    let mut b = buffer("* A\n\n");
    type_at(&mut b, 4, "a", 1);
    type_at(&mut b, 5, "b", 1);
    type_at(&mut b, 6, "c", 1);
    assert_eq!(b.undo_len(), 1);
    type_at(&mut b, 7, "d", 2);
    assert_eq!(b.undo_len(), 2);
}

#[test]
fn map_view_point_keeps_point_before_insert() {
    let insert = [splice(5, 5, "xyz")];
    assert_eq!(map_view_point(&insert, 5), 5);
    assert_eq!(map_view_point(&insert, 6), 6 + 3);
    assert_eq!(map_view_point(&[splice(3, 8, "")], 6), 3);
}

#[test]
fn swap_reload_clears_history() {
    let mut b = buffer("* A\n\n");
    type_at(&mut b, 4, "a", 1);
    type_at(&mut b, 5, "b", 2);
    let reloaded = Document::parse("* B\n".to_string(), &Defaults::default());
    let old = b.swap(reloaded, true);
    assert_eq!(old.text, "* A\nab\n");
    assert_eq!(b.text(), "* B\n");
    assert!(!b.can_undo());
    assert_eq!(b.state_id(), 0);
    assert!(!b.is_dirty());

    type_at(&mut b, 3, "c", 1);
    let (len, id) = (b.undo_len(), b.state_id());
    let reparsed = Document::parse(b.text().to_string(), &Defaults::default());
    b.swap(reparsed, false);
    assert!(b.can_undo());
    assert_eq!((b.undo_len(), b.state_id()), (len, id));
    assert!(b.is_dirty());
}

/// An editor in a window, focused, under the Emacs preset's key context.
mod window {
    use en_editor::{EditorTheme, OrgEditor};
    use gpui_kit::{
        div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, EntityInputHandler as _, Hsla,
        InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window,
        WindowBounds, WindowOptions,
    };
    use org_core::{Defaults, Document, Startup};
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

    struct Wrap(Entity<OrgEditor>);

    impl Render for Wrap {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().key_context("preset_emacs").size_full().child(self.0.clone())
        }
    }

    pub fn open(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<OrgEditor>) {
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
                    let fold = InitialFold::Startup(Startup::ShowAll);
                    let ed = cx.new(|cx| OrgEditor::new(doc, None, fold, theme(), cx));
                    cx.new(|_| Wrap(ed))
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

    /// Type `s` one character at a time through the input handler.
    pub fn type_str(cx: &mut TestAppContext, win: AnyWindowHandle, ed: &Entity<OrgEditor>, s: &str) {
        for c in s.chars() {
            let c = c.to_string();
            // A keystroke without ctrl first clears the editor's ctrl-chord flag.
            cx.simulate_keystrokes(win, "f12");
            cx.update_window(win, |_, w, cx| ed.update(cx, |e, cx| e.replace_text_in_range(None, &c, w, cx))).unwrap();
        }
    }
}

#[gpui_kit::test]
fn new_editor_owns_a_buffer(cx: &mut gpui_kit::TestAppContext) {
    let (win, ed) = window::open(cx, "* A\nbody\n");
    let (version, dirty) = ed.read_with(cx, |e, cx| {
        let b = e.buffer().read(cx);
        assert_eq!(b.text(), e.document(cx).text);
        assert_eq!(b.text(), "* A\nbody\n");
        (b.version(), b.is_dirty())
    });
    assert!(!dirty);
    window::type_str(cx, win, &ed, "x");
    ed.read_with(cx, |e, cx| {
        let b = e.buffer().read(cx);
        assert_eq!(b.text(), "x* A\nbody\n");
        assert_ne!(b.version(), version);
        assert!(b.is_dirty());
    });
}

#[gpui_kit::test]
fn editor_undo_is_the_buffers(cx: &mut gpui_kit::TestAppContext) {
    let (win, ed) = window::open(cx, "* A\nbody\n");
    window::type_str(cx, win, &ed, "ab");
    let buffer = ed.read_with(cx, |e, _| e.buffer().clone());
    buffer.read_with(cx, |b, _| {
        assert!(b.can_undo());
        assert_eq!(b.undo_len(), 1);
    });
    cx.simulate_keystrokes(win, "ctrl-/");
    buffer.read_with(cx, |b, _| {
        assert_eq!(b.text(), "* A\nbody\n");
        assert!(!b.can_undo());
        assert!(!b.is_dirty());
    });
}
