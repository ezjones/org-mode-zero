//! The Month view of the agenda: a calendar heat map with a category split, the month's deadlines and its quiet
//! days beside it. `MonthModel` is pure data built once per landed build (never per frame); the elements read it.
use crate::agenda_day::{DeadlineBadge, tag, truncate, white};
use crate::agenda_view::{AgendaView, Look, day_id, row_id};
use crate::agenda_visual::{Tone, badge_text, category_color, deadline_days, tone_color, tone_of};
use crate::workspace::Workspace;
use gpui_kit::component::tag::Tag;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use org_core::Date;
use org_index::{AgendaDay, RowKey};

/// Items named inside a cell.
const TOP: usize = 2;
/// Deadlines listed in the side panel.
const DEADLINE_CAP: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthItem {
    pub id: String,
    pub key: RowKey,
    pub title: String,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthCell {
    pub date: Date,
    /// False for the padding days that complete the first and last week.
    pub in_month: bool,
    /// Rows `build_agenda` returned for the day.
    pub count: usize,
    pub top: Vec<MonthItem>,
    /// A row whose own DEADLINE falls on this day.
    pub has_deadline: bool,
    pub today: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthModel {
    /// Whole weeks, Monday first.
    pub cells: Vec<MonthCell>,
    /// Rows of the month (the sum of the in-month cell counts).
    pub total: usize,
    /// Rows per category, most first; sums to `total`.
    pub categories: Vec<CategoryCount>,
    /// Open deadlines, one per heading, soonest first.
    pub deadlines: Vec<DeadlineBadge>,
    /// In-month days without a row.
    pub quiet: Vec<Date>,
}

fn date_label(d: Date) -> String {
    const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    format!("{} {}", W[d.weekday() as usize % 7], d.day)
}

/// The Month model over the built days (one per day of the month).
pub fn build_model(days: &[AgendaDay], today: Date) -> MonthModel {
    let mut cells = Vec::new();
    if let Some(first) = days.first() {
        let lead = i64::from(first.date.weekday());
        for i in (1..=lead).rev() {
            cells.push(MonthCell {
                date: first.date.add_days(-i),
                in_month: false,
                count: 0,
                top: Vec::new(),
                has_deadline: false,
                today: false,
            });
        }
    }
    for d in days {
        cells.push(MonthCell {
            date: d.date,
            in_month: true,
            count: d.rows.len(),
            top: d
                .rows
                .iter()
                .take(TOP)
                .map(|r| MonthItem {
                    id: row_id(&r.key),
                    key: r.key.clone(),
                    title: r.title.clone(),
                    category: r.category.clone(),
                })
                .collect(),
            has_deadline: d.rows.iter().any(|r| r.lead == "Deadline:"),
            today: d.date == today,
        });
    }
    if let Some(last) = days.last() {
        let tail = 6 - i64::from(last.date.weekday());
        for i in 1..=tail {
            cells.push(MonthCell {
                date: last.date.add_days(i),
                in_month: false,
                count: 0,
                top: Vec::new(),
                has_deadline: false,
                today: false,
            });
        }
    }
    let mut by_cat: std::collections::BTreeMap<String, usize> = Default::default();
    for r in days.iter().flat_map(|d| d.rows.iter()) {
        *by_cat.entry(r.category.clone()).or_default() += 1;
    }
    let mut categories: Vec<CategoryCount> = by_cat
        .into_iter()
        .map(|(name, count)| CategoryCount { name, count })
        .collect();
    categories.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    let mut seen = std::collections::HashSet::new();
    let mut deadlines: Vec<DeadlineBadge> = days
        .iter()
        .flat_map(|d| d.rows.iter())
        .filter(|r| !r.done)
        .filter(|r| seen.insert((r.rel.clone(), r.olpath.clone(), r.offset)))
        .filter_map(|r| {
            let n = deadline_days(r, today)?;
            Some(DeadlineBadge {
                key: r.key.clone(),
                id: row_id(&r.key).replacen("agenda-row:", "agenda-deadline:", 1),
                title: r.title.clone(),
                days: n,
                tone: tone_of(n),
                text: badge_text(n),
                meta: date_label(today.add_days(n)),
            })
        })
        .collect();
    deadlines.sort_by_key(|d| d.days);
    MonthModel {
        total: days.iter().map(|d| d.rows.len()).sum(),
        quiet: days.iter().filter(|d| d.rows.is_empty()).map(|d| d.date).collect(),
        cells,
        categories,
        deadlines,
    }
}

fn panel(p: &crate::theme::Palette, title: &str) -> Div {
    div()
        .px(px(22.))
        .py(px(20.))
        .rounded(px(16.))
        .border_1()
        .border_color(p.card_border)
        .bg(p.card)
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
}

fn item_click(
    view: &Entity<AgendaView>,
    key: RowKey,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |_, _, cx| {
        cx.stop_propagation();
        view.update(cx, |t, cx| t.set_selected(key.clone(), cx));
    }
}

/// Heat colour of a day with `count` rows against the busiest day's `max`; empty days use the card colour.
fn heat_of(p: &crate::theme::Palette, count: usize, max: usize) -> Hsla {
    if count == 0 || max == 0 {
        p.card
    } else {
        en_editor::blend_hsla(p.accent, p.card, 0.05 + 0.4 * count as f32 / max as f32)
    }
}

fn cell_element(
    c: &MonthCell,
    max: usize,
    look: &Look,
    selected: Option<&RowKey>,
    view: &Entity<AgendaView>,
    ws: &WeakEntity<Workspace>,
    drawn: &mut Vec<String>,
) -> AnyElement {
    let p = &look.p;
    // Every cell sits in a bare slot: a day's padding and border would otherwise widen its flex basis past the blank
    // cells' and push the week's days out of their weekday columns.
    let slot = div().flex_1().min_w_0().flex().flex_col();
    let base = div().flex_grow(1.).min_h(px(104.)).rounded(px(12.));
    if !c.in_month {
        return slot.child(base).into_any_element();
    }
    drawn.push(day_id(c.date));
    let heat = heat_of(p, c.count, max);
    let date = c.date;
    let ws = ws.clone();
    let mut right = div().flex().items_center().gap(px(6.));
    if c.has_deadline {
        right = right.child(div().size(px(8.)).flex_none().rounded_full().bg(p.swatches[0]));
    }
    if c.count > 0 {
        right = right.child(
            div()
                .font_family(p.ui_mono_font)
                .text_size(px(11.))
                .text_color(p.muted)
                .child(c.count.to_string()),
        );
    }
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(if c.today { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                .text_color(if c.today { p.accent } else { p.fg })
                .child(c.date.day.to_string()),
        )
        .child(right);
    let cell_id = format!("agenda-cell:{:04}-{:02}-{:02}", c.date.year, c.date.month, c.date.day);
    let mut el = base
        .id(SharedString::from(cell_id.clone()))
        .debug_selector(move || cell_id.clone())
        .p(px(if c.today { 9. } else { 10. }))
        .bg(heat)
        .border(px(if c.today { 2. } else { 1. }))
        .border_color(if c.today { p.accent } else { p.border })
        .cursor_pointer()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(head);
    for it in &c.top {
        drawn.push(it.id.clone());
        el = el.child(
            div()
                .id(SharedString::from(it.id.clone()))
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .rounded_sm()
                .bg(if selected == Some(&it.key) { p.selection } else { heat })
                .on_click(item_click(view, it.key.clone()))
                .child(
                    div()
                        .size(px(6.))
                        .flex_none()
                        .rounded_full()
                        .bg(category_color(p, &it.category)),
                )
                .child(truncate(div()).text_size(px(12.)).text_color(p.fg).child(it.title.clone())),
        );
    }
    if c.count > c.top.len() {
        el = el.child(
            div()
                .text_size(px(11.))
                .text_color(p.muted)
                .child(format!("+ {} more", c.count - c.top.len())),
        );
    }
    slot.child(el.on_click(move |_, _, cx| {
        ws.update(cx, |w, cx| w.agenda_goto_day(date, cx)).ok();
    }))
    .into_any_element()
}

/// The date badge of a deadline row: today yellow, soon tinted orange, overdue red, later muted.
fn date_badge(p: &crate::theme::Palette, label: &str, tone: Tone) -> Tag {
    let col = tone_color(p, tone);
    let (fg, bg, w) = match tone {
        Tone::Today => (p.bg, col, FontWeight::BOLD),
        Tone::Overdue => (white(), col, FontWeight::BOLD),
        Tone::Soon => (col, en_editor::blend_hsla(col, p.bg_alt, 0.2), FontWeight::SEMIBOLD),
        Tone::Later => (p.muted, p.border, FontWeight::MEDIUM),
    };
    tag(fg, bg)
        .w(px(52.))
        .px_0()
        .py(px(5.))
        .justify_center()
        .rounded(px(8.))
        .text_size(px(12.))
        .font_weight(w)
        .child(label.to_string())
}

fn quiet_text(m: &MonthModel) -> String {
    const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const SHOW: usize = 8;
    let mut names: Vec<String> = m.quiet.iter().take(SHOW).map(|d| format!("{} {}", W[d.weekday() as usize % 7], d.day)).collect();
    if m.quiet.len() > SHOW {
        names.push(format!("{} more", m.quiet.len() - SHOW));
    }
    format!("{} {} clear.", names.join(", "), if m.quiet.len() == 1 { "is" } else { "are" })
}

/// The heat map on the left; category split, deadlines and quiet days on the right. Drawn cells are at most 42.
pub(crate) fn month_element(
    m: &MonthModel,
    look: &Look,
    selected: Option<&RowKey>,
    view: &Entity<AgendaView>,
    ws: &WeakEntity<Workspace>,
    scroll: &ScrollHandle,
    drawn: &mut Vec<String>,
    cx: &App,
) -> AnyElement {
    let p = &look.p;
    let max = m.cells.iter().map(|c| c.count).max().unwrap_or(0);
    const W: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let mut grid = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().flex().gap(px(8.)).children(W.iter().map(|w| {
            div().flex_1().min_w_0().px(px(4.)).text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(*w)
        })));
    for week in m.cells.chunks(7) {
        let row: Vec<_> = week
            .iter()
            .map(|c| cell_element(c, max, look, selected, view, ws, drawn))
            .collect();
        grid = grid.child(div().flex().gap(px(8.)).children(row));
    }
    let swatch = |bg: Hsla, border: bool| {
        div().size(px(14.)).flex_none().rounded(px(4.)).bg(bg).when(border, |d| d.border_1().border_color(p.border))
    };
    grid = grid.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(6.))
            .text_size(px(12.))
            .text_color(p.muted)
            .child("Less")
            .children((0..5).map(|i| swatch(heat_of(p, i, 4), i == 0)))
            .child("More")
            .child(
                div()
                    .ml(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().size(px(8.)).rounded_full().bg(p.swatches[0]))
                    .child("Deadline"),
            ),
    );
    // Where the month goes: the stacked split bar, then a two-column legend.
    let total: usize = m.categories.iter().map(|c| c.count).sum();
    let mut cats = panel(p, "Where the month goes");
    if total > 0 {
        // The split grows in from the left, then stays.
        let parts: Vec<(f32, Hsla)> = m.categories.iter().take(12).map(|c| (c.count as f32 / total as f32, category_color(p, &c.name))).collect();
        cats = cats.child(div().h(px(12.)).rounded(px(6.)).overflow_hidden().bg(p.track).child(crate::motion::fx::gauge("agenda-month-split", 1., 0, cx, move |v| {
            div()
                .h_full()
                .w(relative(v))
                .flex()
                .gap(px(2.))
                .children(parts.iter().map(|(share, col)| div().h_full().w(relative(*share)).bg(*col)))
                .into_any_element()
        })));
    }
    // One row per category: its dot and name, its share as a bar, its count.
    let most = m.categories.iter().map(|c| c.count).max().unwrap_or(0).max(1);
    cats = cats.child(div().flex().flex_col().gap(px(10.)).text_size(px(13.)).children(m.categories.iter().take(12).enumerate().map(|(i, c)| {
        let col = category_color(p, &c.name);
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().size(px(8.)).flex_none().rounded_full().bg(col))
            .child(truncate(div()).w(px(84.)).flex_none().child(if c.name.is_empty() { "(none)".to_string() } else { c.name.clone() }))
            .child(div().flex_1().min_w_0().child(crate::agenda_day::bar(("agenda-month-cat", i), c.count as f32 / most as f32, 6., col, p.track, i as u64 * crate::motion::tokens::FILL_STEP, cx)))
            .child(div().w(px(28.)).flex_none().text_right().font_family(p.ui_mono_font).text_size(px(12.)).text_color(p.muted).child(c.count.to_string()))
    })));
    let mut side = div()
        .id("agenda-month-side")
        .w(px(300.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(cats);
    if !m.deadlines.is_empty() {
        let mut c = panel(p, "Deadlines this month");
        for d in m.deadlines.iter().take(DEADLINE_CAP) {
            drawn.push(d.id.clone());
            c = c.child(
                div()
                    .id(SharedString::from(d.id.clone()))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .cursor_pointer()
                    .on_click(item_click(view, d.key.clone()))
                    .child(date_badge(p, &d.meta, d.tone))
                    .child(truncate(div()).flex_1().text_size(px(14.)).child(d.title.clone())),
            );
        }
        if m.deadlines.len() > DEADLINE_CAP {
            c = c.child(div().text_size(px(12.)).text_color(p.muted).child(format!("+ {} more", m.deadlines.len() - DEADLINE_CAP)));
        }
        side = side.child(c);
    }
    if !m.quiet.is_empty() {
        side = side.child(
            panel(p, "Quiet days").child(
                div().text_size(px(13.)).line_height(relative(1.5)).text_color(p.muted).child(quiet_text(m)),
            ),
        );
    }
    div()
        .id("agenda-month")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .px_4()
        .flex()
        .items_start()
        .gap(px(24.))
        .child(grid)
        .child(side)
        .into_any_element()
}
