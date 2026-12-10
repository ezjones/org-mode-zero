use en_editor::{EditorEvent, EditorTheme, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, EntityInputHandler as _, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext,
    Window, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};
use std::cell::RefCell;
use std::rc::Rc;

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
        faces: Rc::new(faces),
        heading_colors: [gpui_kit::black(); 8],
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
    }
}

/// The editor under a `preset_emacs` node, as the Workspace's outer node supplies it.
struct Wrap(Entity<OrgEditor>);

impl Render for Wrap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().key_context("preset_emacs").size_full().child(self.0.clone())
    }
}

type Events = Rc<RefCell<Vec<EditorEvent>>>;

fn open(cx: &mut TestAppContext, text: &str, s: Startup) -> (AnyWindowHandle, Entity<OrgEditor>, Events, Subscription) {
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
    let ev: Events = Default::default();
    let e2 = ev.clone();
    let sub = cx.update(|cx| cx.subscribe(&ed, move |_, e: &EditorEvent, _| e2.borrow_mut().push(e.clone())));
    (win, ed, ev, sub)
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

const T: &str = "* A\nx\n";

#[gpui_kit::test]
fn compose_then_commit(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(None, "に", Some(1..1), w, cx));
    assert_eq!(text(cx, &ed), "* A\nにx\n");
    assert_eq!(call(cx, win, &ed, |e, w, cx| e.marked_text_range(w, cx)), Some(0..1));
    assert!(ed.read_with(cx, |e, _| e.composing()));
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(None, "日本", w, cx));
    assert_eq!(text(cx, &ed), "* A\n日本x\n");
    assert_eq!(call(cx, win, &ed, |e, w, cx| e.marked_text_range(w, cx)), None);
    assert!(!ed.read_with(cx, |e, _| e.composing()));
    assert_eq!(point_of(cx, &ed), 4 + "日本".len());
}

#[gpui_kit::test]
fn dead_key_compose(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(None, "´", None, w, cx));
    assert_eq!(text(cx, &ed), "* A\n´x\n");
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(None, "é", w, cx));
    assert_eq!(text(cx, &ed), "* A\néx\n");
    assert!(!ed.read_with(cx, |e, _| e.composing()));
}

#[gpui_kit::test]
fn cancel_composition(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(None, "k", None, w, cx));
    assert_eq!(text(cx, &ed), "* A\nkx\n");
    let marked = call(cx, win, &ed, |e, w, cx| e.marked_text_range(w, cx));
    assert_eq!(marked, Some(0..1));
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(marked, "", None, w, cx));
    call(cx, win, &ed, |e, w, cx| e.unmark_text(w, cx));
    assert_eq!(text(cx, &ed), T);
    assert!(!ed.read_with(cx, |e, _| e.composing()));
    assert_eq!(point_of(cx, &ed), 4);
}

#[gpui_kit::test]
fn bounds_for_range_on_caret_row(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 5);
    let b = call(cx, win, &ed, |e, w, cx| {
        e.bounds_for_range(0..1, Bounds::new(point(px(0.), px(0.)), size(px(600.), px(800.))), w, cx)
    });
    let caret = ed.read_with(cx, |e, _| e.drawn_carets());
    let b = b.expect("bounds");
    assert_eq!(b.origin.y, caret[0].1.origin.y);
}

#[gpui_kit::test]
fn marked_text_is_underlined(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, T, Startup::ShowAll);
    goto(cx, &ed, 4);
    call(cx, win, &ed, |e, w, cx| e.replace_and_mark_text_in_range(None, "に", None, w, cx));
    cx.run_until_parked();
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    let r = rows.iter().find(|r| r.text == "にx").expect("row");
    assert_eq!(r.underlines, vec![0..3]);
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(None, "日", w, cx));
    cx.run_until_parked();
    let rows = ed.read_with(cx, |e, _| e.drawn_rows());
    assert!(rows.iter().all(|r| r.underlines.is_empty()));
}

/// #363: an empty file has no lines; the input handler's queries and the first typed character must not panic.
#[gpui_kit::test]
fn typing_into_an_empty_file(cx: &mut TestAppContext) {
    let (win, ed, _ev, _s) = open(cx, "", Startup::ShowAll);
    assert_eq!(call(cx, win, &ed, |e, w, cx| e.selected_text_range(false, w, cx)).map(|s| s.range), Some(0..0));
    assert_eq!(call(cx, win, &ed, |e, w, cx| e.marked_text_range(w, cx)), None);
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(None, "a", w, cx));
    assert_eq!(text(cx, &ed), "a");
    assert_eq!(point_of(cx, &ed), 1);
    // And back to empty again: delete the one character, then type.
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(Some(0..1), "", w, cx));
    assert_eq!(text(cx, &ed), "");
    call(cx, win, &ed, |e, w, cx| e.replace_text_in_range(None, "b", w, cx));
    assert_eq!(text(cx, &ed), "b");
}
