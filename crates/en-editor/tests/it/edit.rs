use en_editor::{EditKind, EditorEvent, EditorTheme, OrgEditor};
use gpui_kit::{
    point, px, size, AppContext as _, Bounds, Entity, Hsla, Subscription, TestAppContext, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Splice, Startup};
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

type Events = Rc<RefCell<Vec<EditorEvent>>>;

fn open(cx: &mut TestAppContext, text: &str, s: Startup) -> (Entity<OrgEditor>, Events, Subscription) {
    cx.update(gpui_kit::init);
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(400.))))),
        ..Default::default()
    };
    let (_, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx))
            })
        })
        .expect("open window");
    cx.run_until_parked();
    let ev: Events = Default::default();
    let e2 = ev.clone();
    let sub = cx.update(|cx| cx.subscribe(&ed, move |_, e: &EditorEvent, _| e2.borrow_mut().push(e.clone())));
    (ed, ev, sub)
}

fn edited(ev: &Events) -> usize {
    ev.borrow().iter().filter(|e| matches!(e, EditorEvent::Edited { .. })).count()
}

const REVEALED: &str = "Folded text revealed; repeat the edit to apply it";

#[gpui_kit::test]
fn insert_at_point_types(cx: &mut TestAppContext) {
    let (ed, ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll);
    ed.update(cx, |e, cx| e.set_point(8, cx));
    assert!(ed.update(cx, |e, cx| e.insert_at_point("!", cx)));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), "* A\nbody!\n");
        assert_eq!(e.point(), 9);
        assert_eq!(e.version(cx), 1);
    });
    assert_eq!(edited(&ev), 1);
    assert!(ev.borrow().contains(&EditorEvent::Edited { version: 1 }));
}

#[gpui_kit::test]
fn rows_follow_edit(cx: &mut TestAppContext) {
    let (ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll);
    let before = ed.read_with(cx, |e, _| e.view().rows().len());
    ed.update(cx, |e, cx| e.set_point(8, cx));
    assert!(ed.update(cx, |e, cx| e.insert_at_point("\n* B", cx)));
    cx.run_until_parked();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.view().rows().len(), before + 1);
        assert!(e.drawn_rows().iter().any(|r| r.text.contains('B')), "{:?}", e.drawn_rows());
    });
}

#[gpui_kit::test]
fn read_only_refuses(cx: &mut TestAppContext) {
    let (ed, ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll);
    ed.update(cx, |e, cx| {
        e.set_read_only(true, cx);
        e.set_point(8, cx);
    });
    assert!(ed.read_with(cx, |e, cx| e.read_only(cx)));
    assert!(!ed.update(cx, |e, cx| e.insert_at_point("x", cx)));
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), "* A\nbody\n");
        assert_eq!(e.version(cx), 0);
    });
    assert!(ev.borrow().contains(&EditorEvent::Message("Buffer is read-only".into())));
    assert_eq!(edited(&ev), 0);
}

#[gpui_kit::test]
fn typing_at_folded_heading_end_reveals_and_aborts(cx: &mut TestAppContext) {
    let (ed, ev, _s) = open(cx, "* A\nbody\n* B\n", Startup::Overview);
    ed.update(cx, |e, cx| e.set_point(3, cx));
    cx.run_until_parked();
    assert!(!ed.read_with(cx, |e, _| e.drawn_rows().iter().any(|r| r.text == "body")));
    assert!(!ed.update(cx, |e, cx| e.insert_at_point("x", cx)));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), "* A\nbody\n* B\n");
        assert!(e.drawn_rows().iter().any(|r| r.text == "body"), "{:?}", e.drawn_rows());
    });
    assert!(ev.borrow().contains(&EditorEvent::Message(REVEALED.into())));
    assert!(ed.update(cx, |e, cx| e.insert_at_point("x", cx)));
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "* Ax\nbody\n* B\n");
}

#[gpui_kit::test]
fn typing_after_folded_subtree_reveals_and_aborts(cx: &mut TestAppContext) {
    let text = "* A\nbody\n* B\n";
    let (ed, ev, _s) = open(cx, text, Startup::Overview);
    let b = text.find("* B").unwrap();
    ed.update(cx, |e, cx| e.set_point(b, cx));
    cx.run_until_parked();
    assert!(!ed.update(cx, |e, cx| e.insert_at_point("x", cx)));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), text);
        assert!(e.drawn_rows().iter().any(|r| r.text == "body"), "{:?}", e.drawn_rows());
    });
    assert!(ev.borrow().contains(&EditorEvent::Message(REVEALED.into())));
    assert!(ed.update(cx, |e, cx| e.insert_at_point("x", cx)));
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "* A\nbody\nx* B\n");
}

#[gpui_kit::test]
fn apply_op_edits_hidden_bytes(cx: &mut TestAppContext) {
    let (ed, _ev, _s) = open(cx, "* A\nbody\n* B\n", Startup::Overview);
    let s = Splice { from: 4, to: 8, insert: "BODY".into() };
    assert!(ed.update(cx, |e, cx| e.apply(vec![s], 0, EditKind::Op, cx)));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), "* A\nBODY\n* B\n");
        assert!(!e.drawn_rows().iter().any(|r| r.text == "BODY"), "still folded: {:?}", e.drawn_rows());
        assert!(e.drawn_rows().iter().any(|r| r.text.starts_with("* A") || r.text.starts_with('A')));
    });
}

#[gpui_kit::test]
fn replace_document_resets(cx: &mut TestAppContext) {
    let (ed, _ev, _s) = open(cx, "* A\nbody\n", Startup::ShowAll);
    let text = "* X\n** Y\nz\n* W\n";
    let doc = Document::parse(text.to_string(), &Defaults::default());
    ed.update(cx, |e, cx| e.reload_document(doc, false, cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), text);
        // A reload carries folds by outline path: unmatched headings come back folded.
        assert_eq!(e.view().rows().len(), 2);
        assert!(!e.drawn_rows().iter().any(|r| r.text == "z"), "{:?}", e.drawn_rows());
    });
}

#[gpui_kit::test]
fn typing_after_a_padded_keyword_changes_source_only(cx: &mut TestAppContext) {
    let (ed, _ev, _s) = open(cx, "* TODO x\n", Startup::ShowAll);
    ed.update(cx, |e, cx| e.set_point(6, cx));
    assert!(ed.update(cx, |e, cx| e.insert_at_point("S", cx)));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), "* TODOS x\n");
        assert_eq!(e.point(), 7);
    });
    ed.update(cx, |e, cx| e.undo(cx));
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| assert_eq!(e.text(cx), "* TODO x\n"));
}
