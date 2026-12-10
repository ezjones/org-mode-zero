//! Plan 8, Task 6: inline expand/collapse of hidden text. Assertions are on text, rows, the effects
//! the editor asked the hooks for and the running count, never pixels.
use en_app::motion::tokens::{MID, SNAP_ROWS};
use en_app::motion::{Motion, MotionSetting};
use en_app::{fold_motion, reveal_motion};
use en_editor::{EditorTheme, OrgEditor, RevealFxKind, RevealFxReq};
use gpui_kit::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Hsla, InputEvent as _, ScrollDelta, ScrollEvent, TestAppContext,
    WindowBounds, WindowOptions,
};
use org_core::{Defaults, Document, Startup};
use org_view::{Face, InitialFold, RowKind};
use std::time::Duration;

use RevealFxKind::{Enter, Leave};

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

struct Rig {
    win: AnyWindowHandle,
    ed: Entity<OrgEditor>,
}

/// `before_render` runs on the new editor before its first frame, as the workspace's restore does.
fn open_with(cx: &mut TestAppContext, text: &str, s: Startup, setting: MotionSetting, before_render: impl FnOnce(&mut OrgEditor, &mut gpui_kit::Context<OrgEditor>)) -> Rig {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        en_editor::bind_keys(cx);
        Motion::install(cx, setting)
    });
    let doc = Document::parse(text.to_string(), &Defaults::default());
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(600.), px(400.))))),
        ..Default::default()
    };
    let (win, ed) = cx
        .update(|cx| {
            gpui_kit::open_window(opts, cx, |_, cx| {
                cx.new(|cx| {
                    let mut e = OrgEditor::new(doc, None, InitialFold::Startup(s), theme(), cx);
                    e.set_fold_fx(Some(fold_motion::hook()));
                    e.set_reveal_fx(Some(reveal_motion::hook()));
                    before_render(&mut e, cx);
                    e
                })
            })
        })
        .expect("open window");
    cx.run_until_parked();
    let rig = Rig { win: win.into(), ed };
    let fh = rig.ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(rig.win, |_, w, cx| fh.focus(w, cx)).unwrap();
    cx.run_until_parked();
    rig
}

fn open(cx: &mut TestAppContext, text: &str, setting: MotionSetting) -> Rig {
    open_with(cx, text, Startup::ShowAll, setting, |_, _| {})
}

impl Rig {
    fn go(&self, cx: &mut TestAppContext, at: usize) {
        self.ed.update(cx, |e, cx| e.set_point(at, cx));
        cx.run_until_parked();
    }
    fn log(&self, cx: &mut TestAppContext) -> Vec<RevealFxReq> {
        self.ed.read_with(cx, |e, _| e.reveal_fx_log())
    }
    /// `(row, kind)` of the reveal effects, in row order.
    fn effects(&self, cx: &mut TestAppContext) -> Vec<(usize, RevealFxKind)> {
        let mut v: Vec<_> = self.log(cx).iter().map(|r| (r.row, r.kind)).collect();
        v.sort_by_key(|e| e.0);
        v
    }
    /// The text the spans of row `row`'s effect cover, in the drawn row.
    fn eased(&self, cx: &mut TestAppContext, row: usize) -> String {
        let text = self.drawn(cx, row);
        let log = self.log(cx);
        let req = log.iter().find(|r| r.row == row).expect("an effect on the row");
        req.spans.iter().map(|s| &text[s.clone()]).collect()
    }
    /// Drawn text of row `row` (nothing is scrolled).
    fn drawn(&self, cx: &mut TestAppContext, row: usize) -> String {
        self.ed.read_with(cx, |e, _| e.drawn_rows()[row].text.clone())
    }
    fn settle(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(MID + 400));
        for _ in 0..2 {
            cx.update_window(self.win, |_, w, cx| w.simulate_next_frame(cx)).unwrap();
            cx.run_until_parked();
        }
    }
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

const LINK: &str = "[[http://x.org][label]]";
const MARKS: &str = "plain\n*bold* tail\nsee [[http://x.org][label]] end\nand /it/ x\n";

/// A byte strictly inside `needle`.
fn inside(text: &str, needle: &str) -> usize {
    text.find(needle).unwrap() + 2
}

#[gpui_kit::test]
fn caret_enter_reveals_markers(cx: &mut TestAppContext) {
    let r = open(cx, MARKS, MotionSetting::Full);
    for (row, obj, shown, hidden, markers, label) in [
        (1, "*bold*", "*bold* tail", "bold tail", "**", "bold"),
        (2, LINK, "see [[http://x.org][label]] end", "see label end", "[[http://x.org][]]", "label"),
        (3, "/it/", "and /it/ x", "and it x", "//", "it"),
    ] {
        r.go(cx, 0);
        r.settle(cx);
        assert_eq!(r.drawn(cx, row), hidden);
        r.go(cx, inside(MARKS, obj)); // no clock advance: the text is final
        assert_eq!(r.drawn(cx, row), shown);
        assert_eq!(r.effects(cx), vec![(row, Enter)], "{obj}");
        assert_eq!(r.eased(cx, row), markers);
        assert_eq!(running(cx), 1, "one fade for the row's markers");
        let key = r.log(cx)[0].key;
        r.go(cx, inside(MARKS, obj) + 1); // still inside: the same effect, not a new one
        assert_eq!(r.log(cx).iter().map(|q| q.key).collect::<Vec<_>>(), vec![key]);
        r.settle(cx);
        assert_eq!(running(cx), 0);
        r.go(cx, 0);
        assert_eq!(r.drawn(cx, row), hidden, "concealed at once");
        assert_eq!(r.effects(cx), vec![(row, Leave)], "{obj}");
        assert_eq!(r.eased(cx, row), label);
    }
}

#[gpui_kit::test]
fn reveal_only_for_caret_row(cx: &mut TestAppContext) {
    let r = open(cx, MARKS, MotionSetting::Full);
    r.go(cx, inside(MARKS, "*bold*"));
    r.go(cx, inside(MARKS, LINK));
    assert_eq!(r.effects(cx), vec![(1, Leave), (2, Enter)]);
    assert!(running(cx) <= 2, "{}", running(cx));
    r.go(cx, inside(MARKS, "/it/"));
    assert_eq!(r.effects(cx), vec![(2, Leave), (3, Enter)], "row 1's effect is dropped");
    assert!(running(cx) <= 2, "{}", running(cx));
}

#[gpui_kit::test]
fn reveal_keystroke_burst_one_effect(cx: &mut TestAppContext) {
    let text: String = (0..10).map(|i| format!("[[http://x.org/{i}][l{i}]]\n")).collect();
    let text = format!("top\n{text}");
    let r = open(cx, &text, MotionSetting::Full);
    for i in 0..10 {
        r.go(cx, inside(&text, &format!("[[http://x.org/{i}]")));
        assert!(running(cx) <= 2, "move {i}: {}", running(cx));
    }
    assert_eq!(r.effects(cx), vec![(9, Leave), (10, Enter)]);
    r.settle(cx);
    assert_eq!(running(cx), 0, "nothing left behind");
}

#[gpui_kit::test]
fn typing_in_hidden_marker_unaffected(cx: &mut TestAppContext) {
    let text = format!("x\nsee {LINK} end\n");
    let (start, end) = (text.find(LINK).unwrap(), text.find(LINK).unwrap() + LINK.len());
    let mut out = Vec::new();
    for setting in [MotionSetting::Full, MotionSetting::Off] {
        let r = open(cx, &text, setting);
        let mut seen = Vec::new();
        // The object's end (concealed with the caret there), then its start (revealed). No clock advance.
        for (n, at) in [end, start].into_iter().enumerate() {
            r.go(cx, at);
            cx.simulate_input(r.win, "z");
            cx.run_until_parked();
            seen.push(r.ed.read_with(cx, |e, cx| (e.text(cx).as_bytes().to_vec(), e.point(), e.drawn_rows()[1].text.clone())));
            assert_eq!(seen[n].0.len(), text.len() + n + 1, "the character is in at once");
        }
        out.push(seen);
        r.go(cx, 0);
        r.settle(cx);
        r.go(cx, inside(r.ed.read_with(cx, |e, cx| e.text(cx).to_string()).as_str(), LINK));
        assert_eq!(r.effects(cx), vec![(1, Enter)], "the effect is asked for under {setting:?}");
        assert_eq!(running(cx) == 0, setting == MotionSetting::Off, "off counts nothing");
    }
    assert_eq!(out[0], out[1]);
}

#[gpui_kit::test]
fn no_effect_on_scroll(cx: &mut TestAppContext) {
    // File open: the first place of a new tab, with the caret inside a link, and a restore that opens a
    // drawer, both before the first frame.
    let text = format!("{LINK}\nplain\n");
    let r = open_with(cx, &text, Startup::ShowAll, MotionSetting::Full, |e, cx| e.set_point(2, cx));
    assert_eq!(r.drawn(cx, 0), LINK);
    assert!(r.log(cx).is_empty(), "{:?}", r.log(cx));
    assert_eq!(running(cx), 0);
    let drawer = "* H\n:PROPERTIES:\n:A: 1\n:END:\nbody\n";
    let at = drawer.find(":A:").unwrap();
    let r = open_with(cx, drawer, Startup::ShowAll, MotionSetting::Full, |e, cx| e.reveal_point(at, 0.3, cx));
    assert!(r.log(cx).is_empty(), "{:?}", r.log(cx));
    assert_eq!(running(cx), 0);

    // Scrolling over rows full of concealed text.
    let mut text = String::from("top\n");
    for i in 0..80 {
        text.push_str(&format!("row {i} *bold* {LINK}\n"));
    }
    let r = open(cx, &text, MotionSetting::Full);
    let position = point(px(300.), px(200.));
    for dy in [-600., -600., 600.] {
        let ev = ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default() };
        cx.update_window(r.win, |_, w, cx| {
            w.dispatch_event(ev.to_platform_input(), cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(r.log(cx).is_empty(), "{:?}", r.log(cx));
    }
    assert!(r.ed.read_with(cx, |e, _| e.scroll_top_row()) > 0, "the wheel scrolled");
    assert_eq!(running(cx), 0);
    // The control: a caret move does start one.
    let r = open(cx, &text, MotionSetting::Full);
    r.go(cx, inside(&text, "*bold*"));
    assert_eq!(r.effects(cx), vec![(1, Enter)]);
}

#[gpui_kit::test]
fn drawer_and_block_toggle_height(cx: &mut TestAppContext) {
    // `#+begin_` blocks never collapse in this app: closed or unclosed, the caret entering starts nothing.
    for text in ["top\n#+begin_src\n*code*\n#+end_src\n", "top\n#+begin_src\ncode\n"] {
        let r = open(cx, text, MotionSetting::Full);
        r.go(cx, text.find("code").unwrap() + 1);
        assert!(r.log(cx).is_empty(), "{text:?}");
        assert_eq!(running(cx), 0, "{text:?}");
    }
    // An unclosed drawer is plain text.
    let text = "* H\n:LOGBOOK:\nnote\n";
    let r = open(cx, text, MotionSetting::Full);
    let at = text.find("note").unwrap();
    r.ed.update(cx, |e, cx| e.reveal_point(at, 0.3, cx));
    cx.run_until_parked();
    assert!(r.log(cx).is_empty(), "unclosed");
    assert_eq!(running(cx), 0);

    // A concealed drawer the caret is taken into opens at once, with no row effect.
    for n in [2, SNAP_ROWS + 10] {
        let props: String = (0..n).map(|i| format!(":P{i}: v\n")).collect();
        let text = format!("* H\n:PROPERTIES:\n{props}:END:\nbody\n");
        let r = open(cx, &text, MotionSetting::Full);
        let folded = |cx: &mut TestAppContext| r.ed.read_with(cx, |e, _| matches!(e.view().rows()[1].kind, RowKind::FoldedDrawer { .. }));
        assert!(folded(cx));
        let at = text.find(":P0:").unwrap() + 1;
        r.ed.update(cx, |e, cx| e.reveal_point(at, 0.3, cx));
        cx.run_until_parked();
        assert!(!folded(cx), "open at once");
        assert_eq!(running(cx), 0, "{n} properties");
    }
}
