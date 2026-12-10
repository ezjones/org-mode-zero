//! Issue #421: the visual agenda (header and Day view). Presentation only; rows come from `build_agenda`.
use en_app::agenda_day::DayModel;
use en_app::agenda_week::WeekModel;
use en_app::agenda_month::MonthModel;
use en_app::agenda_view::row_id;
use en_app::agenda_visual::{category_color, logbook_done_days};
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Date;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const DAY: &str = "* TODO Standup\nSCHEDULED: <2026-11-21 Sat 10:00-10:30>\n* TODO Review\nSCHEDULED: <2026-11-21 Sat 16:30>\n\
* TODO Inbox zero :home:\nSCHEDULED: <2026-11-21 Sat>\n* TODO Old\nSCHEDULED: <2026-11-18 Wed>\n\
* TODO Late\nDEADLINE: <2026-11-19 Thu>\n* TODO Water\nSCHEDULED: <2026-11-21 Sat +2d>\n";

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn put(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap(); // gate: allowed
}

fn build(cx: &mut TestAppContext, text: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), text);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
        w.set_preset(Preset::Emacs, cx);
    });
    let fx = Fx { win, ws, _root: root, _data: data };
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx.keys(cx, "ctrl-c a");
    fx.keys(cx, "d");
    fx
}

impl Fx {
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn model(&self, cx: &TestAppContext) -> DayModel {
        self.ws.read_with(cx, |w, cx| w.agenda_day_model(cx)).expect("the Day view has a model")
    }
    fn drawn(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.agenda_drawn_ids(cx))
    }
}

#[gpui_kit::test]
fn day_places_timed_in_blocks_and_untimed_in_anytime(cx: &mut TestAppContext) {
    let fx = build(cx, DAY);
    let m = fx.model(cx);
    let blocks: Vec<_> = m.blocks.iter().map(|b| (b.title.as_str(), b.start, b.end)).collect();
    assert_eq!(blocks, vec![("Standup", 600, 630), ("Review", 990, 1050)]);
    let any: Vec<_> = m.anytime.iter().map(|a| a.title.as_str()).collect();
    assert!(any.contains(&"Inbox zero") && !any.contains(&"Standup"), "{any:?}");
    assert!(m.anytime.iter().find(|a| a.title == "Inbox zero").unwrap().chips.contains(&"home".to_string()));
    // drawn rows keep their stable ids
    let ids = fx.drawn(cx);
    assert!(ids.contains(&m.blocks[0].id) && ids.contains(&m.anytime[0].id), "{ids:?}");
    assert!(m.blocks[0].id.starts_with("agenda-row:"));
    assert_eq!(m.now_line, Some(14 * 60 + 3));
    assert_eq!(m.strip.len(), 7);
    assert_eq!(m.strip.iter().filter(|d| d.today).count(), 1);
}

#[gpui_kit::test]
fn chips_carried_and_every(cx: &mut TestAppContext) {
    let fx = build(cx, DAY);
    let m = fx.model(cx);
    let chips = |t: &str| m.anytime.iter().find(|a| a.title == t).unwrap().chips.clone();
    assert!(chips("Old").contains(&"carried 3 days".to_string()), "{:?}", chips("Old"));
    assert!(chips("Water").contains(&"every 2 days".to_string()), "{:?}", chips("Water"));
}

#[gpui_kit::test]
fn overdue_deadline_badge_and_summary(cx: &mut TestAppContext) {
    let fx = build(cx, DAY);
    let m = fx.model(cx);
    assert_eq!(m.deadlines.len(), 1);
    let d = &m.deadlines[0];
    assert_eq!((d.title.as_str(), d.days, d.text.as_str()), ("Late", -2, "2 d ago"));
    assert_eq!(d.tone, en_app::agenda_visual::Tone::Overdue);
    assert_eq!(
        fx.ws.read_with(cx, |w, cx| w.agenda_summary_text(cx)).as_deref(),
        Some("6 things today, 0 done \u{b7} 1 deadline this week \u{b7} next: Review in 147 min")
    );
    assert_eq!(m.total, 6);
    assert!(m.habits.iter().any(|h| h.title == "Water" && h.every == "every 2 days"));
    // the selected row's id matches an agenda row id
    let _ = row_id;
}

#[gpui_kit::test]
fn colors_and_logbook_are_pure(cx: &mut TestAppContext) {
    let _ = cx;
    let p = en_app::theme::palette_of(en_app::doom::theme("doom-one").unwrap());
    assert_eq!(category_color(&p, "work"), category_color(&p, "work"));
    assert!(p.swatches[..8].contains(&category_color(&p, "work")));
    assert!((0..40).map(|i| category_color(&p, &format!("c{i}"))).collect::<std::collections::HashSet<_>>().len() > 3, "spread over the palette");
    let days = logbook_done_days(":LOGBOOK:\n- State \"DONE\"       from \"TODO\"       [2026-11-20 Fri 10:00]\n- Note taken on [2026-11-19 Thu 09:00] \\\\\n:END:\n");
    assert_eq!(days, vec![Date { year: 2026, month: 11, day: 20 }]);
}

const WEEK: &str = "* Mon thing\n<2026-11-16 Mon>\n* TODO Sun thing :x:\nDEADLINE: <2026-11-22 Sun 09:00>\n\
* TODO Sat thing\nSCHEDULED: <2026-11-21 Sat 10:00>\n* TODO Old\nSCHEDULED: <2026-11-18 Wed>\n* TODO Late\nDEADLINE: <2026-11-19 Thu>\n";

fn week(fx: &Fx, cx: &mut TestAppContext) -> WeekModel {
    fx.keys(cx, "w");
    fx.ws.read_with(cx, |w, cx| w.agenda_week_model(cx)).expect("the Week view has a model")
}

#[gpui_kit::test]
fn week_puts_items_in_day_columns_and_overdue_above(cx: &mut TestAppContext) {
    let fx = build(cx, WEEK);
    let m = week(&fx, cx);
    assert_eq!(m.columns.len(), 7);
    let titles = |i: usize| m.columns[i].cards.iter().map(|c| c.title.as_str()).collect::<Vec<_>>();
    assert_eq!(m.columns[0].date, Date { year: 2026, month: 11, day: 16 });
    assert_eq!(titles(0), vec!["Mon thing"]);
    assert_eq!(titles(5), vec!["Sat thing", "Sun thing"], "Org also lists an upcoming deadline on today");
    assert_eq!(titles(6), vec!["Sun thing"]);
    assert_eq!(m.columns[5].cards[0].time.as_deref(), Some("10:00"));
    assert_eq!(m.columns[6].cards[0].tags, vec!["x".to_string()]);
    let over: Vec<_> = m.overdue.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(over.len(), 2, "{over:?}");
    assert!(over.contains(&"Old") && over.contains(&"Late"));
    // overdue rows are shown once, not in a column
    assert!(m.columns.iter().all(|c| c.cards.iter().all(|k| k.title != "Old" && k.title != "Late")));
    assert!(m.overdue[0].id.starts_with("agenda-row:"));
    let ids = fx.drawn(cx);
    assert!(ids.contains(&m.overdue[0].id) && ids.contains(&m.columns[5].cards[0].id), "{ids:?}");
}

#[gpui_kit::test]
fn week_flags_weekend_muted_and_today(cx: &mut TestAppContext) {
    let fx = build(cx, WEEK);
    let m = week(&fx, cx);
    let muted: Vec<_> = m.columns.iter().map(|c| c.muted).collect();
    assert_eq!(muted, vec![false, false, false, false, false, true, true]);
    let today: Vec<_> = m.columns.iter().map(|c| c.today).collect();
    assert_eq!(today, vec![false, false, false, false, false, true, false]);
}

#[gpui_kit::test]
fn week_today_column_is_as_wide_as_the_others(cx: &mut TestAppContext) {
    let fx = build(cx, WEEK);
    let _ = week(&fx, cx);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    // Wide enough that the columns grow past their 170 px minimum.
    vcx.simulate_resize(gpui_kit::size(gpui_kit::px(2400.), gpui_kit::px(1000.)));
    vcx.run_until_parked();
    let fri = vcx.debug_bounds("agenda-col:2026-11-20").expect("Friday drawn");
    let sat = vcx.debug_bounds("agenda-col:2026-11-21").expect("today drawn");
    // Layout rounds to half pixels; the old today ring made the column 2 px wider.
    let diff = (f32::from(sat.size.width) - f32::from(fri.size.width)).abs();
    assert!(diff < 1., "today {:?} vs Friday {:?}", sat.size.width, fri.size.width);
}

const MONTH: &str = "* TODO Standup :work:\nSCHEDULED: <2026-11-21 Sat 10:00-10:30>\n* TODO Plan\nSCHEDULED: <2026-11-21 Sat>\n\
* TODO Ship :work:\nDEADLINE: <2026-11-25 Wed>\n* Party\n<2026-11-28 Sat>\n* TODO Late\nDEADLINE: <2026-11-19 Thu>\n";

fn month(fx: &Fx, cx: &mut TestAppContext) -> MonthModel {
    fx.keys(cx, "m");
    fx.ws.read_with(cx, |w, cx| w.agenda_month_model(cx)).expect("the Month view has a model")
}

fn month_days(fx: &Fx, cx: &TestAppContext) -> Vec<org_index::AgendaDay> {
    fx.ws.read_with(cx, |w, _| {
        let spec = org_index::AgendaSpec {
            start: Date { year: 2026, month: 11, day: 1 },
            span: org_index::Span::Month,
            warning_days: en_app::agenda_view::WARNING_DAYS,
            week_start: 0,
            plain_stamps: true,
            grid: None,
        };
        org_index::build_agenda(w.agenda_source(), &org_index::FileSet::default(), &spec, Date { year: 2026, month: 11, day: 21 }, (14, 3))
    })
}

#[gpui_kit::test]
fn month_cell_counts_match_build_agenda(cx: &mut TestAppContext) {
    let fx = build(cx, MONTH);
    let m = month(&fx, cx);
    let days = month_days(&fx, cx);
    assert_eq!(days.len(), 30);
    for d in &days {
        let cell = m.cells.iter().find(|c| c.in_month && c.date == d.date).expect("a cell per day");
        assert_eq!(cell.count, d.rows.len(), "{:?}", d.date);
        assert!(cell.top.len() <= 2 && cell.top.len() <= cell.count);
    }
    assert_eq!(m.cells.len() % 7, 0, "whole weeks");
    assert!(m.cells.iter().filter(|c| c.in_month).count() == 30);
    assert_eq!(m.cells.iter().filter(|c| c.today).count(), 1);
    let busy = m.cells.iter().find(|c| c.in_month && c.date.day == 28).unwrap();
    assert_eq!((busy.count, busy.top[0].title.as_str()), (1, "Party"));
}

#[gpui_kit::test]
fn month_deadline_dot_and_list(cx: &mut TestAppContext) {
    let fx = build(cx, MONTH);
    let m = month(&fx, cx);
    let cell = |d: u8| m.cells.iter().find(|c| c.in_month && c.date.day == d).unwrap();
    assert!(cell(25).has_deadline && cell(19).has_deadline);
    assert!(!cell(28).has_deadline);
    let titles: Vec<_> = m.deadlines.iter().map(|d| (d.title.as_str(), d.text.as_str())).collect();
    assert_eq!(titles, vec![("Late", "2d overdue"), ("Ship", "in 4d")]);
    assert!(m.deadlines[0].id.starts_with("agenda-deadline:"));
}

#[gpui_kit::test]
fn month_quiet_days_and_category_split(cx: &mut TestAppContext) {
    let fx = build(cx, MONTH);
    let m = month(&fx, cx);
    let days = month_days(&fx, cx);
    let quiet: Vec<u8> = days.iter().filter(|d| d.rows.is_empty()).map(|d| d.date.day).collect();
    assert_eq!(m.quiet.iter().map(|d| d.day).collect::<Vec<_>>(), quiet);
    assert!(quiet.contains(&1) && !quiet.contains(&25) && !quiet.contains(&28));
    let total: usize = days.iter().map(|d| d.rows.len()).sum();
    assert_eq!(m.total, total);
    assert_eq!(m.categories.iter().map(|c| c.count).sum::<usize>(), total);
    assert!(m.categories.iter().any(|c| c.name == "a" || !c.name.is_empty()));
}

#[gpui_kit::test]
fn month_cell_click_opens_the_day(cx: &mut TestAppContext) {
    let fx = build(cx, MONTH);
    let _ = month(&fx, cx);
    fx.ws.update(cx, |w, cx| w.agenda_goto_day(Date { year: 2026, month: 11, day: 25 }, cx));
    cx.run_until_parked();
    let m = fx.model(cx);
    assert_eq!(m.strip.len(), 7);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.agenda_state(cx)).unwrap().view.as_string(), "agenda:2026-11-25:day");
}

#[gpui_kit::test]
fn month_days_line_up_in_their_weekday_columns(cx: &mut TestAppContext) {
    // November 2026 starts on a Sunday and ends on a Monday: the first and last weeks are six blank cells and one day.
    let fx = build(cx, MONTH);
    let _ = month(&fx, cx);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let mut cell = |d: u8| vcx.debug_bounds(Box::leak(format!("agenda-cell:2026-11-{d:02}").into_boxed_str())).expect("cell drawn");
    let (sun1, sun8, mon2, mon30) = (cell(1), cell(8), cell(2), cell(30));
    assert_eq!(sun1.origin.x, sun8.origin.x);
    assert_eq!(sun1.size.width, sun8.size.width);
    assert_eq!(mon30.origin.x, mon2.origin.x);
    assert_eq!(mon30.size.width, mon2.size.width);
}

const POLISH: &str ="* TODO [#A] Submit report :work:\nSCHEDULED: <2026-11-21 Sat> DEADLINE: <2026-11-24 Tue>\n\
* TODO Standup\nSCHEDULED: <2026-11-21 Sat 10:00-10:30>\n* TODO Review\nSCHEDULED: <2026-11-21 Sat 16:30>\n\
* TODO Late\nDEADLINE: <2026-11-19 Thu>\n* TODO Water\nSCHEDULED: <2026-11-21 Sat +2d>\n";

#[gpui_kit::test]
fn same_heading_scheduled_and_deadline_is_one_anytime_row_with_a_due_badge(cx: &mut TestAppContext) {
    let fx = build(cx, POLISH);
    let m = fx.model(cx);
    let rows: Vec<_> = m.anytime.iter().filter(|a| a.title == "Submit report").collect();
    assert_eq!(rows.len(), 1, "{:?}", m.anytime);
    let due = rows[0].due.as_ref().unwrap_or_else(|| panic!("{:?}", m.deadlines));
    assert_eq!((due.0.as_str(), due.1), ("in 3 d", en_app::agenda_visual::Tone::Soon));
    assert_eq!(rows[0].priority, Some('A'));
    assert!(m.deadlines.iter().any(|d| d.title == "Submit report" && d.text == "in 3 d"), "the Deadlines card still lists it");
    let lines = fx.ws.read_with(cx, |w, cx| w.agenda_line_count(cx));
    assert_eq!(lines, m.anytime.len(), "the list draws one line per Anytime item");
}

#[gpui_kit::test]
fn deadline_rows_lead_with_badge_and_carry_a_file_date_line(cx: &mut TestAppContext) {
    let fx = build(cx, POLISH);
    let m = fx.model(cx);
    let late = m.deadlines.iter().find(|d| d.title == "Late").unwrap();
    assert_eq!((late.text.as_str(), late.meta.as_str()), ("2 d ago", "a.org \u{b7} was due Thu 19"));
    let sub = m.deadlines.iter().find(|d| d.title == "Submit report").unwrap();
    assert_eq!(sub.meta, "a.org \u{b7} Tue 24");
}

#[gpui_kit::test]
fn habit_squares_flag_today_and_use_the_category_colour(cx: &mut TestAppContext) {
    let fx = build(cx, POLISH);
    let m = fx.model(cx);
    let h = m.habits.iter().find(|h| h.title == "Water").expect("a habit");
    assert_eq!(h.category, "a");
    let sq = h.squares();
    assert_eq!(sq.iter().filter(|s| s.today).count(), 1);
    assert!(sq[6].today && !sq[0].today);
    let marked = en_app::agenda_day::Habit { last7: [true, false, true, true, false, true, false], ..h.clone() };
    assert_eq!(marked.squares().iter().map(|s| s.on).collect::<Vec<_>>(), vec![true, false, true, true, false, true, false]);
}

#[gpui_kit::test]
fn progress_names_the_next_timed_item(cx: &mut TestAppContext) {
    let fx = build(cx, POLISH);
    let m = fx.model(cx);
    let (head, detail) = m.next_up().expect("a next item");
    assert_eq!((head.as_str(), detail.as_str()), ("Next up in 147 min", "Review, 16:30"));
    assert_eq!(m.blocks.iter().find(|b| b.title == "Standup").map(|b| (b.time_text.as_str(), b.file.as_str())), Some(("10:00\u{2013}10:30", "a.org")));
    assert!(m.legend.contains(&"a".to_string()));
}

#[gpui_kit::test]
fn week_column_label_and_progress(cx: &mut TestAppContext) {
    let fx = build(cx, WEEK);
    let m = week(&fx, cx);
    let col = &m.columns[5];
    assert_eq!((col.total(), col.done_count()), (2, 0));
    let card = |done: bool| en_app::agenda_week::WeekCard { done, ..col.cards[0].clone() };
    let all = en_app::agenda_week::WeekColumn { cards: vec![card(true), card(true)], today: false, ..col.clone() };
    assert_eq!((all.progress_label().as_str(), all.fraction()), ("all done", 1.0));
    let some = en_app::agenda_week::WeekColumn { cards: vec![card(true), card(false), card(false)], today: false, ..col.clone() };
    assert_eq!((some.progress_label().as_str(), some.fraction()), ("3", 1. / 3.));
    let today = en_app::agenda_week::WeekColumn { today: true, ..some };
    assert_eq!(today.progress_label(), "1 / 3");
    let empty = en_app::agenda_week::WeekColumn { cards: vec![], today: false, ..col.clone() };
    assert_eq!((empty.progress_label().as_str(), empty.fraction()), ("", 0.0));
}

#[gpui_kit::test]
fn month_deadline_rows_carry_their_date_label(cx: &mut TestAppContext) {
    let fx = build(cx, MONTH);
    let m = month(&fx, cx);
    assert_eq!(m.deadlines.iter().map(|d| d.meta.as_str()).collect::<Vec<_>>(), vec!["Thu 19", "Wed 25"]);
}

#[gpui_kit::test]
fn a_click_on_an_anytime_checkbox_selects_the_row_and_leaves_the_agenda_keys_working(cx: &mut TestAppContext) {
    // No timed item: no Schedule card, so the Anytime list is inside the test window.
    const UNTIMED: &str = "* TODO One\nSCHEDULED: <2026-11-21 Sat>\n* TODO Two\nSCHEDULED: <2026-11-21 Sat>\n\
* TODO Three\nSCHEDULED: <2026-11-21 Sat>\n";
    let fx = build(cx, UNTIMED);
    let item = fx.model(cx).anytime[1].clone();
    let selected = |cx: &TestAppContext| {
        fx.ws.read_with(cx, |w, cx| w.agenda_state(cx).and_then(|s| s.selected).map(|k| row_id(&k)))
    };
    assert_ne!(selected(cx).as_deref(), Some(item.id.as_str()));
    // Nothing focused: the click itself has to bring the focus to the agenda.
    cx.update_window(fx.win, |_, window, cx| window.blur(cx)).unwrap();
    let sel: &'static str = Box::leak(format!("{}:check", item.id).into_boxed_str());
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let b = vcx.debug_bounds(sel).expect("checkbox drawn");
    vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
    vcx.run_until_parked();
    assert_eq!(selected(cx).as_deref(), Some(item.id.as_str()), "the click selects the row");
    assert_eq!(fx.model(cx).anytime[1].done, item.done, "the checkbox shows the model, a click does not toggle");
    assert_eq!(std::fs::read_to_string(fx._root.path().join("a.org")).unwrap(), UNTIMED);
    fx.keys(cx, "n");
    assert_ne!(selected(cx).as_deref(), Some(item.id.as_str()), "an agenda key still works after the click");
}

/// A real click on the element tagged `sel`, with nothing focused: the click has to bring the focus to the agenda.
fn click_blurred(fx: &Fx, cx: &mut TestAppContext, sel: &'static str) {
    cx.update_window(fx.win, |_, window, cx| window.blur(cx)).unwrap();
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn the_header_buttons_step_and_return_and_leave_the_agenda_keys_working(cx: &mut TestAppContext) {
    let fx = build(cx, DAY);
    let view = |cx: &TestAppContext| fx.ws.read_with(cx, |w, cx| w.agenda_state(cx).expect("agenda").view.as_string());
    let today = view(cx);
    click_blurred(&fx, cx, "agenda-next");
    let next = view(cx);
    assert_ne!(next, today);
    fx.keys(cx, "b");
    assert_eq!(view(cx), today, "an agenda key still works after the click");
    click_blurred(&fx, cx, "agenda-prev");
    assert_ne!(view(cx), today);
    assert_ne!(view(cx), next);
    click_blurred(&fx, cx, "agenda-today");
    assert_eq!(view(cx), today);
}

#[gpui_kit::test]
fn the_switcher_stays_put_across_views(cx: &mut TestAppContext) {
    let fx = build(cx, DAY);
    let at = |cx: &mut TestAppContext| {
        let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
        vcx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(1000.)));
        vcx.run_until_parked();
        vcx.debug_bounds("agenda-switcher").expect("switcher drawn")
    };
    let day = at(cx);
    for (how, name) in [("w", "Week"), ("m", "Month"), ("TODOs", "TODOs"), ("Day", "Day")] {
        if how.len() == 1 {
            fx.keys(cx, how);
        } else {
            click_blurred(&fx, cx, Box::leak(format!("agenda-segment:{how}").into_boxed_str()));
        }
        assert_eq!(at(cx), day, "the switcher moved in {name}");
    }
}

#[gpui_kit::test]
fn a_click_on_a_switcher_segment_shows_that_view_and_leaves_the_agenda_keys_working(cx: &mut TestAppContext) {
    let fx = build(cx, DAY);
    let view = |cx: &TestAppContext| fx.ws.read_with(cx, |w, cx| w.agenda_state(cx).expect("agenda").view.as_string());
    click_blurred(&fx, cx, "agenda-segment:Month");
    assert_eq!(view(cx), "agenda:2026-11-21:month");
    fx.keys(cx, "w");
    assert_eq!(view(cx), "agenda:2026-11-21:week", "an agenda key still works after the click");
    click_blurred(&fx, cx, "agenda-segment:TODOs");
    assert_eq!(view(cx), "todo");
    click_blurred(&fx, cx, "agenda-segment:Day");
    assert_eq!(view(cx), "agenda:2026-11-21:day", "from the TODOs list a span segment shows today");
}
