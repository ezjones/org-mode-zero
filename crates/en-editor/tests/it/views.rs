//! Two views of one buffer (plan 10, Tasks 3a and 3b): followers, points, one undo history, and each view's
//! own folds, narrowing and composition.
use en_editor::buffer::{map_view_point, Buffer, BufferEvent};
use en_editor::{EditKind, EditorEvent, EditorTheme, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, EntityInputHandler as _, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription, TestAppContext, Window,
    WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Splice, Startup};
use org_view::{Face, InitialFold, Local, RowsChange, View};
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

/// Both views drawn side by side under the Emacs preset's key context.
struct Pair(Entity<OrgEditor>, Entity<OrgEditor>);

impl Render for Pair {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("preset_emacs")
            .size_full()
            .child(div().w_full().h_1_2().child(self.0.clone()))
            .child(div().w_full().h_1_2().child(self.1.clone()))
    }
}

struct Two {
    win: AnyWindowHandle,
    a: Entity<OrgEditor>,
    b: Entity<OrgEditor>,
    buffer: Entity<Buffer>,
}

/// View A over `text`, and view B made from A's state over A's buffer.
fn open(cx: &mut TestAppContext, text: &str) -> Two {
    cx.update(|cx| {
        gpui_kit::init(cx);
        en_editor::bind_keys(cx);
    });
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(1600.))))),
        ..Default::default()
    };
    let (win, pair) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                let fold = InitialFold::Startup(Startup::ShowAll);
                let a: Entity<OrgEditor> = cx.new(|cx| OrgEditor::new(doc, None, fold, theme(), cx));
                let state = a.read(cx).view_state(cx);
                let buffer: Entity<Buffer> = a.read(cx).buffer().clone();
                let b: Entity<OrgEditor> = cx.new(|cx| OrgEditor::new_view(&buffer, state, theme(), cx));
                cx.new(|_| Pair(a, b))
            })
        })
        .expect("open window");
    let (a, b) = pair.read_with(cx, |p, _| (p.0.clone(), p.1.clone()));
    let buffer = a.read_with(cx, |e, _| e.buffer().clone());
    cx.run_until_parked();
    Two { win, a, b, buffer }
}

fn focus(cx: &mut TestAppContext, win: AnyWindowHandle, ed: &Entity<OrgEditor>) {
    cx.update_window(win, |_, w, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(w, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Focus `ed`, then press `keys`.
fn keys(cx: &mut TestAppContext, win: AnyWindowHandle, ed: &Entity<OrgEditor>, keys: &str) {
    focus(cx, win, ed);
    cx.simulate_keystrokes(win, keys);
}

/// Focus `ed` and type `s` one character at a time through the input handler.
fn type_str(cx: &mut TestAppContext, win: AnyWindowHandle, ed: &Entity<OrgEditor>, s: &str) {
    focus(cx, win, ed);
    for c in s.chars() {
        let c = c.to_string();
        // A keystroke without ctrl first clears the editor's ctrl-chord flag.
        cx.simulate_keystrokes(win, "f12");
        cx.update_window(win, |_, w, cx| ed.update(cx, |e, cx| e.replace_text_in_range(None, &c, w, cx))).unwrap();
    }
    cx.run_until_parked();
}

fn goto(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, p: usize) {
    ed.update(cx, |e, cx| e.set_point(p, cx));
    cx.run_until_parked();
}

fn text(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

fn point_of(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> usize {
    ed.read_with(cx, |e, _| e.point())
}

fn dirty(cx: &TestAppContext, ed: &Entity<OrgEditor>) -> bool {
    ed.read_with(cx, |e, cx| e.is_dirty(cx))
}

fn splice(from: usize, to: usize, insert: &str) -> Splice {
    Splice { from, to, insert: insert.to_string() }
}

/// One `Op` edit through `ed`.
fn apply(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, s: Splice) {
    let caret = s.from + s.insert.len();
    assert!(ed.update(cx, |e, cx| e.apply(vec![s], caret, EditKind::Op, cx)));
    cx.run_until_parked();
}

type Log<T> = Rc<RefCell<Vec<T>>>;

fn buffer_events(cx: &mut TestAppContext, buffer: &Entity<Buffer>) -> (Log<BufferEvent>, Subscription) {
    let log: Log<BufferEvent> = Default::default();
    let to = log.clone();
    let sub = cx.update(|cx| cx.subscribe(buffer, move |_, ev: &BufferEvent, _| to.borrow_mut().push(ev.clone())));
    (log, sub)
}

#[gpui_kit::test]
fn typing_in_one_view_shows_in_the_other(cx: &mut TestAppContext) {
    // 40 lines in ten small sections, so one section is far less than the file.
    let file: String = (0..10).map(|i| format!("* H{i}\nbody {i}a\nbody {i}b\nbody {i}c\n")).collect();
    let t = open(cx, &file);
    let n: usize = t.buffer.read_with(cx, |b, _| b.view_count());
    assert_eq!(n, 2);
    // B folds a later section.
    goto(cx, &t.b, file.find("* H6").unwrap());
    keys(cx, t.win, &t.b, "tab");
    let b_rows = t.b.read_with(cx, |e, _| e.view().rows().len());
    assert_eq!(b_rows, t.a.read_with(cx, |e, _| e.view().rows().len()) - 3, "B did not fold H6");

    let (edits, _s1) = buffer_events(cx, &t.buffer);
    let follower: Log<EditorEvent> = Default::default();
    let to = follower.clone();
    let _s2 = cx.update(|cx| cx.subscribe(&t.b, move |_, ev: &EditorEvent, _| to.borrow_mut().push(ev.clone())));

    // The end of line 2 (the first body line).
    let at = file.find("body 0a").unwrap() + "body 0a".len();
    goto(cx, &t.a, at);
    type_str(cx, t.win, &t.a, "xyz");

    assert_eq!(text(cx, &t.a), file.replace("body 0a", "body 0axyz"));
    assert_eq!(text(cx, &t.b), text(cx, &t.a));
    t.b.read_with(cx, |e, cx| {
        let fresh = View::new(e.document(cx), t.buffer.read(cx).lines(), InitialFold::Remembered(e.view().remember()));
        assert_eq!(e.view().rows(), fresh.rows());
        assert_eq!(e.view().rows().len(), b_rows, "B's fold was lost");
        // Only the edited heading's section (the line table's unit), not the file's rows.
        let follow: Option<RowsChange> = e.last_follow();
        assert_eq!(follow, Some(RowsChange { old: 0..4, new_len: 4 }));
    });
    assert_eq!(*edits.borrow(), vec![BufferEvent::Edited { heads_changed: false }; 3]);
    let leaked: Vec<EditorEvent> = follower
        .borrow()
        .iter()
        .filter(|e| matches!(e, EditorEvent::Edited { .. } | EditorEvent::PointMoved { .. }))
        .cloned()
        .collect();
    assert!(leaked.is_empty(), "the follower emitted {leaked:?}");
}

#[gpui_kit::test]
fn follower_point_maps_and_clamps(cx: &mut TestAppContext) {
    const BOM: usize = '\u{FEFF}'.len_utf8();
    let file = "\u{FEFF}* A\r\nline two\r\nline three\r\nline four\r\n";
    let t = open(cx, file);
    let line3 = file.find("line three").unwrap();
    goto(cx, &t.b, line3);
    assert_eq!(point_of(cx, &t.b), line3);

    let legal = |cx: &TestAppContext| {
        let (s, p) = (text(cx, &t.b), point_of(cx, &t.b));
        assert!(s.starts_with('\u{FEFF}') && p >= BOM, "point {p} before the BOM");
        assert!(s.is_char_boundary(p), "point {p} inside a char");
        assert!(!(s[..p].ends_with('\r') && s[p..].starts_with('\n')), "point {p} between CR and LF in {s:?}");
    };

    // A range ending at B's point minus 1 becomes a CRLF.
    apply(cx, &t.a, splice(line3 - 5, line3 - 1, "\r\n"));
    legal(cx);
    assert_eq!(point_of(cx, &t.b), text(cx, &t.b).find("line three").unwrap());

    // An insert exactly at B's point leaves B before it.
    let p = point_of(cx, &t.b);
    apply(cx, &t.a, splice(p, p, "new "));
    legal(cx);
    assert_eq!(point_of(cx, &t.b), p);

    // A removal around B's point whose mapped place is between CR and LF: the follower clamps it.
    let p = text(cx, &t.b).find("line four").unwrap();
    goto(cx, &t.b, p);
    let s = [splice(p - 1, p + 2, "\nq")];
    let m = map_view_point(&s, p);
    let after = org_core::apply_splices(&text(cx, &t.b), &s);
    assert_eq!(&after.as_bytes()[m - 1..=m], b"\r\n", "the case must need the clamp");
    apply(cx, &t.a, s[0].clone());
    legal(cx);
    assert_eq!(point_of(cx, &t.b), m - 1);

    // A removal from the first character after the BOM past B's point.
    let end = point_of(cx, &t.b) + 2;
    apply(cx, &t.a, splice(BOM, end, ""));
    legal(cx);
    assert_eq!(point_of(cx, &t.b), BOM);
}

#[gpui_kit::test]
fn undo_in_either_view_one_history(cx: &mut TestAppContext) {
    const FILE: &str = "* A\nbody\n* B\nmore\n";
    const AT: usize = "* A\nbody".len();
    let t = open(cx, FILE);
    goto(cx, &t.a, AT);
    type_str(cx, t.win, &t.a, "abc");
    let typed = "* A\nbodyabc\n* B\nmore\n";
    assert_eq!(text(cx, &t.b), typed);
    // One group, though B followed each key.
    assert_eq!(t.buffer.read_with(cx, |b, _| b.undo_len()), 1);
    assert!(dirty(cx, &t.a) && dirty(cx, &t.b));

    goto(cx, &t.b, 0);
    keys(cx, t.win, &t.b, "ctrl-/");
    assert_eq!(text(cx, &t.a), FILE);
    assert_eq!(text(cx, &t.b), FILE);
    assert_eq!(point_of(cx, &t.b), AT, "the undoing view shows the edited place");
    assert!(!dirty(cx, &t.a) && !dirty(cx, &t.b));

    keys(cx, t.win, &t.a, "ctrl-?");
    assert_eq!(text(cx, &t.a), typed);
    assert_eq!(text(cx, &t.b), typed);
    assert_eq!(point_of(cx, &t.a), AT + 3);
    assert_eq!(point_of(cx, &t.b), AT, "text arrived at B's point: B stays before it");
    assert!(dirty(cx, &t.a) && dirty(cx, &t.b));

    // Typing after a redo or an undo starts its own entry, not merged into the one below.
    type_str(cx, t.win, &t.a, "d");
    assert_eq!(t.buffer.read_with(cx, |b, _| b.undo_len()), 2);
    keys(cx, t.win, &t.a, "ctrl-/");
    type_str(cx, t.win, &t.a, "e");
    assert_eq!(t.buffer.read_with(cx, |b, _| b.undo_len()), 2);
}

#[gpui_kit::test]
fn follow_from_outside_in_one_turn(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nbody\n* B\nmore\n");
    let (edits, _sub) = buffer_events(cx, &t.buffer);
    let at = "* A\nbody\n".len();
    let rows = t.b.read_with(cx, |e, _| e.view().rows().len());
    cx.update(|cx| {
        assert!(t.a.update(cx, |e, cx| e.apply(vec![splice(at, at, "** new\n")], at, EditKind::Op, cx)));
        // Same turn: nothing deferred.
        let b = t.b.read(cx);
        assert_eq!(b.view().rows().len(), rows + 1);
        assert_eq!(b.text(cx), "* A\nbody\n** new\n* B\nmore\n");
    });
    cx.run_until_parked();
    // A heading added, then a level changed.
    apply(cx, &t.a, splice(at, at, "*"));
    assert_eq!(text(cx, &t.b), "* A\nbody\n*** new\n* B\nmore\n");
    assert_eq!(*edits.borrow(), vec![BufferEvent::Edited { heads_changed: true }; 2]);
}

// Task 3b: whole-document changes, moves, folds, narrowing and composition across views.

/// The outline index of the heading titled `title` (several tests reorder headings).
fn head(cx: &TestAppContext, ed: &Entity<OrgEditor>, title: &str) -> usize {
    ed.read_with(cx, |e, cx| {
        let d = e.document(cx);
        d.outline.headlines.iter().position(|h| d.text[h.title.clone()].trim() == title).expect("heading")
    })
}

fn fold(cx: &mut TestAppContext, ed: &Entity<OrgEditor>, title: &str) {
    let i = head(cx, ed, title);
    ed.update(cx, |e, cx| e.fold_heads(i..i + 1, cx));
    cx.run_until_parked();
}

/// This view's fold state of the heading titled `title`.
fn fold_of(cx: &TestAppContext, ed: &Entity<OrgEditor>, title: &str) -> Local {
    let i = head(cx, ed, title);
    ed.read_with(cx, |e, _| e.view().head_folds(i..i + 1)[0].local)
}

/// `ed`'s rows are those of a view built fresh over the buffer with its folds (and its narrowing).
fn assert_fresh_rows(cx: &TestAppContext, ed: &Entity<OrgEditor>) {
    ed.read_with(cx, |e, cx| {
        let (doc, lines) = (e.document(cx), e.buffer().read(cx).lines());
        let mut fresh = View::new(doc, lines, InitialFold::Remembered(e.view().remember()));
        if let Some(n) = e.view().narrowed() {
            fresh.narrow_to_subtree(doc, lines, n.start);
        }
        assert_eq!(e.view().rows(), fresh.rows());
    });
}

#[gpui_kit::test]
fn reload_keeps_each_views_folds(cx: &mut TestAppContext) {
    let t = open(cx, "* A\na body\n* B\nb body\n");
    // History to clear.
    goto(cx, &t.a, "* A\na body".len());
    type_str(cx, t.win, &t.a, "x");
    assert!(dirty(cx, &t.a));
    fold(cx, &t.a, "A");
    fold(cx, &t.b, "B");
    goto(cx, &t.a, 0);
    let at_b = text(cx, &t.b).find("* B").unwrap();
    goto(cx, &t.b, at_b);

    let new = "* B\nb new\n* A\na new\n";
    let doc = Document::parse(new.to_string(), &Defaults::default());
    t.a.update(cx, |e, cx| e.reload_document(doc, false, cx));
    cx.run_until_parked();

    for ed in [&t.a, &t.b] {
        assert_eq!(text(cx, ed), new);
        assert!(!dirty(cx, ed));
        assert!(!ed.read_with(cx, |e, cx| e.read_only(cx)));
    }
    assert_eq!(fold_of(cx, &t.a, "A"), Local::Folded);
    assert_ne!(fold_of(cx, &t.a, "B"), Local::Folded);
    assert_eq!(fold_of(cx, &t.b, "B"), Local::Folded);
    assert_ne!(fold_of(cx, &t.b, "A"), Local::Folded);
    assert_fresh_rows(cx, &t.a);
    assert_fresh_rows(cx, &t.b);
    // Each view's point went with its own heading.
    assert_eq!(point_of(cx, &t.a), new.find("* A").unwrap());
    assert_eq!(point_of(cx, &t.b), new.find("* B").unwrap());
    t.buffer.read_with(cx, |b, _| {
        assert_eq!(b.undo_len(), 0);
        assert!(!b.can_undo() && !b.can_redo());
    });

    // Read-only reaches every view.
    let doc = Document::parse(new.to_string(), &Defaults::default());
    t.b.update(cx, |e, cx| e.reload_document(doc, true, cx));
    cx.run_until_parked();
    for ed in [&t.a, &t.b] {
        assert!(ed.read_with(cx, |e, cx| e.read_only(cx)));
        assert!(!ed.update(cx, |e, cx| e.insert_at_point("z", cx)));
        assert_eq!(text(cx, ed), new);
    }
}

#[gpui_kit::test]
fn move_keeps_folds_in_both_views(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nx\n* B\ny\n");
    fold(cx, &t.a, "A");
    fold(cx, &t.b, "A");
    assert_ne!(fold_of(cx, &t.b, "B"), Local::Folded);
    goto(cx, &t.a, 0);
    keys(cx, t.win, &t.a, "alt-down");
    assert_eq!(text(cx, &t.b), "* B\ny\n* A\nx\n");
    for ed in [&t.a, &t.b] {
        assert_eq!(fold_of(cx, ed, "A"), Local::Folded);
        assert_ne!(fold_of(cx, ed, "B"), Local::Folded);
        assert_fresh_rows(cx, ed);
    }
}

#[gpui_kit::test]
fn edit_inside_other_views_fold_keeps_it_folded(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nbody\n* B\nmore\n");
    fold(cx, &t.b, "A");
    goto(cx, &t.b, "* A".len());
    let rows = t.b.read_with(cx, |e, _| e.view().rows().len());
    goto(cx, &t.a, "* A\nbody".len());
    type_str(cx, t.win, &t.a, "xyz");
    keys(cx, t.win, &t.a, "enter");
    type_str(cx, t.win, &t.a, "new");
    assert_eq!(text(cx, &t.b), "* A\nbodyxyz\nnew\n* B\nmore\n");
    assert_ne!(fold_of(cx, &t.a, "A"), Local::Folded);
    assert_eq!(fold_of(cx, &t.b, "A"), Local::Folded);
    assert_eq!(t.b.read_with(cx, |e, _| e.view().rows().len()), rows);
    assert_fresh_rows(cx, &t.b);
    t.b.read_with(cx, |e, cx| {
        // Its point is still on a drawn line.
        assert_eq!(e.view().visible_point(e.buffer().read(cx).lines(), e.point()), e.point(), "B's point is in hidden text");
        assert_eq!(e.point(), "* A".len());
    });
}

#[gpui_kit::test]
fn narrowed_follower_tracks_and_widens(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nx\n* B\ny\n* C\nz\n");
    let b_head = head(cx, &t.b, "B");
    t.b.update(cx, |e, cx| e.narrow_to_heading(b_head, cx));
    cx.run_until_parked();
    let shown = |cx: &TestAppContext| {
        t.b.read_with(cx, |e, cx| {
            let lines = e.buffer().read(cx).lines();
            e.view().rows().iter().map(|r| e.text(cx)[lines.lines[r.line].start..lines.lines[r.line].end].to_string()).collect::<Vec<_>>()
        })
    };
    let before = shown(cx);
    assert_eq!(before, ["* B", "y"]);

    // A body line of A's section, above `* B`.
    let at = text(cx, &t.a).find("x\n").unwrap();
    apply(cx, &t.a, splice(at, at, "new\n"));
    let now = text(cx, &t.b);
    let (from, to) = (now.find("* B").unwrap(), now.find("* C").unwrap());
    assert_eq!(t.b.read_with(cx, |e, _| e.view().narrowed()), Some(from..to));
    assert_eq!(shown(cx), before, "rows outside B's narrowing");
    assert_fresh_rows(cx, &t.b);

    // Deleting the `* B` subtree widens B.
    apply(cx, &t.a, splice(from, to, ""));
    assert_eq!(text(cx, &t.b), "* A\nnew\nx\n* C\nz\n");
    assert_eq!(t.b.read_with(cx, |e, _| e.view().narrowed()), None);
    assert_fresh_rows(cx, &t.b);
}

#[gpui_kit::test]
fn composition_ends_when_other_view_edits(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nbody\n* B\nmore\n");
    goto(cx, &t.b, "* A\nbody\n* B\nmore".len());
    cx.update_window(t.win, |_, w, cx| {
        t.b.update(cx, |e, cx| e.replace_and_mark_text_in_range(None, "に", None, w, cx));
    })
    .unwrap();
    cx.run_until_parked();
    assert!(t.b.read_with(cx, |e, _| e.composing()));
    assert!(t.buffer.read_with(cx, |b, cx| b.composing(cx)), "the buffer does not see B's composition");

    // A edits without taking focus, so nothing but the edit can end B's composition.
    goto(cx, &t.a, "* A\nbody".len());
    assert!(t.a.update(cx, |e, cx| e.insert_at_point("q", cx)));
    cx.run_until_parked();
    assert!(!t.b.read_with(cx, |e, _| e.composing()));
    assert!(!t.buffer.read_with(cx, |b, cx| b.composing(cx)));
    assert_eq!(cx.update_window(t.win, |_, w, cx| t.b.update(cx, |e, cx| e.marked_text_range(w, cx))).unwrap(), None);
    // B's composed text stays as typed.
    assert_eq!(text(cx, &t.b), "* A\nbodyq\n* B\nmoreに\n");
}

#[gpui_kit::test]
fn move_takes_a_followers_point_and_narrowing(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nx\n* B\ny\n");
    let a = head(cx, &t.b, "A");
    t.b.update(cx, |e, cx| e.narrow_to_heading(a, cx));
    goto(cx, &t.b, "* A\nx".len());
    goto(cx, &t.a, 0);
    keys(cx, t.win, &t.a, "alt-down");
    let now = text(cx, &t.b);
    assert_eq!(now, "* B\ny\n* A\nx\n");
    let at = now.find("* A").unwrap();
    assert_eq!(t.b.read_with(cx, |e, _| e.view().narrowed()), Some(at..now.len()));
    assert_eq!(point_of(cx, &t.b), at + "* A\nx".len());
    assert_fresh_rows(cx, &t.b);

    // Re-levelling or retitling the root keeps the narrowing.
    apply(cx, &t.a, splice(at, at, "*"));
    apply(cx, &t.a, splice(at + 3, at + 4, "renamed"));
    assert_eq!(text(cx, &t.b), "* B\ny\n** renamed\nx\n");
    assert_eq!(t.b.read_with(cx, |e, cx| e.narrowed_title(cx)), Some("renamed".into()));
    apply(cx, &t.a, splice(at, at + 1, ""));
    assert_eq!(t.b.read_with(cx, |e, cx| e.narrowed_title(cx)), Some("renamed".into()));

    // Joining the root's line to the one above removes the heading: widened.
    apply(cx, &t.a, splice(at - 1, at, ""));
    assert_eq!(t.b.read_with(cx, |e, _| e.view().narrowed()), None);
    assert_fresh_rows(cx, &t.b);
}

#[gpui_kit::test]
fn new_defaults_keep_an_open_find(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nbody\n* B\nbody\n");
    for ed in [&t.a, &t.b] {
        ed.update(cx, |e, cx| {
            e.find_begin(true, cx);
            e.find_update("body", cx);
        });
    }
    let marks = t.b.read_with(cx, |e, _| e.marks().to_vec());
    let d = Defaults { priority_lowest: 'D', ..Defaults::default() };
    t.a.update(cx, |e, cx| e.set_defaults(d, cx));
    cx.run_until_parked();
    for ed in [&t.a, &t.b] {
        assert_eq!(ed.read_with(cx, |e, _| e.marks().to_vec()), marks);
        assert_eq!(ed.update(cx, |e, cx| e.find_step(true, cx)).total, 2);
        // Cancel restores a view of the re-parsed document.
        ed.update(cx, |e, cx| e.find_end(false, cx));
        assert_eq!(point_of(cx, ed), 0);
        assert_fresh_rows(cx, ed);
    }
}

#[gpui_kit::test]
fn stale_view_state_is_rebuilt_over_the_current_text(cx: &mut TestAppContext) {
    let t = open(cx, "* A\nbody\n* B\nmore\n");
    goto(cx, &t.a, "* A\nbody\n* B\n".len());
    // A state taken before the buffer changed shape.
    let state = t.a.read_with(cx, |e, cx| e.view_state(cx));
    apply(cx, &t.a, splice(0, "* A\nbody\n".len(), ""));
    let buffer = t.buffer.clone();
    let stale = state.clone();
    let c: Entity<OrgEditor> = cx.update(|cx| cx.new(|cx| OrgEditor::new_view(&buffer, stale, theme(), cx)));
    t.a.update(cx, |e, cx| e.restore_view_state(state, cx));
    cx.run_until_parked();
    for ed in [&c, &t.a] {
        ed.read_with(cx, |e, cx| {
            let fresh = View::new(e.document(cx), t.buffer.read(cx).lines(), InitialFold::Remembered(e.view().remember()));
            assert_eq!(e.view().rows(), fresh.rows(), "rows of the old text");
            assert!(e.text(cx).is_char_boundary(e.point()));
        });
    }
}
