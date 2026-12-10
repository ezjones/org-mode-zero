//! The Day view of the agenda: the week strip, the time grid, the "Anytime" list and the right rail.
//! `DayModel` is pure data built once per landed build (never per frame); the elements read it.
use gpui_kit::component::scroll::ScrollableElement as _;
use crate::agenda_view::{AgendaView, Look, row_id};
use crate::agenda_visual::{
    Tone, category_color, category_index, chips, deadline_days, repeat_text,
    tone_color, tone_of,
};
use crate::motion::{fx, tokens};
use crate::theme;
use crate::workspace::Workspace;
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::{Sizable as _, Size, checkbox::Checkbox, plot::shape::{Arc, ArcData}, tag::Tag};
use org_core::Date;
use org_index::{AgendaDay, AgendaRow, AgendaSource, RowKey};

const STRIP_DOTS: usize = 6;
const HOUR_H: f32 = 52.;
const RAIL_W: f32 = 320.;
const GUTTER_W: f32 = 56.;
const RAIL_CAP: usize = 8;
const LEGEND_MAX: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripDay {
    pub date: Date,
    pub total: usize,
    pub done: usize,
    /// One category index per item (at most `STRIP_DOTS`), see `agenda_visual::category_index`.
    pub dots: Vec<usize>,
    pub today: bool,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub id: String,
    pub key: RowKey,
    pub title: String,
    pub category: String,
    /// Minutes since midnight.
    pub start: u32,
    pub end: u32,
    pub lane: usize,
    pub lanes: usize,
    pub done: bool,
    pub keyword: Option<String>,
    pub priority: Option<char>,
    /// "10:00\u{2013}11:30", or the start alone.
    pub time_text: String,
    /// The file's name, and the heading's outline path above it ("Part II \u{203a} Act 1").
    pub file: String,
    pub path: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnytimeItem {
    pub id: String,
    pub title: String,
    pub chips: Vec<String>,
    pub done: bool,
    pub priority: Option<char>,
    pub category: String,
    /// A deadline of the same heading folded into this row: its badge text and tone.
    pub due: Option<(String, Tone)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadlineBadge {
    pub id: String,
    pub key: RowKey,
    pub title: String,
    pub days: i64,
    pub tone: Tone,
    pub text: String,
    /// "file \u{b7} date" (the Day view; empty in the Month list).
    pub meta: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Habit {
    pub id: String,
    pub title: String,
    pub every: String,
    pub category: String,
    /// The last 7 days, oldest first, ending on the viewed day.
    pub last7: [bool; 7],
    /// Where the habit's heading is, so its LOGBOOK can be read (off the UI thread) to fill `last7`.
    pub rel: std::path::PathBuf,
    pub offset: usize,
}

/// One of a habit's seven squares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Square {
    pub on: bool,
    /// The viewed day: drawn outlined.
    pub today: bool,
}

impl Habit {
    pub fn squares(&self) -> [Square; 7] {
        std::array::from_fn(|i| Square { on: self.last7[i], today: i == 6 })
    }

    /// Marks the squares from the days the habit was done on; `day` is the viewed day (the last square).
    pub fn set_history(&mut self, done: &[Date], day: Date) {
        for (i, slot) in self.last7.iter_mut().enumerate() {
            *slot = done.contains(&day.add_days(i as i64 - 6));
        }
    }

    /// Days done in a row up to the viewed day; an undone viewed day does not break the run before it.
    pub fn streak(&self) -> usize {
        let upto = if self.last7[6] { 7 } else { 6 };
        self.last7[..upto].iter().rev().take_while(|d| **d).count()
    }
}

/// The days the heading that starts at `offset` of `text` was marked done on, from its own entry (up to the next
/// heading). Empty when `offset` is not a heading's start: the file changed since the index read it.
pub fn habit_done_days(text: &str, offset: usize) -> Vec<Date> {
    let at_line_start = offset == 0 || text.as_bytes().get(offset - 1) == Some(&b'\n');
    let Some(rest) = text.get(offset..).filter(|r| at_line_start && r.starts_with('*')) else { return Vec::new() };
    let mut end = 0;
    for line in rest.split_inclusive('\n') {
        if end > 0 && line.starts_with('*') && line.trim_start_matches('*').starts_with(' ') {
            break;
        }
        end += line.len();
    }
    crate::agenda_visual::logbook_done_days(&rest[..end])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayModel {
    pub date: Date,
    pub strip: Vec<StripDay>,
    pub blocks: Vec<Block>,
    pub anytime: Vec<AnytimeItem>,
    pub done: usize,
    pub total: usize,
    pub deadlines: Vec<DeadlineBadge>,
    pub habits: Vec<Habit>,
    pub now_line: Option<u32>,
    /// The next undone timed item after now on today: title, minutes away, "HH:MM".
    pub next: Option<(String, u32, String)>,
    /// Categories in the schedule and Anytime, first seen first (at most `LEGEND_MAX`).
    pub legend: Vec<String>,
}

impl DayModel {
    /// The Progress card's two lines: "Next up in 25 min" and "Draft chapter 4, 10:00".
    pub fn next_up(&self) -> Option<(String, String)> {
        let (t, m, at) = self.next.as_ref()?;
        Some((format!("Next up in {m} min"), format!("{t}, {at}")))
    }
}

/// The share done, 0 when there is nothing to do.
pub fn ring_fraction(done: usize, total: usize) -> f32 {
    if total == 0 { 0. } else { (done as f32 / total as f32).clamp(0., 1.) }
}

/// The Schedule's first and last hour line over timed `(start, end)` minute spans: 08:00 to 18:00, wider when an
/// item starts earlier or ends later.
pub fn schedule_hours(spans: &[(u32, u32)]) -> Option<(u32, u32)> {
    let first = (spans.iter().map(|s| s.0).min()? / 60).min(8);
    let last = spans.iter().map(|s| s.1.div_ceil(60)).max()?.clamp(18, 24);
    Some((first, last))
}

/// The rows the Anytime list draws, each with the row of the same heading's deadline folded in: indices of the
/// kept row (the scheduled one) and of the deadline row. Rows with a time are the grid's.
pub fn anytime_rows(rows: &[AgendaRow]) -> Vec<(usize, Option<usize>)> {
    let id = |r: &AgendaRow| (r.rel.clone(), r.olpath.clone(), r.offset);
    let mut out: Vec<(usize, Option<usize>)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for (i, r) in rows.iter().enumerate().filter(|(_, r)| r.time.is_none()) {
        let dl = crate::agenda_visual::is_deadline_row(r);
        match at.get(&id(r)).copied() {
            Some(k) => {
                let (kept, due): &mut (usize, Option<usize>) = &mut out[k];
                if dl && due.is_none() {
                    *due = Some(i);
                } else if !dl && crate::agenda_visual::is_deadline_row(&rows[*kept]) {
                    *due = Some(*kept);
                    *kept = i;
                }
            }
            None => {
                at.insert(id(r), out.len());
                out.push((i, dl.then_some(i)));
            }
        }
    }
    out
}

/// The Day model over the viewed day, the week around it (`strip`) and the index. `history` gives the days a
/// repeating row was marked done on (its LOGBOOK); the index holds none, so callers may pass an empty one.
pub fn build_model(
    day: &AgendaDay,
    strip: &[AgendaDay],
    src: &AgendaSource,
    today: Date,
    now: (u8, u8),
    history: &dyn Fn(&AgendaRow) -> Vec<Date>,
) -> DayModel {
    let mins = |t: (u8, u8)| u32::from(t.0) * 60 + u32::from(t.1);
    let mut blocks: Vec<Block> = day
        .rows
        .iter()
        .filter_map(|r| {
            let start = mins(r.time?);
            let end = r
                .end_time
                .map(mins)
                .filter(|e| *e > start)
                .unwrap_or(start + 60)
                .min(24 * 60);
            Some(Block {
                id: row_id(&r.key),
                key: r.key.clone(),
                title: r.title.clone(),
                category: r.category.clone(),
                start,
                end,
                lane: 0,
                lanes: 1,
                done: r.done,
                keyword: r.keyword.clone(),
                priority: r.priority,
                time_text: match r.end_time.filter(|e| mins(*e) > start) {
                    Some(e) => format!("{}\u{2013}{}", hhmm(r.time?), hhmm(e)),
                    None => hhmm(r.time?),
                },
                file: file_name(r),
                path: path_above(r),
                tags: r.tags.clone(),
            })
        })
        .collect();
    blocks.sort_by_key(|b| (b.start, b.end));
    let spans: Vec<(u32, u32)> = blocks.iter().map(|b| (b.start, b.end)).collect();
    for (b, (lane, lanes)) in blocks.iter_mut().zip(assign_lanes(&spans)) {
        b.lane = lane;
        b.lanes = lanes;
    }
    let anytime: Vec<AnytimeItem> = anytime_rows(&day.rows)
        .into_iter()
        .map(|(i, dl)| {
            let r = &day.rows[i];
            AnytimeItem {
                id: row_id(&r.key),
                title: r.title.clone(),
                chips: chips(src, r),
                done: r.done,
                priority: r.priority,
                category: r.category.clone(),
                due: dl.and_then(|d| deadline_days(&day.rows[d], today)).map(|n| (day_badge_text(n), tone_of(n))),
            }
        })
        .collect();
    let mut deadlines: Vec<DeadlineBadge> = day
        .rows
        .iter()
        .filter(|r| !r.done)
        .filter_map(|r| {
            let days = deadline_days(r, today)?;
            Some(DeadlineBadge {
                key: r.key.clone(),
                id: row_id(&r.key).replacen("agenda-row:", "agenda-deadline:", 1),
                title: r.title.clone(),
                days,
                tone: tone_of(days),
                text: day_badge_text(days),
                meta: format!("{} \u{b7} {}", file_name(r), deadline_meta(r, days, today)),
            })
        })
        .collect();
    deadlines.sort_by_key(|d| d.days);
    let mut seen = std::collections::HashSet::new();
    let habits = day
        .rows
        .iter()
        .filter_map(|r| {
            let every = repeat_text(src, r)?;
            seen.insert((r.rel.clone(), r.olpath.clone(), r.offset))
                .then(|| {
                    let mut h = Habit {
                        id: row_id(&r.key).replacen("agenda-row:", "agenda-habit:", 1),
                        title: r.title.clone(),
                        every,
                        category: r.category.clone(),
                        last7: [false; 7],
                        rel: r.rel.clone(),
                        offset: r.offset,
                    };
                    h.set_history(&history(r), day.date);
                    h
                })
        })
        .collect();
    let strip = strip
        .iter()
        .map(|d| StripDay {
            date: d.date,
            total: d.rows.len(),
            done: d.rows.iter().filter(|r| r.done).count(),
            dots: d
                .rows
                .iter()
                .take(STRIP_DOTS)
                .map(|r| category_index(&r.category))
                .collect(),
            today: d.date == today,
            shown: d.date == day.date,
        })
        .collect();
    let mut legend: Vec<String> = Vec::new();
    for r in day.rows.iter() {
        if legend.len() < LEGEND_MAX && !legend.contains(&r.category) {
            legend.push(r.category.clone());
        }
    }
    DayModel {
        date: day.date,
        strip,
        blocks,
        anytime,
        done: day.rows.iter().filter(|r| r.done).count(),
        total: day.rows.len(),
        deadlines,
        habits,
        now_line: (day.date == today).then(|| mins(now)),
        next: (day.date == today)
            .then(|| {
                day.rows
                    .iter()
                    .filter(|r| !r.done && r.time.is_some_and(|t| mins(t) > mins(now)))
                    .min_by_key(|r| r.time)
                    .and_then(|r| Some((r.title.clone(), mins(r.time?) - mins(now), hhmm(r.time?))))
            })
            .flatten(),
        legend,
    }
}

/// The outline path above a row's heading ("Part II \u{203a} Act 1"): `olpath` without the heading's own title.
fn path_above(r: &AgendaRow) -> String {
    let n = r.olpath.len() - usize::from(r.olpath.last() == Some(&r.title));
    r.olpath[..n].join(" \u{203a} ")
}

fn hhmm(t: (u8, u8)) -> String {
    format!("{:02}:{:02}", t.0, t.1)
}

fn file_name(r: &AgendaRow) -> String {
    r.rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The Deadlines card's badge: "2 d ago", "today", "in 3 d".
pub fn day_badge_text(days: i64) -> String {
    match days {
        d if d < 0 => format!("{} d ago", -d),
        0 => "today".into(),
        d => format!("in {d} d"),
    }
}

/// The muted half of a deadline's second line: "was due Sun 29", the time today, "Fri 4".
fn deadline_meta(r: &AgendaRow, days: i64, today: Date) -> String {
    const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let d = today.add_days(days);
    let when = format!("{} {}", W[d.weekday() as usize % 7], d.day);
    match (days, r.time) {
        (0, Some(t)) => hhmm(t),
        (0, None) => "due today".into(),
        (d, _) if d < 0 => format!("was due {when}"),
        _ => when,
    }
}

impl Workspace {
    /// A click on the week strip: that day's Day view.
    pub fn agenda_goto_day(&mut self, date: Date, cx: &mut Context<Self>) {
        self.agenda_set_view(
            crate::agenda_view::ViewId::Agenda {
                start: date,
                span: org_index::Span::Day,
            },
            cx,
        );
    }
}

pub(crate) fn tint(p: &theme::Palette, c: Hsla, t: f32) -> Hsla {
    en_editor::blend_hsla(c, p.bg, t)
}

fn select_on_click(
    view: &Entity<AgendaView>,
    key: RowKey,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, _, cx| {
        view.update(cx, |t, cx| t.set_selected(key.clone(), cx));
    }
}

/// Seven days: dots in category colours, a progress bar, today ringed in the accent; a click opens that day.
pub(crate) fn strip_element(
    m: &DayModel,
    p: &theme::Palette,
    ws: &WeakEntity<Workspace>,
    cx: &App,
) -> AnyElement {
    let cells = m.strip.iter().enumerate().map(|(i, d)| {
        let ws = ws.clone();
        let date = d.date;
        let frac = if d.total == 0 {
            0.
        } else {
            d.done as f32 / d.total as f32
        };
        const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let wd = d.date.weekday() as usize % 7;
        let weekend = wd >= 5;
        let name = if d.today { format!("{} \u{b7} today", W[wd]) } else { W[wd].to_string() };
        let (name_col, num_col) = if d.today {
            (p.accent, p.accent)
        } else if weekend {
            (p.muted, p.muted)
        } else {
            (p.muted, p.fg)
        };
        div()
            .id(SharedString::from(format!(
                "agenda-strip:{:04}-{:02}-{:02}",
                d.date.year, d.date.month, d.date.day
            )))
            .flex_1()
            .min_w_0()
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .rounded_md()
            .when(d.today, |e| e.border_2().border_color(p.accent))
            .when(!d.today, |e| e.border_1().border_color(p.card_border).p(px(9.)))
            .bg(if d.today {
                en_editor::blend_hsla(p.accent, p.card, 0.06)
            } else if d.shown {
                p.selection
            } else if weekend {
                p.well
            } else {
                p.card
            })
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                ws.update(cx, |w, cx| w.agenda_goto_day(date, cx)).ok();
            })
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_baseline()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(if d.today { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                            .text_color(name_col)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(if d.today { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                            .text_color(num_col)
                            .child(d.date.day.to_string()),
                    ),
            )
            .child(
                div().h(px(8.)).flex().gap_1().children(
                    d.dots
                        .iter()
                        .map(|c| div().size(px(6.)).rounded_full().bg(p.swatches[*c % 8])),
                ),
            )
            .child(bar(("agenda-strip-bar", i), frac, 3., if frac >= 1. { p.swatches[3] } else { p.accent }, p.track, i as u64 * tokens::FILL_STEP, cx))
    });
    div()
        .flex_none()
        .px_4()
        .py_2()
        .flex()
        .gap_2()
        .children(cells)
        .into_any_element()
}

/// A thin progress bar: a track and a fill that eases to `frac` (0..=1) of it (`fx::gauge`).
pub(crate) fn bar(key: impl Into<ElementId>, frac: f32, h: f32, color: Hsla, track: Hsla, delay_ms: u64, cx: &App) -> AnyElement {
    fx::gauge(key, frac.clamp(0., 1.), delay_ms, cx, move |v| {
        div()
            .w_full()
            .h(px(h))
            .flex_none()
            .rounded_full()
            .overflow_hidden()
            .bg(track)
            .child(div().h_full().w(relative(v)).rounded_full().bg(color))
            .into_any_element()
    })
}

/// A ring drawn to `v` (0..=1) of the way round, from the top, with round ends.
fn ring_canvas(v: f32, stroke: f32, color: Hsla, track: Hsla) -> impl IntoElement {
    use std::f32::consts::TAU;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let r = f32::from(bounds.size.width.min(bounds.size.height)) / 2.;
            let arc = Arc::new().inner_radius(r - stroke).outer_radius(r);
            arc.paint(&ArcData::new(&(), 0, 1., 0., TAU), track, &bounds, window);
            if v <= 0.001 {
                return;
            }
            let end = v.min(1.) * TAU;
            arc.paint(&ArcData::new(&(), 1, 1., 0., end), color, &bounds, window);
            let (c, mid) = (bounds.center(), r - stroke / 2.);
            for a in [0., end] {
                let at = point(c.x + px(mid * a.sin() - stroke / 2.), c.y - px(mid * a.cos() + stroke / 2.));
                window.paint_quad(fill(Bounds::new(at, size(px(stroke), px(stroke))), color).corner_radii(px(stroke / 2.)));
            }
        },
    )
    .absolute()
    .size_full()
}

pub(crate) fn white() -> Hsla {
    hsla(0., 0., 1., 1.)
}

/// The text colour for a solid fill: white on a dark or mid fill, near-black on a light one (a yellow keyword stays
/// readable).
pub fn ink_on(fill: Hsla) -> Hsla {
    let c = Rgba::from(fill);
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let lum = 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    if lum > 0.42 {
        hsla(0., 0., 0.1, 1.)
    } else {
        white()
    }
}

/// A TODO keyword as a solid badge in its colour.
pub(crate) fn keyword_badge(p: &theme::Palette, keyword: &str, done: bool, colors: &std::collections::BTreeMap<String, Hsla>) -> Tag {
    let fill = theme::keyword_chip(p, keyword, done, colors).fg;
    badge(keyword.to_string(), ink_on(fill), fill)
}

/// The kit `Tag` in the given colours. Its border takes the fill, so it does not show; the 1 px it adds comes off
/// the paddings callers give.
pub(crate) fn tag(fg: Hsla, bg: Hsla) -> Tag {
    Tag::custom(bg, fg, bg).flex_none()
}

pub(crate) fn badge(text: String, fg: Hsla, bg: Hsla) -> Tag {
    tag(fg, bg)
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .child(text)
}

/// A round chip of the Anytime list.
fn chip(text: String, fg: Hsla, bg: Hsla) -> Tag {
    tag(fg, bg).rounded_full().px(px(9.)).py(px(2.)).text_size(px(12.)).child(text)
}

/// `[#A]` as a coloured badge: A red, B orange, the rest yellow.
pub(crate) fn priority_badge(p: &theme::Palette, c: char) -> Tag {
    let bg = match c {
        'A' => p.swatches[0],
        'B' => p.swatches[1],
        _ => p.swatches[2],
    };
    badge(c.to_string(), ink_on(bg), bg)
}

pub(crate) fn truncate(d: Div) -> Div {
    d.min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis()
}

/// A rounded card with a title row: `title` on the left, `note` (muted, small) or any extra on the right.
fn card_with(p: &theme::Palette, title: &str, right: Option<AnyElement>) -> Div {
    div()
        .px(px(22.))
        .py(px(18.))
        .rounded(px(16.))
        .border_1()
        .border_color(p.card_border)
        .bg(p.card)
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                .children(right),
        )
}

pub(crate) fn note(p: &theme::Palette, text: &str) -> AnyElement {
    div().text_size(px(12.)).text_color(p.muted).child(text.to_string()).into_any_element()
}

fn legend_element(m: &DayModel, p: &theme::Palette) -> AnyElement {
    div()
        .flex()
        .gap(px(14.))
        .text_size(px(12.))
        .text_color(p.muted)
        .children(m.legend.iter().map(|c| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().size(px(8.)).rounded_full().bg(category_color(p, c)))
                .child(c.clone())
        }))
        .into_any_element()
}

/// The Schedule card: title and category legend, hour lines, category-tinted blocks sized by duration, the
/// now-line. The first hour label has room above its line.
pub(crate) fn grid_element(
    m: &DayModel,
    look: &Look,
    selected: Option<&RowKey>,
    view: &Entity<AgendaView>,
    drawn: &mut Vec<String>,
) -> Option<AnyElement> {
    if m.blocks.is_empty() {
        return None;
    }
    let p = &look.p;
    let spans: Vec<(u32, u32)> = m.blocks.iter().map(|b| (b.start, b.end)).collect();
    let (first, last) = schedule_hours(&spans)?;
    let y = |min: u32| (min as f32 - first as f32 * 60.) / 60. * HOUR_H;
    let mut lines = div()
        .relative()
        .mt(px(12.))
        .mb(px(8.))
        .h(px((last - first) as f32 * HOUR_H + 1.));
    for h in first..=last {
        lines = lines.child(
            div()
                .absolute()
                .top(px((h - first) as f32 * HOUR_H))
                .left_0()
                .w_full()
                .h(px(1.))
                .bg(p.border)
                .child(
                    div()
                        .absolute()
                        .top(px(-8.))
                        .left_0()
                        .text_size(px(11.))
                        .font_family(p.ui_mono_font)
                        .text_color(p.muted)
                        .child(format!("{h:02}:00")),
                ),
        );
    }
    let mut inner = div().absolute().left(px(GUTTER_W)).right_0().top_0().bottom_0();
    for b in m.blocks.iter() {
        drawn.push(b.id.clone());
        let c = category_color(p, &b.category);
        let on = selected == Some(&b.key);
        let h = (y(b.end) - y(b.start)).max(22.);
        let tall = h >= 52.;
        let sub = if b.path.is_empty() { b.file.clone() } else { format!("{} \u{203a} {}", b.file, b.path) };
        let mut head = div().flex().items_center().gap(px(8.)).min_w_0().overflow_hidden();
        if b.done {
            head = head.child(div().flex_none().text_color(p.swatches[3]).child("\u{2713}"));
        }
        if let Some(k) = &b.keyword {
            head = head.child(keyword_badge(p, k, b.done, &look.colors));
        }
        if let Some(c) = b.priority {
            head = head.child(priority_badge(p, c));
        }
        let mut title = truncate(div())
            .text_size(px(if tall { 15. } else { 13. }))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if b.done { p.muted } else { p.fg })
            .child(b.title.clone());
        if b.done {
            title = title.line_through();
        }
        head = head.child(title);
        let time = div().flex_none().font_family(p.ui_mono_font).text_size(px(11.)).text_color(p.muted).child(b.time_text.clone());
        let sub_color = if on { p.fg } else { en_editor::blend_hsla(c, p.fg, 0.55) };
        let mut el = div()
            .id(SharedString::from(b.id.clone()))
            .size_full()
            .overflow_hidden()
            .rounded(px(if tall { 10. } else { 8. }))
            .border_l_3()
            .border_color(if b.done { p.border } else { c })
            .px(px(12.))
            .flex()
            .gap(px(4.))
            .bg(if on { p.selection } else { en_editor::blend_hsla(c, p.card, if p.dark { 0.2 } else { 0.11 }) })
            .text_color(p.fg);
        if b.done {
            el = el.opacity(0.75);
        }
        el = if tall {
            el.py(px(6.)).flex_col().child(head).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .text_color(sub_color)
                    .child(time.text_color(sub_color))
                    .child(truncate(div()).child(sub))
                    .children(b.tags.iter().map(|t| {
                        tag(sub_color, p.bg_alt).rounded_full().px(px(7.)).py_0().text_size(px(12.)).child(format!(":{t}:"))
                    })),
            )
        } else {
            el.items_center().gap(px(10.)).child(head).child(time)
        };
        inner = inner.child(
            div()
                .absolute()
                .top(px(y(b.start)))
                .h(px(h))
                .left(relative(b.lane as f32 / b.lanes as f32))
                .w(relative(1. / b.lanes as f32))
                .px(px(4.))
                .child(el.on_click(select_on_click(view, b.key.clone()))),
        );
    }
    if let Some(now) = m.now_line.filter(|n| *n >= first * 60 && *n <= last * 60) {
        inner = inner.child(
            div()
                .id("agenda-now")
                .absolute()
                .top(px(y(now) - 5.))
                .left(px(-10.))
                .right_0()
                .h(px(10.))
                .flex()
                .items_center()
                .child(div().size(px(10.)).rounded_full().bg(p.accent))
                .child(div().flex_1().h(px(2.)).bg(p.accent)),
        );
    }
    // The card grows to the whole span; the page scrolls (see `agenda_view`), the card is never cut.
    let scroll = div().id("agenda-grid").flex_none().child(lines.child(inner));
    Some(
        card_with(p, "Schedule", Some(legend_element(m, p)))
            .flex_none()
            .mx_4()
            .child(scroll)
            .into_any_element(),
    )
}

/// `(lane, lanes)` of each `(start, end)` span, sorted by start: a span takes the first lane whose last span has
/// ended, and `lanes` counts the lanes of its own overlap cluster only, so a block that overlaps nothing is full
/// width (the mockup's Schedule).
pub fn assign_lanes(spans: &[(u32, u32)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 1); spans.len()];
    let (mut ends, mut first, mut reach): (Vec<u32>, usize, u32) = (Vec::new(), 0, 0);
    for (i, &(start, end)) in spans.iter().enumerate() {
        if start >= reach && !ends.is_empty() {
            // a new cluster: the lanes of the one before are final
            out[first..i].iter_mut().for_each(|o| o.1 = ends.len());
            ends.clear();
            first = i;
        }
        let lane = match ends.iter().position(|e| *e <= start) {
            Some(l) => {
                ends[l] = end;
                l
            }
            None => {
                ends.push(end);
                ends.len() - 1
            }
        };
        out[i].0 = lane;
        reach = reach.max(end);
    }
    out[first..].iter_mut().for_each(|o| o.1 = ends.len().max(1));
    out
}

/// The Anytime card's frame: title, the "scheduled, no time" note, then `list`.
pub(crate) fn anytime_card(p: &theme::Palette, list: AnyElement) -> AnyElement {
    card_with(p, "Anytime today", Some(note(p, "scheduled, no time")))
        .flex_1()
        .min_h(px(260.))
        .mx_4()
        .mt_3()
        .child(div().relative().flex_1().min_h_0().overflow_hidden().child(list))
        .into_any_element()
}

/// One line of the "Anytime" list: checkbox, category dot, priority, title, then chips and the due badge at the
/// right. Always `w_full` (see `anytime_line`), so the row cannot shrink to its content.
pub(crate) fn anytime_element(
    row: &AgendaRow,
    item: &AnytimeItem,
    on: bool,
    look: &Look,
    focus: &FocusHandle,
) -> Stateful<Div> {
    let p = &look.p;
    let cat = category_color(p, &row.category);
    let mut el = div()
        .id(SharedString::from(item.id.clone()))
        .w_full()
        .h(px(40.))
        .px_2()
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(10.))
        .when(on, |e| e.bg(p.selection))
        .when(!on && item.chips.iter().any(|c| c.starts_with("carried")), |e| e.bg(en_editor::blend_hsla(p.accent, p.card, 0.06)))
        .child({
            // The kit checkbox keeps a press from moving focus; the old box let the click focus the agenda, so
            // the wrapper does it. No change handler: the click selects the row, the state is the model's.
            let focus = focus.clone();
            let check = item.id.clone();
            div()
                .flex_none()
                .debug_selector(move || format!("{check}:check"))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| focus.focus(window, cx))
                .child(
                    Checkbox::new(SharedString::from(format!("{}:check", item.id)))
                        .checked(row.done)
                        .with_size(Size::Large)
                        .tab_stop(false)
                        .accessibility_label(row.title.clone()),
                )
        })
        .child(div().size(px(8.)).flex_none().rounded_full().bg(cat));
    if let Some(c) = row.priority {
        el = el.child(priority_badge(p, c));
    }
    let mut title = truncate(div())
        .flex_1()
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if row.done { p.muted } else { p.fg })
        .child(row.title.clone());
    if row.done {
        title = title.line_through();
    }
    el = el.child(title);
    for c in &item.chips {
        let (fg, bg, text) = if c.starts_with("carried") {
            (p.swatches[1], tint(p, p.swatches[1], 0.2), c.clone())
        } else if c.starts_with("every") {
            (cat, tint(p, cat, 0.18), format!("\u{21bb} {c}"))
        } else {
            (p.muted, p.bg, format!(":{c}:"))
        };
        el = el.child(chip(text, fg, bg));
    }
    if let Some((text, tone)) = &item.due {
        let col = tone_color(p, *tone);
        el = el.child(chip(format!("due {text}"), col, tint(p, col, 0.2)).font_weight(FontWeight::SEMIBOLD));
    }
    el
}

/// The Anytime row as the list draws it, with or without an effect wrapper around it: the same full-width
/// frame either way, so a finished effect cannot change the row's width.
pub(crate) fn anytime_line(row: Stateful<Div>) -> Div {
    div().w_full().px(px(8.)).child(row)
}

fn rail_card(p: &theme::Palette, title: &str, right: Option<AnyElement>) -> Div {
    card_with(p, title, right).gap(px(12.))
}

/// The ring: the share done, sweeping to its value, with the percentage in the middle.
fn ring_element(m: &DayModel, accent: Hsla, track: Hsla, ink: Hsla, cx: &App) -> AnyElement {
    fx::gauge("agenda-ring-fill", ring_fraction(m.done, m.total), 0, cx, move |v| {
        div()
            .id("agenda-ring")
            .relative()
            .size(px(92.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(ring_canvas(v, 9., accent, track))
            .child(div().text_size(px(21.)).font_weight(FontWeight::BOLD).text_color(ink).child(format!("{}%", (v * 100.).round() as u32)))
            .into_any_element()
    })
}

/// One number of the progress card's bottom row, counting up to `n`: tone-coloured while there is something.
fn stat(key: &'static str, n: usize, label: &'static str, tone: Hsla, ink_soft: Hsla, cx: &App) -> AnyElement {
    let col = if n == 0 { ink_soft } else { tone };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(fx::gauge(key, n as f32, 0, cx, move |v| {
            div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(col).child(format!("{}", v.round() as usize)).into_any_element()
        }))
        .child(div().text_size(px(12.)).text_color(ink_soft).child(label))
        .into_any_element()
}

/// The progress card, the page's one loud surface: the ring, what is done, what comes next, and three counts
/// (overdue, due today, carried over).
fn progress_card(m: &DayModel, p: &theme::Palette, cx: &App) -> AnyElement {
    let (bg, ink) = if p.dark { (en_editor::blend_hsla(p.fg, p.bg, 0.07), p.fg) } else { (p.fg, p.bg) };
    let soft = en_editor::blend_hsla(ink, bg, 0.62);
    let line = en_editor::blend_hsla(ink, bg, 0.14);
    let (head, detail) = m.next_up().unwrap_or_else(|| {
        (
            if m.total > 0 && m.done == m.total { "All done".into() } else { "Nothing timed ahead".into() },
            String::new(),
        )
    });
    let overdue = m.deadlines.iter().filter(|d| d.tone == Tone::Overdue).count();
    let due_today = m.deadlines.iter().filter(|d| d.tone == Tone::Today).count();
    let carried = m.anytime.iter().filter(|a| !a.done && a.chips.iter().any(|c| c.starts_with("carried"))).count();
    div()
        .id("agenda-progress")
        .flex_none()
        .rounded(px(16.))
        .bg(bg)
        .p(px(20.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(18.))
                .child(ring_element(m, p.accent, line, ink, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(soft).child("Today's progress"))
                        .child(truncate(div()).text_size(px(19.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(format!("{} of {} done", m.done, m.total)))
                        .child(truncate(div()).mt(px(6.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(if m.next.is_some() { p.accent } else { soft }).child(head))
                        .children((!detail.is_empty()).then(|| truncate(div()).text_size(px(13.)).text_color(soft).child(detail))),
                ),
        )
        .child(div().h(px(1.)).bg(line))
        .child(
            div()
                .flex()
                .gap(px(12.))
                .child(stat("agenda-stat-overdue", overdue, "overdue", tone_color(p, Tone::Overdue), soft, cx))
                .child(stat("agenda-stat-today", due_today, "due today", tone_color(p, Tone::Today), soft, cx))
                .child(stat("agenda-stat-carried", carried, "carried over", tone_color(p, Tone::Soon), soft, cx)),
        )
        .into_any_element()
}

/// The right rail: the progress card, deadlines as countdown badges, habits (omitted when there are none).
pub(crate) fn rail_element(
    m: &DayModel,
    look: &Look,
    view: &Entity<AgendaView>,
    scroll: &ScrollHandle,
    drawn: &mut Vec<String>,
    cx: &App,
) -> AnyElement {
    let p = &look.p;
    let mut rail = div()
        .id("agenda-rail")
        .w(px(RAIL_W))
        .h_full()
        .pl_1()
        .pr_3()
        .py_2()
        .flex()
        .flex_col()
        .gap(px(16.))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(progress_card(m, p, cx));
    if !m.deadlines.is_empty() {
        let mut c = rail_card(p, "Deadlines", None);
        for d in m.deadlines.iter().take(RAIL_CAP) {
            drawn.push(d.id.clone());
            let col = tone_color(p, d.tone);
            let (fg, bg) = match d.tone {
                Tone::Overdue => (white(), col),
                Tone::Today => (hsla(0., 0., 0.17, 1.), col),
                Tone::Soon => (col, tint(p, col, 0.2)),
                Tone::Later => (p.muted, p.bg),
            };
            let row = div()
                .id(SharedString::from(d.id.clone()))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    tag(fg, bg)
                        .w(px(52.))
                        .px_0()
                        .py(px(5.))
                        .justify_center()
                        .rounded(px(8.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .child(d.text.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(truncate(div()).text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(d.title.clone()))
                        .child(truncate(div()).text_size(px(12.)).text_color(p.muted).child(d.meta.clone())),
                );
            c = c.child(row.cursor_pointer().on_click(select_on_click(view, d.key.clone())));
        }
        if m.deadlines.len() > RAIL_CAP {
            c = c.child(div().text_color(p.muted).child(format!("+{} more", m.deadlines.len() - RAIL_CAP)));
        }
        rail = rail.child(c);
    }
    if !m.habits.is_empty() {
        let mut c = rail_card(p, "Habits", Some(note(p, "last 7 days")));
        for h in m.habits.iter().take(RAIL_CAP) {
            let col = category_color(p, &h.category);
            let squares = h.squares().into_iter().map(|s| {
                let sq = div().size(px(14.)).rounded(px(4.));
                if s.today {
                    // today: outlined, filled when it is done
                    let sq = sq.border_2().border_dashed().border_color(col);
                    if s.on { sq.bg(col) } else { sq }
                } else {
                    sq.bg(if s.on { col } else { p.track })
                }
            });
            let streak = h.streak();
            c = c.child(
                div()
                    .id(SharedString::from(h.id.clone()))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(truncate(div()).flex_1().text_size(px(14.)).child(h.title.clone()))
                    .children((streak > 1).then(|| {
                        div().flex_none().font_family(p.ui_mono_font).text_size(px(11.)).text_color(p.muted).child(format!("{streak}d"))
                    }))
                    .child(div().flex_none().flex().gap_1().children(squares)),
            );
        }
        rail = rail.child(c);
    }
    div().relative().flex_none().child(rail).vertical_scrollbar(scroll).into_any_element()
}
