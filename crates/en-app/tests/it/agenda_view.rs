//! Plan 7, Task 12: the Agenda tab.
use en_app::agenda_view::{default_grid, AgendaState, ViewId, WARNING_DAYS};
use en_app::workspace::{Args, Workspace};
use en_editor::MotionEvent;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Date;
use org_index::{build_agenda, AgendaSpec, FileSet, GridLine, Span};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const A: &str = "* TODO Write report\nSCHEDULED: <2026-11-21 Sat 10:00>\n* TODO Pay rent\nDEADLINE: <2026-11-23 Mon>\n* NEXT Call\nSCHEDULED: <2026-11-18 Wed>\n";
const B: &str = "* TODO Other\nSCHEDULED: <2026-11-20 Fri>\n";
const TODAY: Date = Date { year: 2026, month: 11, day: 21 };

fn d(y: i32, m: u8, dd: u8) -> Date {
    Date { year: y, month: m, day: dd }
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
    events: Rc<RefCell<Vec<MotionEvent>>>,
    _sub: gpui_kit::Subscription,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &str)], settings: Option<&str>, init: bool) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t);
    }
    if let Some(s) = settings {
        put(&data.path().join("settings.json"), s);
    }
    if init {
        cx.update(|cx| {
            en_app::init(cx);
            en_app::bind_keys(cx);
        });
    }
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
        w.set_preset(Preset::Emacs, cx);
    });
    let events: Rc<RefCell<Vec<MotionEvent>>> = Default::default();
    let log = events.clone();
    let sub = cx.update(|cx| cx.subscribe(&ws, move |_, ev: &MotionEvent, _| log.borrow_mut().push(ev.clone())));
    Fx { win, ws, _root: root, _data: data, events, _sub: sub }
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, rel: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(rel), window, cx))).unwrap();
        cx.run_until_parked();
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn state(&self, cx: &TestAppContext) -> AgendaState {
        self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).expect("an agenda tab")
    }
    fn view(&self, cx: &TestAppContext) -> String {
        self.state(cx).view.as_string()
    }
    fn titles(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.tab_titles(cx))
    }
    fn agenda_tabs(&self, cx: &TestAppContext) -> usize {
        self.titles(cx).iter().filter(|t| t.as_str() == "*Agenda*").count()
    }
    fn changes(&self) -> Vec<(String, String)> {
        self.events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                MotionEvent::AgendaViewChanged { from, to } => Some((from.clone(), to.clone())),
                _ => None,
            })
            .collect()
    }
}

fn week_spec(start: Date) -> AgendaSpec {
    AgendaSpec { start, span: Span::Week, warning_days: WARNING_DAYS, week_start: 0, plain_stamps: true, grid: Some(default_grid()) }
}

fn rows_of(s: &AgendaState) -> Vec<String> {
    s.days.iter().flat_map(|d| d.rows.iter().map(|r| r.title.clone())).collect()
}

#[gpui_kit::test]
fn c_c_a_opens_week_agenda(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", B)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    assert_eq!(fx.titles(cx).iter().filter(|t| t.as_str() == "*Agenda*").count(), 1);
    let s = fx.state(cx);
    assert_eq!(s.days.len(), 7);
    assert_eq!(s.days[0].date, d(2026, 11, 16));
    assert_eq!(s.days[6].date, d(2026, 11, 22));
    assert_eq!(s.view.as_string(), "agenda:2026-11-21:week");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), None);
    // A second C-c a focuses the one tab.
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    assert_eq!(fx.agenda_tabs(cx), 1);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), None);
}

#[gpui_kit::test]
fn rows_come_from_the_index(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", B)], None, true);
    fx.open(cx, "a.org");
    let loads = org_store::load_count();
    fx.keys(cx, "ctrl-c a");
    fx.keys(cx, "d");
    fx.keys(cx, "w");
    let expected = fx.ws.read_with(cx, |w, _| build_agenda(w.agenda_source(), &FileSet::default(), &week_spec(TODAY), TODAY, (14, 3)));
    let s = fx.state(cx);
    assert_eq!(s.days, expected);
    assert!(!rows_of(&s).is_empty());
    assert_eq!(org_store::load_count(), loads, "the agenda reads the index only");
}

#[gpui_kit::test]
fn span_and_navigation(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let steps = [
        ("d", "agenda:2026-11-21:day", 1),
        ("f", "agenda:2026-11-22:day", 1),
        ("b", "agenda:2026-11-21:day", 1),
        ("b", "agenda:2026-11-20:day", 1),
        (".", "agenda:2026-11-21:day", 1),
        ("w", "agenda:2026-11-21:week", 7),
        ("f", "agenda:2026-11-28:week", 7),
        ("m", "agenda:2026-11-28:month", 30),
        ("f", "agenda:2026-12-01:month", 31),
        (".", "agenda:2026-11-21:month", 30),
    ];
    let mut from = "agenda:2026-11-21:week".to_string();
    for (key, to, n) in steps {
        fx.keys(cx, key);
        assert_eq!(fx.view(cx), to, "after {key}");
        assert_eq!(fx.state(cx).days.len(), n, "after {key}");
        assert_eq!(fx.changes().last(), Some(&(from.clone(), to.to_string())), "after {key}");
        from = to.to_string();
    }
    assert_eq!(fx.changes().len(), steps.len());
}

#[gpui_kit::test]
fn view_change_event(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let seen: Rc<RefCell<Vec<(String, String, String)>>> = Default::default();
    let (log, ws) = (seen.clone(), fx.ws.clone());
    let _sub = cx.update(|cx| {
        cx.subscribe(&fx.ws, move |_, ev: &MotionEvent, cx| {
            if let MotionEvent::AgendaViewChanged { from, to } = ev {
                let shown = ws.read(cx).agenda_state(cx).expect("tab").view.as_string();
                log.borrow_mut().push((from.clone(), to.clone(), shown));
            }
        })
    });
    fx.keys(cx, "d");
    fx.keys(cx, "f");
    assert_eq!(
        *seen.borrow(),
        vec![
            ("agenda:2026-11-21:week".to_string(), "agenda:2026-11-21:day".to_string(), "agenda:2026-11-21:day".to_string()),
            ("agenda:2026-11-21:day".to_string(), "agenda:2026-11-22:day".to_string(), "agenda:2026-11-22:day".to_string()),
        ]
    );
    assert_eq!(ViewId::Todo.as_string(), "todo");
    assert_eq!(ViewId::Match("work".into()).as_string(), "match:work");
}

#[gpui_kit::test]
fn empty_week_message(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* Plain\nno dates\n")], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let s = fx.state(cx);
    assert!(rows_of(&s).is_empty());
    assert_eq!(s.message.as_deref(), Some("Nothing scheduled"));
}

#[gpui_kit::test]
fn agenda_files_setting(cx: &mut TestAppContext) {
    let files = [("a.org", A), ("sub/b.org", B)];
    let fx = build(cx, &files, Some(r#"{"agenda_files": ["sub"]}"#), true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let rows = rows_of(&fx.state(cx));
    assert!(!rows.is_empty() && rows.iter().all(|t| t == "Other"), "{rows:?}");
    let fx = build(cx, &files, Some(r#"{"agenda_exclude": ["sub"]}"#), false);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let rows = rows_of(&fx.state(cx));
    assert!(!rows.is_empty() && !rows.contains(&"Other".to_string()), "{rows:?}");
}

#[gpui_kit::test]
fn refresh_follows_index(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let before = fx.state(cx);
    let report = |s: &AgendaState| s.days.iter().flat_map(|d| d.rows.iter()).find(|r| r.title == "Write report").cloned().expect("row");
    assert_eq!(report(&before).keyword.as_deref(), Some("TODO"));
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c ctrl-t");
    cx.executor().advance_clock(Duration::from_millis(2500)); // autosave saves and the entry is refreshed
    cx.run_until_parked();
    let after = fx.state(cx);
    assert_eq!(report(&after).keyword.as_deref(), Some("DONE"), "the changed row shows its new state");
    for (b, a) in before.days.iter().flat_map(|d| &d.rows).zip(after.days.iter().flat_map(|d| &d.rows)) {
        if b.title != "Write report" {
            assert_eq!(b.key, a.key, "unchanged rows keep their keys");
        }
    }
    assert_eq!(report(&before).key.olpath, report(&after).key.olpath); // a Done row has its own kind in the key
}

fn big() -> String {
    (0..2100).map(|i| format!("* TODO t{i}\nSCHEDULED: <2026-11-21 Sat>\n")).collect()
}

#[gpui_kit::test]
fn large_index_off_thread(cx: &mut TestAppContext) {
    let text = big();
    let fx = build(cx, &[("big.org", &text)], None, true);
    fx.open(cx, "big.org");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.agenda_background_builds()), 0);
    fx.keys(cx, "ctrl-c a");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.agenda_background_builds()), 1);
    let today_rows = |s: &AgendaState| s.days.iter().find(|d| d.date == TODAY).map_or(0, |d| d.rows.len());
    assert_eq!(today_rows(&fx.state(cx)), 2100);
    // A newer request wins over an older one that lands later.
    let old = fx.ws.read_with(cx, |w, cx| w.agenda_generation(cx));
    fx.keys(cx, "d");
    let new = fx.ws.read_with(cx, |w, cx| w.agenda_generation(cx));
    assert!(new > old);
    let landed = fx.ws.update(cx, |w, cx| w.agenda_land(old, Vec::new(), cx));
    assert!(!landed, "a stale answer is dropped");
    let s = fx.state(cx);
    assert_eq!(s.days.len(), 1);
    assert_eq!(s.days[0].rows.len(), 2100);
}

#[gpui_kit::test]
fn rebuild_only_with_tab(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.agenda_builds()), 0, "no tab, no build");
    fx.keys(cx, "ctrl-c a");
    let n = fx.ws.read_with(cx, |w, _| w.agenda_builds());
    assert_eq!(n, 1);
    fx.keys(cx, "q");
    assert_eq!(fx.agenda_tabs(cx), 0);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c ctrl-t");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.agenda_builds()), n, "the closed tab starts no build");
}

#[gpui_kit::test]
fn row_ids_stable(cx: &mut TestAppContext) {
    let text = big();
    let fx = build(cx, &[("big.org", &text)], None, true);
    fx.open(cx, "big.org");
    fx.keys(cx, "ctrl-c a");
    let ids = fx.ws.read_with(cx, |w, cx| w.agenda_drawn_ids(cx));
    assert!(ids.contains(&"agenda-tab".to_string()), "{ids:?}");
    assert!(ids.contains(&"agenda-day:2026-11-21".to_string()), "{ids:?}");
    let rows = ids.iter().filter(|i| i.starts_with("agenda-row:")).count();
    assert!(rows > 0 && rows < 200, "only visible rows are built: {rows}");
    let first = fx.state(cx).selected.expect("selected");
    assert!(ids.contains(&en_app::agenda_view::row_id(&first)), "{ids:?}");
}

#[gpui_kit::test]
fn time_grid_rows(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let s = fx.state(cx);
    let today = s.days.iter().find(|d| d.date == TODAY).unwrap();
    assert!(today.grid.iter().any(|g| matches!(g, GridLine::Hour { at: 1200 })));
    assert!(today.grid.contains(&GridLine::Now { at: (14, 3) }));
    assert!(s.days.iter().filter(|d| d.date != TODAY).all(|d| d.grid.is_empty()), "the grid is for today only");
    // Without a timed row there is no grid.
    let fx = build(cx, &[("a.org", "* TODO x\nSCHEDULED: <2026-11-21 Sat>\n")], None, false);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    assert!(fx.state(cx).days.iter().all(|d| d.grid.is_empty()));
}

#[gpui_kit::test]
fn selection_keys(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", B)], None, true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    let keys: Vec<_> = fx.state(cx).days.iter().flat_map(|d| d.rows.iter().map(|r| r.key.clone())).collect();
    assert!(keys.len() >= 3);
    assert_eq!(fx.state(cx).selected, Some(keys[0].clone()));
    fx.keys(cx, "n");
    assert_eq!(fx.state(cx).selected, Some(keys[1].clone()));
    fx.keys(cx, "n");
    assert_eq!(fx.state(cx).selected, Some(keys[2].clone()));
    fx.keys(cx, "p");
    assert_eq!(fx.state(cx).selected, Some(keys[1].clone()));
    fx.keys(cx, "p p");
    assert_eq!(fx.state(cx).selected, Some(keys[0].clone()), "stops at the first row");
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
    fx.keys(cx, "down");
    assert_eq!(fx.state(cx).selected, Some(keys[1].clone()));
    fx.keys(cx, "up");
    assert_eq!(fx.state(cx).selected, Some(keys[0].clone()));
    fx.keys(cx, "q");
    assert_eq!(fx.agenda_tabs(cx), 0);
}

// Plan 8, Task 9: the view change's motion. Assertions are on state, effect keys and the running count.
const FULL: &str = r#"{"motion": "full"}"#;

impl Fx {
    fn settle(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(1_000));
        cx.run_until_parked();
        for _ in 0..3 {
            cx.update_window(self.win, |_, w, cx| w.simulate_next_frame(cx)).unwrap();
            cx.run_until_parked();
        }
    }
    /// A key with the clock left where it is, so what it started is still running.
    fn press(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn fx_keys(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.agenda_fx_keys(cx))
    }
    fn emit(&self, cx: &mut TestAppContext, from: &str, to: &str) {
        let ev = MotionEvent::AgendaViewChanged { from: from.into(), to: to.into() };
        self.ws.update(cx, |_, cx| cx.emit(ev));
        cx.run_until_parked();
    }
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| en_app::motion::Motion::running(cx))
}

#[gpui_kit::test]
fn agenda_event_unknown_view_ignored(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A)], Some(FULL), true);
    fx.open(cx, "a.org");
    fx.keys(cx, "ctrl-c a");
    fx.settle(cx);
    assert_eq!(running(cx), 0);
    let week = fx.view(cx);
    for (from, to) in [("nope", "zzz"), ("nope", week.as_str()), (week.as_str(), "zzz")] {
        fx.emit(cx, from, to);
        assert!(fx.fx_keys(cx).is_empty(), "{from} -> {to}: {:?}", fx.fx_keys(cx));
        assert_eq!(running(cx), 0, "{from} -> {to}");
    }
    // A real switch: the rows are final at once, then painted in.
    fx.press(cx, "d");
    let expected = fx.ws.read_with(cx, |w, _| {
        build_agenda(w.agenda_source(), &FileSet::default(), &AgendaSpec { span: Span::Day, ..week_spec(TODAY) }, TODAY, (14, 3))
    });
    assert_eq!(fx.state(cx).days, expected);
    let keys = fx.fx_keys(cx);
    for k in ["out", "in:0", "glide"] {
        assert!(keys.iter().any(|x| x == k), "{k}: {keys:?}");
    }
    assert!(running(cx) > 0);
    fx.settle(cx);
    assert_eq!(running(cx), 0);
    assert!(fx.fx_keys(cx).is_empty(), "{:?}", fx.fx_keys(cx));
}

#[gpui_kit::test]
fn agenda_rows_viewport_only(cx: &mut TestAppContext) {
    let text: String = (0..5_000).map(|i| format!("* TODO t{i}\nSCHEDULED: <2026-11-21 Sat>\n")).collect();
    let fx = build(cx, &[("big.org", &text)], Some(FULL), true);
    fx.open(cx, "big.org");
    fx.keys(cx, "ctrl-c a");
    fx.settle(cx);
    fx.press(cx, "d");
    assert_eq!(fx.state(cx).days.iter().map(|d| d.rows.len()).sum::<usize>(), 5_000);
    let rows = fx.fx_keys(cx).iter().filter(|k| k.starts_with("in:")).count();
    let drawn = fx.ws.read_with(cx, |w, cx| w.agenda_drawn_ids(cx)).len();
    assert!(rows > 0 && rows < 200 && rows <= drawn, "effects for drawn rows only: {rows} of {drawn}");
    assert!(running(cx) <= en_app::motion::tokens::MAX_EFFECTS);
}
