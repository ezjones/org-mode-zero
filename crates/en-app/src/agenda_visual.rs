//! Shared presentation pieces of the visual agenda (issue #421): category colours, chips, deadline badges, the
//! header (title, summary, prev/Today/next) and the extras a landed build carries. Pure data apart from the
//! elements; nothing here changes what `build_agenda` returns.
use crate::agenda_day::{DayModel, build_model};
use crate::agenda_view::{ViewId, WARNING_DAYS};
use crate::theme::Palette;
use crate::workspace::Workspace;
use gpui_kit::component::{button::Button, Disableable as _, IconName};
use gpui_kit::*;
use org_core::Date;
use org_index::{
    AgendaDay, AgendaRow, AgendaSource, AgendaSpec, FileSet, RowKind, Span, build_agenda,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Overdue,
    Today,
    Soon,
    Later,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub items: usize,
    pub done: usize,
    pub deadlines: usize,
    /// Title and minutes until the next timed item today.
    pub next: Option<(String, u32)>,
}

impl Summary {
    /// The Day header's subline: "7 things today, 3 done · 2 deadlines this week · next: X in 25 min".
    pub fn text(&self) -> String {
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut s = format!(
            "{} today, {} done \u{b7} {} this week",
            plural(self.items, "thing", "things"),
            self.done,
            plural(self.deadlines, "deadline", "deadlines")
        );
        if let Some((t, m)) = &self.next {
            s.push_str(&format!(" \u{b7} next: {t} in {m} min"));
        }
        s
    }
}

/// The ISO 8601 week number of `d`.
fn iso_week(d: Date) -> u32 {
    // The week's Thursday decides the year; `weekday()` counts from Monday.
    let thu = d.add_days(3 - i64::from(d.weekday() % 7));
    let leap = thu.year % 4 == 0 && (thu.year % 100 != 0 || thu.year % 400 == 0);
    let len = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let ordinal: u32 = len[..usize::from(thu.month).saturating_sub(1)].iter().sum::<u32>() + u32::from(thu.day);
    (ordinal - 1) / 7 + 1
}

/// The Day header's eyebrow: "TODAY \u{b7} WEEK 49" on today, "WEEK 49" on another day.
pub fn eyebrow(shown: Date, today: Date) -> String {
    let week = format!("WEEK {}", iso_week(shown));
    if shown == today { format!("TODAY \u{b7} {week}") } else { week }
}

/// What a landed build carries for the visual views; built with the rows (background thread for a big index).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extras {
    pub summary: Summary,
    pub day: Option<DayModel>,
    pub week: Option<crate::agenda_week::WeekModel>,
    pub month: Option<crate::agenda_month::MonthModel>,
}

/// FNV-1a: stable across runs and platforms (std's hashers are not promised to be).
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The swatches a category may take, the mockups' calm hues in their order: blue, violet, green, teal, yellow,
/// magenta. Red and orange are left out: they mean overdue and deadline.
const CATEGORY_SWATCHES: [usize; 6] = [5, 6, 3, 4, 2, 7];

/// A category's swatch index (see `CATEGORY_SWATCHES`); depends on the name only.
pub fn category_index(name: &str) -> usize {
    CATEGORY_SWATCHES[(fnv(name) % CATEGORY_SWATCHES.len() as u64) as usize]
}

pub fn category_color(p: &Palette, name: &str) -> Hsla {
    p.swatches[category_index(name)]
}

/// The tone of a deadline `days` away (negative: past).
pub fn tone_of(days: i64) -> Tone {
    match days {
        d if d < 0 => Tone::Overdue,
        0 => Tone::Today,
        1..=7 => Tone::Soon,
        _ => Tone::Later,
    }
}

/// Overdue red, today yellow, soon orange (palette swatches 0, 2, 1), later muted.
pub fn tone_color(p: &Palette, t: Tone) -> Hsla {
    match t {
        Tone::Overdue => p.swatches[0],
        Tone::Today => p.swatches[2],
        Tone::Soon => p.swatches[1],
        Tone::Later => p.muted,
    }
}

pub fn badge_text(days: i64) -> String {
    match days {
        d if d < 0 => format!("{}d overdue", -d),
        0 => "today".into(),
        d => format!("in {d}d"),
    }
}

/// Org's deadline leads: `Deadline:`, `In  3 d.:`, ` 2 d. ago:`.
pub fn is_deadline_row(r: &AgendaRow) -> bool {
    r.lead == "Deadline:"
        || (r.lead.starts_with("In") && r.lead.ends_with("d.:"))
        || r.lead.ends_with("d. ago:")
}

/// Days from `today` to the deadline a row stands for (negative: past); `None` for any other row.
pub fn deadline_days(r: &AgendaRow, today: Date) -> Option<i64> {
    if !is_deadline_row(r) {
        return None;
    }
    let n = |s: &str| s.trim().parse::<i64>().ok();
    if r.lead == "Deadline:" {
        Some(today.days_between(&r.key.date))
    } else if let Some(rest) = r.lead.strip_prefix("In") {
        n(rest.trim_end_matches("d.:"))
    } else {
        n(r.lead.trim_end_matches("d. ago:")).map(|d| -d)
    }
}

/// `Sched.3x:` carried three days.
pub fn carried_days(lead: &str) -> Option<u32> {
    lead.strip_prefix("Sched.")?
        .strip_suffix("x:")?
        .trim()
        .parse()
        .ok()
}

/// "every N days" for the row's SCHEDULED, else DEADLINE, repeater.
pub fn repeat_text(src: &AgendaSource, r: &AgendaRow) -> Option<String> {
    let f = src.files.get(&r.rel)?;
    let i = f.headings.partition_point(|h| h.offset < r.offset);
    let h = f.headings.get(i).filter(|h| h.offset == r.offset)?;
    let (_, n, unit) = h
        .scheduled
        .as_ref()
        .and_then(|s| s.repeater)
        .or_else(|| h.deadline.as_ref().and_then(|s| s.repeater))?;
    let name = match unit {
        0 => "hour",
        1 => "day",
        2 => "week",
        3 => "month",
        _ => "year",
    };
    Some(if n <= 1 {
        format!("every {name}")
    } else {
        format!("every {n} {name}s")
    })
}

pub fn chips(src: &AgendaSource, r: &AgendaRow) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(n) = carried_days(&r.lead) {
        out.push(format!("carried {n} day{}", if n == 1 { "" } else { "s" }));
    }
    out.extend(repeat_text(src, r));
    out.extend(r.tags.iter().cloned());
    out
}

/// The header summary over the days from today on (a week): items today, done, deadlines in the week, the next timed item.
pub fn summary_of(ahead: &[AgendaDay], today: Date, now: (u8, u8)) -> Summary {
    let rows = ahead
        .iter()
        .find(|d| d.date == today)
        .map(|d| d.rows.as_slice())
        .unwrap_or(&[]);
    let at = |t: (u8, u8)| u32::from(t.0) * 60 + u32::from(t.1);
    let next = rows
        .iter()
        .filter(|r| !r.done && r.time.is_some_and(|t| at(t) > at(now)))
        .min_by_key(|r| r.time)
        .and_then(|r| Some((r.title.clone(), at(r.time?) - at(now))));
    Summary {
        items: rows.len(),
        done: rows
            .iter()
            .filter(|r| r.done || r.kind == RowKind::Done)
            .count(),
        deadlines: ahead
            .iter()
            .flat_map(|d| d.rows.iter())
            .filter(|r| is_deadline_row(r) && !r.done)
            .count(),
        next,
    }
}

/// The days Org's `- State "DONE" ... [date]` lines of a LOGBOOK record (done keyword `DONE`).
pub fn logbook_done_days(text: &str) -> Vec<Date> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim_start().strip_prefix("- State \"DONE\"")?;
            let stamp = &rest[rest.find('[')? + 1..];
            let (y, m, d) = (stamp.get(0..4)?, stamp.get(5..7)?, stamp.get(8..10)?);
            Some(Date {
                year: y.parse().ok()?,
                month: m.parse().ok()?,
                day: d.parse().ok()?,
            })
        })
        .collect()
}

/// Everything the visual views need besides the rows. Pure; `plain` is the plain-timestamps setting.
pub fn build_extras(
    src: &AgendaSource,
    files: &FileSet,
    view: &ViewId,
    days: &[AgendaDay],
    today: Date,
    now: (u8, u8),
    plain: bool,
) -> Extras {
    let spec = |start: Date, span: Span| AgendaSpec {
        start,
        span,
        warning_days: WARNING_DAYS,
        week_start: 0,
        plain_stamps: plain,
        grid: None,
    };
    let ahead = build_agenda(src, files, &spec(today, Span::Days(7)), today, now);
    let summary = summary_of(&ahead, today, now);
    let day = match (view, days.first()) {
        (
            ViewId::Agenda {
                start,
                span: Span::Day,
            },
            Some(d),
        ) => {
            let strip = build_agenda(src, files, &spec(*start, Span::Week), today, now);
            Some(build_model(d, &strip, src, today, now, &|_| Vec::new()))
        }
        _ => None,
    };
    let week = match view {
        ViewId::Agenda {
            span: Span::Week, ..
        } => Some(crate::agenda_week::build_model(days, today)),
        _ => None,
    };
    let month = match view {
        ViewId::Agenda {
            span: Span::Month, ..
        } => Some(crate::agenda_month::build_model(days, today)),
        _ => None,
    };
    Extras {
        summary,
        day,
        week,
        month,
    }
}

/// The header: eyebrow, a large title, the summary line, the view switcher and prev / Today / next (through the
/// agenda's own step and today). Sizes and weights are the mockup's (`docs/superpowers/mockups/visual-agenda`); the
/// controls sit on the title block's bottom edge, as there. `step` false (a list view) greys the step buttons out
/// but keeps their place.
#[allow(clippy::too_many_arguments)]
pub fn header_element(
    eyebrow: Option<String>,
    title: String,
    summary: Option<String>,
    switcher: AnyElement,
    step: bool,
    p: &Palette,
    ws: WeakEntity<Workspace>,
    focus: FocusHandle,
) -> AnyElement {
    // The kit's outline button at the mockup's size. Not a tab stop: Tab is an agenda key.
    let button = |id: &'static str, act: fn(&mut Workspace, &mut Context<Workspace>)| {
        let ws = ws.clone();
        Button::new(id)
            .debug_selector(move || id.to_string())
            .outline()
            .tab_stop(false)
            .h(px(36.))
            .rounded(px(8.))
            .disabled(!step)
            .on_click(move |_, _, cx| {
                ws.update(cx, |w, cx| act(w, cx)).ok();
            })
    };
    let arrow = |id, icon, name: &'static str, act| button(id, act).w(px(36.)).px(px(0.)).icon(icon).accessibility_label(name);
    let today = button("agenda-today", |w, cx| w.agenda_today(cx))
        .px(px(14.))
        .accessibility_label("Today")
        .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child("Today"));
    div()
        .flex_none()
        .px_4()
        .pt_2()
        .pb(px(14.))
        .flex()
        .flex_wrap()
        .items_end()
        .gap_x_3()
        .gap_y_2()
        .child(
            div()
                .flex_1()
                .min_w(px(280.))
                .flex()
                .flex_col()
                .children(eyebrow.map(|e| {
                    div()
                        .id("agenda-eyebrow")
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .child(e)
                }))
                .child(
                    div()
                        .id("agenda-title")
                        .text_size(px(34.))
                        .font_weight(FontWeight(650.))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(title),
                )
                .children(summary.map(|s| {
                    div().id("agenda-summary").text_size(px(14.)).text_color(p.muted).child(s)
                })),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x_3()
                .gap_y_2()
                .child(switcher)
                .child(
                    // The kit button keeps a press from moving focus; the old ones let the click focus the agenda.
                    div()
                        .flex()
                        .gap_1()
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| focus.focus(window, cx))
                        .child(arrow("agenda-prev", IconName::ChevronLeft, "Previous", |w, cx| w.agenda_step(-1, cx)))
                        .child(today)
                        .child(arrow("agenda-next", IconName::ChevronRight, "Next", |w, cx| w.agenda_step(1, cx))),
                ),
        )
        .into_any_element()
}

/// The header's big title for an agenda view; `days` are the shown rows' days.
pub fn header_title(view: &ViewId, days: &[AgendaDay]) -> String {
    const M: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const W: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let month = |d: Date| M[(d.month as usize).saturating_sub(1) % 12];
    match view {
        ViewId::Agenda {
            start,
            span: Span::Day,
        } => format!(
            "{}, {} {}",
            W[start.weekday() as usize % 7],
            start.day,
            month(*start)
        ),
        ViewId::Agenda {
            start,
            span: Span::Month,
        } => month(*start).to_string(),
        ViewId::Agenda { start, .. } => {
            let a = days.first().map_or(*start, |d| d.date);
            let b = a.add_days(6);
            if a.month == b.month {
                format!("{} \u{2013} {} {}", a.day, b.day, month(b))
            } else {
                format!("{} {} \u{2013} {} {}", a.day, month(a), b.day, month(b))
            }
        }
        ViewId::Todo => "All TODOs".into(),
        ViewId::Match(m) => m.clone(),
    }
}

/// The small line over the title, in every view so the header keeps one height: Day "TODAY · WEEK 49", Week
/// "WEEK 49", Month the year (the mockups'), the lists their kind.
pub fn header_eyebrow(view: &ViewId, today: Date) -> String {
    match view {
        ViewId::Agenda { start, span: Span::Day } => eyebrow(*start, today),
        ViewId::Agenda { start, span: Span::Month } => start.year.to_string(),
        ViewId::Agenda { start, .. } => format!("WEEK {}", iso_week(*start)),
        ViewId::Todo => "TODO LIST".into(),
        ViewId::Match(_) => "MATCH".into(),
    }
}
