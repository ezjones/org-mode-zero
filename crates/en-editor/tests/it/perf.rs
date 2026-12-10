//! Release-mode budgets, headless: a proxy for the spec's Windows gates (the test text system shapes less
//! than DirectWrite does; Task 13 measures the real thing). Run with
//! `cargo test --release -p en-editor -- --ignored`. Each figure covers the action and the next frame.
use en_editor::actions::{CycleGlobal, Down, PageDown};
use en_editor::{EditorTheme, OrgEditor};
use gpui_kit::{
    div, point, px, size, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Hsla, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, Window, WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold};
use std::time::Instant;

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
        selection: gpui_kit::black(),
        keyword_colors: Default::default(),
        heading_weights: [gpui_kit::FontWeight::BOLD, gpui_kit::FontWeight::SEMIBOLD],
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Text in memory to the first drawn frame; returns the milliseconds and the focused editor.
fn open(cx: &mut TestAppContext, text: String, s: Startup) -> (f64, AnyWindowHandle, Entity<OrgEditor>) {
    cx.update(gpui_kit::init);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(900.), px(800.))))),
        ..Default::default()
    };
    let t = Instant::now();
    let doc = Document::parse(text, &Defaults::default());
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx))
            })
        })
        .expect("open window");
    cx.run_until_parked();
    let open_ms = ms(t);
    cx.update_window(win, |_, w, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(w, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(!ed.read_with(cx, |e, _| e.drawn_rows().is_empty()), "nothing was drawn");
    (open_ms, win, ed)
}

/// The action plus the frame it causes.
fn frame(cx: &mut TestAppContext, win: AnyWindowHandle, f: impl FnOnce(&mut Window, &mut gpui_kit::App)) -> f64 {
    let t = Instant::now();
    cx.update_window(win, |_, w, cx| f(w, cx)).unwrap();
    cx.run_until_parked();
    ms(t)
}

fn repeat(cx: &mut TestAppContext, win: AnyWindowHandle, n: usize, a: impl Fn() -> Box<dyn gpui_kit::Action>) -> f64 {
    median((0..n).map(|_| frame(cx, win, |w, cx| w.dispatch_action(a(), cx))).collect())
}

#[gpui_kit::test]
#[ignore]
fn open_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::journal(3_500_000, 7);
    let (t, _, _) = open(cx, text, Startup::ShowAll);
    eprintln!("open {t:.1} ms");
    assert!(t < 300., "open took {t:.1} ms");
}

#[gpui_kit::test]
#[ignore]
fn global_cycle_frame_budget(cx: &mut TestAppContext) {
    let (_, win, _) = open(cx, org_fixtures::journal(3_500_000, 7), Startup::ShowAll);
    let t = repeat(cx, win, 9, || Box::new(CycleGlobal));
    eprintln!("global cycle {t:.1} ms (median of 9)");
    assert!(t < 50., "global cycle took {t:.1} ms");
}

#[gpui_kit::test]
#[ignore]
fn caret_move_frame_budget(cx: &mut TestAppContext) {
    let (_, win, ed) = open(cx, org_fixtures::journal(3_500_000, 7), Startup::ShowAll);
    let t = repeat(cx, win, 20, || Box::new(Down));
    assert!(!ed.read_with(cx, |e, _| e.drawn_carets().is_empty()), "no caret was drawn");
    eprintln!("caret move {t:.1} ms (median of 20)");
    assert!(t < 16., "caret move took {t:.1} ms");
}

#[gpui_kit::test]
#[ignore]
fn scroll_page_frame_budget(cx: &mut TestAppContext) {
    let (_, win, ed) = open(cx, org_fixtures::journal(3_500_000, 7), Startup::ShowAll);
    let first = ed.read_with(cx, |e, _| e.drawn_rows()[0].text.clone());
    let t = repeat(cx, win, 20, || Box::new(PageDown));
    assert_ne!(first, ed.read_with(cx, |e, _| e.drawn_rows()[0].text.clone()), "the frame did not scroll");
    eprintln!("scroll page {t:.1} ms (median of 20)");
    assert!(t < 16., "page down took {t:.1} ms");
}

#[gpui_kit::test]
#[ignore]
fn huge_section_scroll_budget(cx: &mut TestAppContext) {
    let (_, win, ed) = open(cx, org_fixtures::big_section(655_000, 1), Startup::ShowAll);
    let t = repeat(cx, win, 20, || Box::new(PageDown));
    eprintln!("huge section scroll {t:.1} ms (median of 20)");
    assert!(ed.read_with(cx, |e, _| e.point()) > 0, "point did not move");
    assert!(t < 16., "page down in a huge section took {t:.1} ms");
}

#[gpui_kit::test]
#[ignore]
fn long_line_caret_frame_budget(cx: &mut TestAppContext) {
    let (_, win, ed) = open(cx, org_fixtures::long_line(80_000), Startup::ShowAll);
    // Caret from the heading into the long row, then a frame; repeated from the heading each time.
    let mut v = Vec::new();
    for _ in 0..9 {
        ed.update(cx, |e, cx| e.set_point(0, cx));
        cx.run_until_parked();
        v.push(frame(cx, win, |w, cx| w.dispatch_action(Box::new(Down), cx)));
        assert!(ed.read_with(cx, |e, _| e.point()) > 0, "caret did not enter the long row");
    }
    let t = median(v);
    eprintln!("long line caret {t:.1} ms (median of 9)");
    assert!(t < 16., "caret into the long line took {t:.1} ms");
}

/// `insert_at_point(text)` at `at`, then the frame it causes; median of 20, each insert must land.
fn typing_budget(cx: &mut TestAppContext, text: String, at: usize, ins: &str, name: &str) {
    let (_, win, ed) = open(cx, text, Startup::ShowAll);
    ed.update(cx, |e, cx| e.set_point(at, cx));
    cx.run_until_parked();
    let mut v = Vec::new();
    for _ in 0..20 {
        let v0 = ed.read_with(cx, |e, cx| e.version(cx));
        let t = Instant::now();
        let ok = cx.update_window(win, |_, _, cx| ed.update(cx, |e, cx| e.insert_at_point(ins, cx))).unwrap();
        cx.run_until_parked();
        v.push(ms(t));
        assert!(ok, "insert was refused");
        assert_eq!(ed.read_with(cx, |e, cx| e.version(cx)), v0 + 1, "the insert did not land");
    }
    let t = median(v);
    eprintln!("{name} {t:.1} ms (median of 20)");
    assert!(t < 16., "{name} took {t:.1} ms");
}

/// Byte offset of the end of the first body line of the heading nearest the middle of `text`.
fn mid_body(text: &str) -> usize {
    let mid = text.len() / 2;
    let h = text[mid..].find("\n* ").map_or(0, |i| mid + i + 1);
    let body = text[h..].find('\n').map_or(h, |i| h + i + 1);
    body + text[body..].find('\n').unwrap()
}

#[gpui_kit::test]
#[ignore]
fn typing_body_frame_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::journal(3_500_000, 7);
    let at = mid_body(&text);
    typing_budget(cx, text, at, "x", "typing body");
}

#[gpui_kit::test]
#[ignore]
fn typing_title_frame_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::journal(3_500_000, 7);
    let mid = text.len() / 2;
    let h = mid + text[mid..].find("\n* ").unwrap() + 1;
    let at = h + text[h..].find('\n').unwrap();
    typing_budget(cx, text, at, "x", "typing title");
}

#[gpui_kit::test]
#[ignore]
fn enter_frame_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::journal(3_500_000, 7);
    let at = mid_body(&text);
    typing_budget(cx, text, at, "\n", "enter");
}

#[gpui_kit::test]
#[ignore]
fn typing_at_start_frame_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::journal(3_500_000, 7);
    let h = text.find('\n').unwrap() + 1;
    let at = h + text[h..].find('\n').unwrap();
    typing_budget(cx, text, at, "x", "typing at start");
}

#[gpui_kit::test]
#[ignore]
fn big_section_typing_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::big_section(655_000, 1);
    let at = mid_body(&format!("\n{text}")).min(text.len() / 2).max(1);
    let at = text[at..].find('\n').map_or(at, |i| at + i);
    typing_budget(cx, text, at, "x", "big section typing");
}

#[gpui_kit::test]
#[ignore]
fn long_line_typing_budget(cx: &mut TestAppContext) {
    let text = org_fixtures::long_line(80_000);
    let at = text.len() / 2;
    typing_budget(cx, text, at, "x", "long line typing");
}

#[gpui_kit::test]
#[ignore]
fn find_budget(cx: &mut TestAppContext) {
    let (_, win, ed) = open(cx, org_fixtures::journal(3_500_000, 7), Startup::ShowAll);
    let mut v = Vec::new();
    for _ in 0..9 {
        ed.update(cx, |e, cx| {
            e.set_point(0, cx);
            e.find_begin(true, cx);
        });
        cx.run_until_parked();
        let mut total = 0;
        v.push(frame(cx, win, |_, cx| {
            total = ed.update(cx, |e, cx| e.find_update("meeting", cx)).total;
        }));
        assert!(total > 0, "no match for meeting");
        ed.update(cx, |e, cx| e.find_end(false, cx));
        cx.run_until_parked();
    }
    let t = median(v);
    eprintln!("find_update meeting {t:.1} ms (median of 9)");
    assert!(t < 16., "find_update took {t:.1} ms");
}

/// Two views drawn one above the other, each 800 px high as in `open`.
struct Pair(Entity<OrgEditor>, Entity<OrgEditor>);

impl Render for Pair {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(div().w_full().h_1_2().child(self.0.clone()))
            .child(div().w_full().h_1_2().child(self.1.clone()))
    }
}

#[gpui_kit::test]
#[ignore]
fn two_views_typing_budget(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let text = org_fixtures::journal(3_500_000, 7);
    let at = mid_body(&text);
    let doc = Document::parse(text, &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(900.), px(1600.))))),
        ..Default::default()
    };
    let (win, pair) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                let fold = InitialFold::Startup(Startup::ShowAll);
                let a: Entity<OrgEditor> = cx.new(|cx| OrgEditor::new(doc, None, fold, theme(), cx));
                a.update(cx, |e, cx| e.reveal_point(at, 0.5, cx));
                let state = a.read(cx).view_state(cx);
                let buffer = a.read(cx).buffer().clone();
                let b: Entity<OrgEditor> = cx.new(|cx| OrgEditor::new_view(&buffer, state, theme(), cx));
                cx.new(|_| Pair(a, b))
            })
        })
        .expect("open window");
    let (a, b) = pair.read_with(cx, |p, _| (p.0.clone(), p.1.clone()));
    cx.run_until_parked();
    // The first frame had no pane height: reveal again so both views show the edited place.
    for ed in [&a, &b] {
        ed.update(cx, |e, cx| e.reveal_point(at, 0.5, cx));
    }
    cx.run_until_parked();
    assert!(!b.read_with(cx, |e, _| e.drawn_rows().is_empty()), "B drew nothing");

    let mut v = Vec::new();
    for _ in 0..200 {
        let v0 = a.read_with(cx, |e, cx| e.version(cx));
        let t = Instant::now();
        let ok = cx.update_window(win, |_, _, cx| a.update(cx, |e, cx| e.insert_at_point("x", cx))).unwrap();
        cx.run_until_parked();
        v.push(ms(t));
        assert!(ok, "insert was refused");
        assert_eq!(a.read_with(cx, |e, cx| e.version(cx)), v0 + 1, "the insert did not land");
    }
    assert!(b.read_with(cx, |e, _| e.last_follow()).is_some(), "B did not follow");
    let same = cx.update(|cx| a.read(cx).text(cx) == b.read(cx).text(cx));
    assert!(same, "the views differ");
    let t = median(v);
    eprintln!("two views typing {t:.1} ms (median of 200)");
    assert!(t < 16., "typing with two views took {t:.1} ms");
}
