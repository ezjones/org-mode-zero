//! The agenda as a dashboard: gauges (ring, bars, counts) ease to their values and then ask for nothing, the habit
//! squares come from each habit's LOGBOOK, and a schedule block's path leaves out its own heading.
use en_app::agenda_day::{habit_done_days, DayModel};
use en_app::motion::tokens::FILL;
use en_app::motion::Motion;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Date;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const TEXT: &str = "* Part\n** TODO Draft\nSCHEDULED: <2026-11-21 Sat 10:00-11:30>\n** DONE Standup\nSCHEDULED: <2026-11-21 Sat 09:00>\n\
** TODO Walk\nSCHEDULED: <2026-11-21 Sat .+1d>\n:LOGBOOK:\n- State \"DONE\"       from \"TODO\"       [2026-11-20 Fri 13:00]\n\
- State \"DONE\"       from \"TODO\"       [2026-11-19 Thu 13:00]\n- State \"DONE\"       from \"TODO\"       [2026-11-17 Tue 13:00]\n:END:\n\
** TODO Other\n- State \"DONE\"       from \"TODO\"       [2026-11-18 Wed 13:00]\n";

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, motion: &'static str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), TEXT).unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    let win: AnyWindowHandle = win.into();
    cx.update_window(win, |_, window, cx| {
        ws.update(cx, |w, cx| {
            w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
            w.set_preset(Preset::Emacs, cx);
            w.set_setting("motion", motion, window, cx).unwrap();
            w.open_file(Path::new("a.org"), window, cx);
        })
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(3000));
    cx.run_until_parked();
    Fx { win, ws, _root: root, _data: data }
}

impl Fx {
    fn open_day(&self, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.win, "ctrl-c a");
        cx.run_until_parked();
        cx.simulate_keystrokes(self.win, "d");
        cx.run_until_parked();
    }
    fn model(&self, cx: &TestAppContext) -> DayModel {
        self.ws.read_with(cx, |w, cx| w.agenda_day_model(cx)).expect("the Day view has a model")
    }
    fn frames(&self, cx: &mut TestAppContext) {
        for _ in 0..3 {
            cx.update_window(self.win, |_, window, cx| window.simulate_next_frame(cx)).unwrap();
            cx.run_until_parked();
        }
    }
}

#[gpui_kit::test]
fn gauges_ease_in_then_idle(cx: &mut TestAppContext) {
    let fx = build(cx, "full");
    fx.open_day(cx);
    assert!(cx.update(|cx| Motion::running(cx)) > 0, "the ring and the bars are on their way");
    // The state never waits for them: the model is whole in the key's own turn.
    assert_eq!((fx.model(cx).done, fx.model(cx).total), (1, 3));
    cx.executor().advance_clock(Duration::from_millis(FILL + 2500));
    cx.run_until_parked();
    fx.frames(cx);
    assert_eq!(cx.update(|cx| Motion::running(cx)), 0, "every gauge ended and dropped its token");
}

#[gpui_kit::test]
fn gauges_off_and_reduced_start_nothing(cx: &mut TestAppContext) {
    for level in ["off", "reduced"] {
        let fx = build(cx, level);
        fx.open_day(cx);
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        fx.frames(cx);
        assert_eq!(cx.update(|cx| Motion::running(cx)), 0, "{level}");
    }
}

#[gpui_kit::test]
fn habit_squares_come_from_the_logbook(cx: &mut TestAppContext) {
    let fx = build(cx, "off");
    fx.open_day(cx);
    let m = fx.model(cx);
    let walk = m.habits.iter().find(|h| h.title == "Walk").expect("the habit");
    // Mon 16 .. Sat 21 (the viewed day): done Tue, Thu, Fri.
    assert_eq!(walk.last7, [false, false, true, false, true, true, false]);
    assert_eq!(walk.streak(), 2, "Thu and Fri; an undone today does not break the run");
    // A schedule block's path is what is above the heading, not the heading again.
    assert_eq!(m.blocks.iter().find(|b| b.title == "Draft").map(|b| b.path.as_str()), Some("Part"));
}

#[test]
fn habit_days_stop_at_the_next_heading() {
    let at = TEXT.find("** TODO Walk").unwrap();
    let days = habit_done_days(TEXT, at);
    let d = |day| Date { year: 2026, month: 11, day };
    assert_eq!(days, vec![d(20), d(19), d(17)], "the next heading's line is not this habit's");
    assert!(habit_done_days(TEXT, at + 1).is_empty(), "not a heading's start: the file changed");
    assert!(habit_done_days(TEXT, TEXT.len() + 10).is_empty());
}

/// The list's columns and labels are worked out from the rows, never from measured text.
#[test]
fn todo_columns_and_labels_come_from_the_rows() {
    use en_app::agenda_todos::{cols_of, location_of, TodoLine};
    use org_index::{RowKey, TodoRow};
    let row = |rel: &str, keyword: &str, olpath: &[&str], priority: Option<char>| {
        let olpath: Vec<String> = olpath.iter().map(|s| s.to_string()).collect();
        let key = RowKey { rel: rel.into(), olpath: olpath.clone(), nth: 0, date: org_core::Date { year: 2026, month: 12, day: 6 }, kind: 0 };
        TodoRow { key, rel: rel.into(), offset: 0, olpath, category: String::new(), keyword: keyword.into(), priority, title: "t".into(), tags: vec![], scheduled: None, deadline: None }
    };
    let a = row("notes/projects/20250101T120000-field-notes.org", "SELECT", &["SECTIONS", "First draft", "A line"], None);
    let b = row("work.org", "TODO", &["Planning", "Report"], Some('A'));
    // The folders, the extension and a Denote id give way to the name; the row's own heading is the title, not the place.
    assert_eq!(location_of(&a), "field-notes \u{203a} SECTIONS \u{203a} First draft");
    assert_eq!(location_of(&b), "work \u{203a} Planning");
    let line = |row: &TodoRow| TodoLine::Row { group: 0, row: row.clone(), done: false };
    let both = cols_of(&[TodoLine::Header("x".into(), 2), line(&a), line(&b)]);
    let short = cols_of(&[line(&b)]);
    assert!(both.keyword_w > short.keyword_w, "the state column is as wide as the longest keyword shown");
    assert!(both.priority && !both.dates);
    assert_eq!(cols_of(&[]).keyword_w, 0.);
    // Ages stay short, and a light fill gets dark text.
    use en_app::agenda_week::late_label;
    assert_eq!([late_label(5), late_label(40), late_label(334), late_label(913)], ["5 d ago", "5 w ago", "11 mo ago", "2 y ago"]);
    let ink = |c: u32| en_app::agenda_day::ink_on(gpui_kit::rgb(c).into());
    assert!(ink(0xffff00).l < 0.5, "dark text on yellow");
    assert!(ink(0xcc2222).l > 0.5, "white text on red");
}
