//! Writing stats in the properties panel (#267): the section's rows, the goal rings and the toggle.
use en_app::properties::{selection_row, StatsRing, StatsSection};
use en_app::settings_page::value_text;
use en_app::stats::SelectionStats;
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::path::Path;

const TEXT: &str = "#+STARTUP: showall\n#+WORD_GOAL: 4\nintro words\n* One\n:PROPERTIES:\n:WORD_GOAL: 10\n:END:\n\
                    alpha beta\n** Sub\ngamma\n* Two\ndelta\n";

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    ed: Entity<OrgEditor>,
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
}

/// A workspace with the panel open and `text` open as `a.org`. The settings have no `stats_panel` key.
fn open(cx: &mut TestAppContext, text: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), text).unwrap(); // gate: allowed
    std::fs::write(data.path().join("settings.json"), r#"{"panel_open":true}"#).unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    Fx { win, ws, ed, _root: root, data }
}

impl Fx {
    fn goto(&self, cx: &mut TestAppContext, needle: &str) {
        self.ed.update(cx, |e, cx| e.set_point(e.text(cx).find(needle).expect(needle), cx));
        cx.run_until_parked();
    }

    fn run(&self, cx: &mut TestAppContext, id: &str) {
        cx.update_window(self.win, |_, window, cx| self.ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }

    fn section(&self, cx: &mut TestAppContext) -> Option<StatsSection> {
        self.ws.read_with(cx, |w, cx| w.stats_section(cx))
    }

    fn drawn(&self, cx: &mut TestAppContext, selector: &'static str) -> bool {
        let mut vcx = VisualTestContext::from_window(self.win, cx);
        vcx.run_until_parked();
        vcx.debug_bounds(selector).is_some()
    }
}

#[gpui_kit::test]
fn panel_shows_file_heading_selection(cx: &mut TestAppContext) {
    let fx = open(cx, TEXT);
    let s = fx.section(cx).expect("section");
    assert_eq!(s.file.text, "File: 9 words, 40 characters, 1 min");
    assert_eq!(s.heading.text, "Before the first heading");
    assert_eq!(s.selection, None);
    assert!(fx.drawn(cx, "writing-stats"));

    // The heading row counts the subtree; narrowing leaves the file total alone.
    fx.goto(cx, "alpha");
    assert_eq!(fx.section(cx).unwrap().heading.text, "Heading: 5 words, 21 characters, 1 min");
    fx.ed.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    let s = fx.section(cx).unwrap();
    assert_eq!(s.file.text, "File: 9 words, 40 characters, 1 min");
    assert_eq!(s.heading.text, "Heading: 2 words, 8 characters, 1 min");

    fx.run(cx, "editor::select_all");
    let selection = fx.section(cx).unwrap().selection.expect("selection row");
    assert!(selection.starts_with("Selection: ") && selection.ends_with(" min"), "{selection}");
    assert_eq!(selection_row(SelectionStats::Pending).as_deref(), Some("Selection: \u{2026}"));
    assert_eq!(selection_row(SelectionStats::None), None);

    fx.run(cx, "app::toggle_zen");
    assert_eq!(fx.section(cx), None);
    assert!(!fx.drawn(cx, "writing-stats"));
}

#[gpui_kit::test]
fn goal_ring_text_and_fraction(cx: &mut TestAppContext) {
    let fx = open(cx, TEXT);
    // Past the file goal: complete, the fraction clamped. The preamble has no heading goal.
    let s = fx.section(cx).expect("section");
    assert_eq!(s.file.ring, Some(StatsRing { fraction: 1.0, complete: true, text: "9 words, goal 4 reached".into() }));
    assert_eq!(s.heading.ring, None);
    assert!(fx.drawn(cx, "stats-ring-file"));

    fx.goto(cx, "alpha");
    let s = fx.section(cx).unwrap();
    assert_eq!(s.heading.ring, Some(StatsRing { fraction: 0.5, complete: false, text: "5 words of at least 10".into() }));
    assert!(fx.drawn(cx, "stats-ring-heading"));

    // A goal is not inherited, and an invalid one gives no ring.
    fx.goto(cx, "gamma");
    assert_eq!(fx.section(cx).unwrap().heading.ring, None);
    assert!(!fx.drawn(cx, "stats-ring-heading"));
    fx.ed.update(cx, |e, cx| {
        let from = e.text(cx).find("GOAL: 4").unwrap() + "GOAL: ".len();
        e.set_point(from, cx);
        assert!(e.insert_at_point("x", cx));
    });
    cx.run_until_parked();
    assert_eq!(fx.section(cx).unwrap().file.ring, None);
    assert!(!fx.drawn(cx, "stats-ring-file"));
}

#[gpui_kit::test]
fn toggle_stats_hides_section(cx: &mut TestAppContext) {
    let fx = open(cx, TEXT);
    // On by default, though the settings file has no key for it.
    let on = |fx: &Fx, cx: &mut TestAppContext| fx.ws.read_with(cx, |w, _| value_text(w.settings(), "stats_panel"));
    assert_eq!(on(&fx, cx).as_deref(), Some("On"));
    assert!(fx.section(cx).is_some());
    let saved = || std::fs::read_to_string(fx.data.path().join("settings.json")).unwrap();

    fx.run(cx, "app::toggle_stats");
    assert_eq!(fx.section(cx), None);
    assert!(!fx.drawn(cx, "writing-stats"));
    assert!(fx.drawn(cx, "properties-panel"), "only the stats section hides");
    assert!(saved().contains(r#""stats_panel": false"#), "{}", saved());

    // The Settings page's switch drives the same setting and leaves zen's fade alone.
    cx.update_window(fx.win, |_, window, cx| fx.ws.update(cx, |w, cx| w.set_setting("stats_panel", "true", window, cx)))
        .unwrap()
        .unwrap();
    cx.run_until_parked();
    assert!(fx.section(cx).is_some());
    assert!(!fx.ws.read_with(cx, |w, _| w.settings().fade));
}
