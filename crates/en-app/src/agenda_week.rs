//! The Week view of the agenda: a board with one column per day and an Overdue strip above it.
//! `WeekModel` is pure data built once per landed build (never per frame); the elements read it.
use crate::agenda_view::{AgendaView, Look, day_id, row_id};
use crate::agenda_day::{badge, keyword_badge, priority_badge, tag, truncate, white};
use crate::agenda_visual::{carried_days, category_color, deadline_days, is_deadline_row};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use org_core::Date;
use org_index::{AgendaDay, AgendaRow, RowKey, RowKind};

/// Cards drawn per column (and in the Overdue strip); a selected card is always drawn. Keeps the board viewport-bound.
const CAP: usize = 20;
/// The Overdue strip: cells per row, and how many are drawn before "+ n more" (the selected one is always drawn).
const OVERDUE_COLS: u16 = 3;
const OVERDUE_CAP: usize = 9;
/// A day column is at least this tall, so an empty week still reads as a board.
const COLUMN_MIN_H: f32 = 220.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekCard {
    pub id: String,
    pub key: RowKey,
    pub title: String,
    pub category: String,
    /// "HH:MM" or "HH:MM-HH:MM".
    pub time: Option<String>,
    pub keyword: Option<String>,
    pub priority: Option<char>,
    pub tags: Vec<String>,
    pub done: bool,
    /// A DEADLINE row (red ring and badge on the card).
    pub deadline: bool,
    /// Days a SCHEDULED row has been carried ("carried 3 days").
    pub carried: Option<u32>,
    /// "2 d ago" for an overdue row.
    pub late: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekColumn {
    pub date: Date,
    pub cards: Vec<WeekCard>,
    pub today: bool,
    /// Saturday and Sunday.
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekModel {
    pub columns: Vec<WeekColumn>,
    /// Rows of `RowKind::Overdue`, shown once above the columns.
    pub overdue: Vec<WeekCard>,
}

impl WeekColumn {
    pub fn total(&self) -> usize {
        self.cards.len()
    }

    pub fn done_count(&self) -> usize {
        self.cards.iter().filter(|c| c.done).count()
    }

    /// Share of the day's cards that are done (0 for an empty day).
    pub fn fraction(&self) -> f32 {
        if self.cards.is_empty() {
            0.
        } else {
            self.done_count() as f32 / self.total() as f32
        }
    }

    /// The column header's right side: "all done", "3 / 7" on today, else the count; empty for an empty day.
    pub fn progress_label(&self) -> String {
        match self.total() {
            0 => String::new(),
            n if self.done_count() == n => "all done".into(),
            n if self.today => format!("{} / {n}", self.done_count()),
            n => n.to_string(),
        }
    }
}

fn hhmm((h, m): (u8, u8)) -> String {
    format!("{h:02}:{m:02}")
}

/// How late, in the largest unit that keeps it short: "5 d ago", "7 w ago", "11 mo ago", "2 y ago".
pub fn late_label(days: u32) -> String {
    match days {
        0..=20 => format!("{days} d ago"),
        21..=62 => format!("{} w ago", days / 7),
        63..=729 => format!("{} mo ago", days / 30),
        _ => format!("{} y ago", days / 365),
    }
}

fn card_of(r: &AgendaRow, today: Date) -> WeekCard {
    let carried = carried_days(&r.lead);
    let late = deadline_days(r, today)
        .filter(|n| *n < 0)
        .map(|n| -n as u32)
        .or(carried)
        // An overdue row listed on its own past day of this week carries no count in its lead.
        .or_else(|| (r.kind == RowKind::Overdue).then(|| r.key.date.days_between(&today)).filter(|n| *n > 0).map(|n| n as u32))
        .map(late_label);
    WeekCard {
        id: row_id(&r.key),
        key: r.key.clone(),
        title: r.title.clone(),
        category: r.category.clone(),
        time: r.time.map(|a| match r.end_time {
            Some(b) => format!("{}-{}", hhmm(a), hhmm(b)),
            None => hhmm(a),
        }),
        keyword: r.keyword.clone(),
        priority: r.priority,
        tags: r.tags.clone(),
        done: r.done,
        deadline: is_deadline_row(r),
        carried,
        late,
    }
}

/// The Week model over the built days (one per column).
pub fn build_model(days: &[AgendaDay], today: Date) -> WeekModel {
    // One entry per heading: Org lists a past-scheduled row on its own day and again on today.
    let mut seen = std::collections::HashSet::new();
    let heading = |r: &AgendaRow| (r.rel.clone(), r.olpath.clone(), r.offset);
    let overdue: Vec<WeekCard> = days
        .iter()
        .flat_map(|d| d.rows.iter())
        .filter(|r| r.kind == RowKind::Overdue)
        .filter(|r| seen.insert(heading(r)))
        .map(|r| card_of(r, today))
        .collect();
    // Rows of a heading in the strip are not repeated in a column.
    let held: std::collections::HashSet<_> = days
        .iter()
        .flat_map(|d| d.rows.iter())
        .filter(|r| r.kind == RowKind::Overdue)
        .map(heading)
        .collect();
    let columns = days
        .iter()
        .map(|d| WeekColumn {
            date: d.date,
            cards: d
                .rows
                .iter()
                .filter(|r| !held.contains(&heading(r)))
                .map(|r| card_of(r, today))
                .collect(),
            today: d.date == today,
            muted: d.date.weekday() >= 5,
        })
        .collect();
    WeekModel { columns, overdue }
}

fn short_day(d: Date) -> String {
    const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    format!("{} {}", W[d.weekday() as usize % 7], d.day)
}

fn card_element(
    c: &WeekCard,
    look: &Look,
    selected: Option<&RowKey>,
    view: &Entity<AgendaView>,
    drawn: &mut Vec<String>,
    today: bool,
) -> AnyElement {
    let p = &look.p;
    drawn.push(c.id.clone());
    let col = category_color(p, &c.category);
    let key = c.key.clone();
    let v = view.clone();
    let mut top = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .min_w_0()
        .child(div().size(px(8.)).flex_none().rounded_full().bg(col));
    if let Some(t) = &c.time {
        top = top.child(
            div()
                .flex_none()
                .font_family(p.ui_mono_font)
                .text_size(px(11.))
                .text_color(p.muted)
                .child(t.clone()),
        );
    }
    if c.deadline {
        top = top.child(badge("Deadline".into(), white(), p.swatches[0]));
    } else if let Some(n) = c.carried {
        top = top.child(
            truncate(div())
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.swatches[1])
                .child(format!("carried {n} day{}", if n == 1 { "" } else { "s" })),
        );
    }
    let mut title = truncate(div())
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if c.done { p.muted } else { p.fg })
        .child(c.title.clone());
    if c.done {
        title = title.line_through();
    }
    let mut el = div()
        .id(SharedString::from(c.id.clone()))
        .px(px(12.))
        .py(px(10.))
        .min_w_0()
        .overflow_hidden()
        .rounded(px(10.))
        .bg(if selected == Some(&c.key) { p.selection } else { p.card })
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(top)
        .child(title);
    if c.deadline {
        el = el.border_1().border_color(p.swatches[0]);
    }
    if c.done {
        el = el.opacity(0.7);
    }
    if today && !c.done {
        el = el.shadow_sm();
    }
    let mut chips = div().flex().gap(px(4.)).min_w_0().overflow_hidden();
    let mut any = false;
    if let Some(k) = &c.keyword {
        chips = chips.child(keyword_badge(p, k, c.done, &look.colors).text_size(px(10.)));
        any = true;
    }
    if let Some(pr) = c.priority {
        chips = chips.child(priority_badge(p, pr).text_size(px(10.)));
        any = true;
    }
    for t in &c.tags {
        chips = chips.child(tag(p.muted, p.bg_alt).rounded_full().px(px(6.)).py_0().text_size(px(10.)).child(format!(":{t}:")));
        any = true;
    }
    if any {
        el = el.child(chips);
    }
    el.on_click(move |_, _, cx| {
        v.update(cx, |t, cx| t.set_selected(key.clone(), cx));
    })
    .into_any_element()
}

/// A card or cell settling into place when it first appears (the view opens, the week changes): a short rise,
/// later for each next one. Full motion only; the rest draw it in place.
fn settle(el: AnyElement, id: &str, nth: usize, cx: &App) -> AnyElement {
    use crate::motion::{fx, tokens, Level, Motion};
    if Motion::level(cx) != Level::Full {
        return el;
    }
    fx::rise_in(el, SharedString::from(format!("settle:{id}")), tokens::ROW_RISE_PX, fx::cascade_delay(nth), cx)
}

/// The first `cap` cards plus the selected one, and how many are left out.
fn capped<'a>(cards: &'a [WeekCard], cap: usize, selected: Option<&RowKey>) -> (Vec<&'a WeekCard>, usize) {
    let shown: Vec<_> = cards
        .iter()
        .enumerate()
        .filter(|(i, c)| *i < cap || selected == Some(&c.key))
        .map(|(_, c)| c)
        .collect();
    let rest = cards.len() - shown.len();
    (shown, rest)
}

/// The board: the Overdue strip, then seven day columns (weekends muted, today ringed); scrolls vertically.
pub(crate) fn week_element(
    m: &WeekModel,
    look: &Look,
    selected: Option<&RowKey>,
    view: &Entity<AgendaView>,
    scroll: &ScrollHandle,
    drawn: &mut Vec<String>,
    cx: &App,
) -> AnyElement {
    let p = &look.p;
    let mut board = div()
        .id("agenda-week")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .px_4()
        .flex()
        .flex_col()
        .gap(px(20.));
    if !m.overdue.is_empty() {
        let (shown, rest) = capped(&m.overdue, OVERDUE_CAP, selected);
        let red = p.swatches[0];
        let head = div()
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).text_color(red).child("Overdue"))
            .child(div().text_size(px(12.)).text_color(p.muted).child(m.overdue.len().to_string()))
            .child(div().flex_1())
            .children((rest > 0).then(|| div().text_size(px(12.)).text_color(p.muted).child(format!("+ {rest} more in Day"))));
        // An even grid: every cell is one column wide, the title gives way and the age sits at the cell's right end.
        let mut grid = div().grid().grid_cols(OVERDUE_COLS).gap(px(8.));
        for (nth, c) in shown.into_iter().enumerate() {
            drawn.push(c.id.clone());
            let key = c.key.clone();
            let v = view.clone();
            let on = selected == Some(&c.key);
            let cell = div()
                .id(SharedString::from(c.id.clone()))
                .min_w_0()
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .bg(if on { p.selection } else { p.card })
                .when(!on, |e| e.hover(|s| s.bg(p.bg)))
                .child(div().size(px(8.)).flex_none().rounded_full().bg(category_color(p, &c.category)))
                .child(truncate(div()).flex_1().text_color(p.fg).child(c.title.clone()))
                .children(c.late.as_ref().map(|t| {
                    div().flex_none().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(red).whitespace_nowrap().child(t.clone())
                }));
            let cell = cell.on_click(move |_, _, cx| {
                v.update(cx, |t, cx| t.set_selected(key.clone(), cx));
            });
            // The wrapper is the grid's item, so it carries the cell's right to shrink.
            grid = grid.child(div().min_w_0().child(settle(cell.into_any_element(), &c.id, nth, cx)));
        }
        board = board.child(
            div()
                .id("agenda-overdue")
                .flex()
                .flex_col()
                .gap(px(10.))
                .px(px(14.))
                .py(px(12.))
                .rounded(px(14.))
                .text_size(px(13.))
                .bg(en_editor::blend_hsla(red, p.bg, 0.1))
                .child(head)
                .child(grid),
        );
    }
    let cols = m.columns.iter().enumerate().map(|(i, d)| {
        let (shown, rest) = capped(&d.cards, CAP, selected);
        drawn.push(day_id(d.date));
        let all_done = d.total() > 0 && d.done_count() == d.total();
        let head_col = if d.today {
            p.accent
        } else if d.muted {
            p.muted
        } else {
            p.fg
        };
        // Today is told by the accent and the ring; the words would crowd the count in a narrow column.
        let label = short_day(d.date);
        let (name, num) = label.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((label.clone(), String::new()));
        let head = div()
            .flex()
            .justify_between()
            .items_baseline()
            .gap(px(8.))
            .px(px(4.))
            .py(px(2.))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(4.))
                    .text_size(px(13.))
                    .font_weight(if d.today { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                    .text_color(head_col)
                    .child(name)
                    .child(div().font_weight(if d.today { FontWeight::BOLD } else { FontWeight::NORMAL }).text_color(if d.today { p.accent } else { p.muted }).child(num)),
            )
            .child(
                truncate(div())
                    .text_size(px(12.))
                    .font_weight(if all_done || d.today { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(if all_done { p.swatches[3] } else if d.today { p.accent } else { p.muted })
                    .child(d.progress_label()),
            );
        let col_id = format!("agenda-col:{:04}-{:02}-{:02}", d.date.year, d.date.month, d.date.day);
        let track = div().mx(px(4.)).mb(px(4.)).child(crate::agenda_day::bar(
            ("agenda-col-bar", i),
            d.fraction(),
            4.,
            if all_done { p.swatches[3] } else { p.accent },
            en_editor::blend_hsla(p.fg, p.bg, 0.1),
            i as u64 * crate::motion::tokens::FILL_STEP,
            cx,
        ));
        div()
            .id(SharedString::from(col_id.clone()))
            .debug_selector(move || col_id.clone())
            .flex_1()
            .min_w(px(128.))
            .min_h(px(COLUMN_MIN_H))
            // Padding plus border is 13 px on every column, so today's ring doesn't widen its column.
            .p(px(if d.today { 11. } else { 12. }))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(14.))
            .when(d.today, |e| e.border_2().border_color(p.accent))
            .when(!d.today, |e| e.border_1().border_color(transparent_black()))
            .bg(if d.today {
                en_editor::blend_hsla(p.accent, p.card, 0.06)
            } else if d.muted {
                p.track
            } else {
                p.well
            })
            .child(head)
            .children((d.total() > 0).then_some(track))
            .children(
                shown
                    .into_iter()
                    .enumerate()
                    .map(|(nth, c)| settle(card_element(c, look, selected, view, drawn, d.today), &c.id, i + nth, cx))
                    .collect::<Vec<_>>(),
            )
            .children((rest > 0).then(|| {
                div().text_size(px(12.)).text_color(p.muted).px(px(4.)).py(px(2.)).child(format!("+ {rest} more"))
            }))
    });
    board
        .child(
            div()
                .id("agenda-week-scroll")
                .overflow_x_scroll()
                .child(
                    div()
                        .flex()
                        .items_stretch()
                        .gap(px(12.))
                        .min_w(px(968.))
                        .children(cols.collect::<Vec<_>>()),
                ),
        )
        .into_any_element()
}
