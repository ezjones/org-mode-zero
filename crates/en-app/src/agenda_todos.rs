//! The TODOs view (#422): the filter state, the model built from the index (on the background executor for a big
//! index), saved views, and the filter column and grouped list that draw it. Filtering itself is `org_index`'s.
use gpui_kit::component::scroll::ScrollableElement as _;
use std::{collections::BTreeSet, rc::Rc};

use gpui_kit::component::{
    Selectable as _, Sizable as _, Size,
    button::Button,
    checkbox::Checkbox,
    tab::{Tab, TabBar},
};
use gpui_kit::*;
use org_core::Date;
use org_index::{facet_counts, group_rows, todo_list, AgendaSource, FacetCounts, FileSet, Filter, GroupBy, RowKey, SavedViewKind, TodoRow, When};
use serde::{Deserialize, Serialize};

use crate::agenda_day::{keyword_badge, priority_badge, tag, truncate};
use crate::agenda_view::{row_id, AgendaView};
use crate::theme;
use crate::workspace::Workspace;

pub const ROW_H: f32 = 30.;
const COLUMN_W: f32 = 232.;
/// Room kept at the right of a scrolling area for its scrollbar.
const BAR_GUTTER: f32 = 10.;
const GROUPS: [(GroupBy, &str); 5] =
    [(GroupBy::Priority, "Priority"), (GroupBy::File, "File"), (GroupBy::State, "State"), (GroupBy::Tag, "Tag"), (GroupBy::None, "None")];
const WHENS: [(When, &str); 5] =
    [(When::Any, "Any"), (When::Overdue, "Overdue"), (When::Today, "Today"), (When::ThisWeek, "This week"), (When::NoDate, "No date")];

/// A saved view kept in `settings.json`: the filter fields by name.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedView {
    pub name: String,
    pub keywords: Vec<String>,
    /// `"A"`, `"B"`, `"C"` or `"none"`.
    pub priorities: Vec<String>,
    /// `"any"`, `"overdue"`, `"today"`, `"this-week"` or `"no-date"`.
    pub when: String,
    pub files: Vec<String>,
    pub all_tags: Vec<String>,
    pub text: String,
    pub show_done: bool,
    /// `"priority"`, `"file"`, `"state"`, `"tag"` or `"none"`.
    pub group: String,
}

fn when_name(w: When) -> &'static str {
    match w {
        When::Any => "any",
        When::Overdue => "overdue",
        When::Today => "today",
        When::ThisWeek => "this-week",
        When::NoDate => "no-date",
    }
}

fn group_name(g: GroupBy) -> &'static str {
    match g {
        GroupBy::Priority => "priority",
        GroupBy::File => "file",
        GroupBy::State => "state",
        GroupBy::Tag => "tag",
        GroupBy::None => "none",
    }
}

/// The filter column's state (the tab's, not the file's): what the TODOs view is narrowed and grouped by.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TodoUi {
    /// State chips on (empty: any).
    pub keywords: Vec<String>,
    /// Priority chips on (`None`: no cookie); empty: any.
    pub priorities: Vec<Option<char>>,
    pub when: When,
    /// Files (relative paths) on; empty: all.
    pub files: Vec<String>,
    /// Tags that must all match.
    pub all_tags: Vec<String>,
    /// The search box: words and Org's `+tag -tag`.
    pub text: String,
    pub show_done: bool,
    pub group: GroupBy,
    /// A built-in saved view in force (a row test on top of the fields).
    pub saved: Option<SavedViewKind>,
    /// The user saved view last applied (display only).
    pub view: Option<String>,
    /// The rows ticked for the bulk bar.
    pub checked: Vec<RowKey>,
}

impl TodoUi {
    pub fn filter(&self, today: Date) -> Filter {
        Filter {
            only_todo: true,
            include_done: self.show_done || !self.keywords.is_empty(),
            keywords: self.keywords.clone(),
            priorities: self.priorities.clone(),
            text: self.text.clone(),
            when: self.when,
            today,
            files: self.files.iter().map(Into::into).collect(),
            all_tags: self.all_tags.clone(),
            ..Filter::default()
        }
    }

    /// Back to the unfiltered view; the grouping and the ticked rows stay.
    pub fn clear(&mut self) {
        *self = TodoUi { group: self.group, checked: std::mem::take(&mut self.checked), ..TodoUi::default() };
    }

    pub fn to_saved(&self, name: &str) -> SavedView {
        SavedView {
            name: name.into(),
            keywords: self.keywords.clone(),
            priorities: self.priorities.iter().map(|p| p.map_or("none".into(), |c| c.to_string())).collect(),
            when: when_name(self.when).into(),
            files: self.files.clone(),
            all_tags: self.all_tags.clone(),
            text: self.text.clone(),
            show_done: self.show_done,
            group: group_name(self.group).into(),
        }
    }

    pub fn apply(&mut self, v: &SavedView) {
        self.clear();
        self.keywords = v.keywords.clone();
        self.priorities = v.priorities.iter().filter_map(|p| if p == "none" { Some(None) } else { p.chars().next().map(Some) }).collect();
        self.when = WHENS.iter().map(|(w, _)| *w).find(|w| when_name(*w) == v.when).unwrap_or_default();
        self.files = v.files.clone();
        self.all_tags = v.all_tags.clone();
        self.text = v.text.clone();
        self.show_done = v.show_done;
        self.group = GROUPS.iter().map(|(g, _)| *g).find(|g| group_name(*g) == v.group).unwrap_or_default();
        self.view = Some(v.name.clone());
    }
}

/// Toggles `x` in `v`.
pub fn toggle<T: PartialEq>(v: &mut Vec<T>, x: T) {
    match v.iter().position(|y| *y == x) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(x),
    }
}

/// What the view shows: the groups (a row with several tags is in each tag's group), the chips' counts, and which
/// keywords the files treat as done.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TodoModel {
    pub groups: Vec<(String, Vec<TodoRow>)>,
    /// Counts over every TODO entry, whatever the filter.
    pub facets: FacetCounts,
    pub done_keywords: BTreeSet<String>,
}

impl TodoModel {
    /// Every row once, in group order.
    pub fn flat(&self) -> Vec<TodoRow> {
        let mut seen = BTreeSet::new();
        self.groups.iter().flat_map(|(_, r)| r.iter()).filter(|r| seen.insert(r.key.clone())).cloned().collect()
    }
}

/// Pure: runs on either thread.
pub fn build_model(src: &AgendaSource, files: &FileSet, ui: &TodoUi, today: Date) -> TodoModel {
    let all = todo_list(src, files, &Filter { only_todo: true, include_done: true, ..Filter::default() });
    let facets = facet_counts(&all);
    let mut rows = todo_list(src, files, &ui.filter(today));
    if let Some(k) = ui.saved {
        rows.retain(|r| k.matches(r));
    }
    let done_keywords = src.files.values().flat_map(|f| f.headings.iter()).filter(|h| h.done).filter_map(|h| h.keyword.clone()).collect();
    TodoModel { groups: group_rows(&rows, ui.group), facets, done_keywords }
}

/// A line of the grouped list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TodoLine {
    Header(String, usize),
    Row { group: usize, row: TodoRow, done: bool },
}

pub fn lines_of(m: &TodoModel, headers: bool) -> Vec<TodoLine> {
    let mut out = Vec::new();
    for (gi, (name, rows)) in m.groups.iter().enumerate() {
        if headers {
            out.push(TodoLine::Header(name.clone(), rows.len()));
        }
        out.extend(rows.iter().map(|r| TodoLine::Row { group: gi, row: r.clone(), done: m.done_keywords.contains(&r.keyword) }));
    }
    out
}

fn month_abbr(m: u8) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].get((m as usize).wrapping_sub(1)).copied().unwrap_or("?")
}

/// The date chip: the nearer of scheduled and deadline, coloured by how urgent it is.
pub fn date_chip(r: &TodoRow, today: Date, p: &theme::Palette) -> Option<(String, Hsla)> {
    let (d, dl) = match (r.scheduled, r.deadline) {
        (Some(s), Some(d)) if d < s => (d, true),
        (Some(s), _) => (s, false),
        (None, Some(d)) => (d, true),
        (None, None) => return None,
    };
    let text = format!("{}{} {}", if dl { "DL " } else { "" }, month_abbr(d.month), d.day);
    let col = if d < today {
        p.org.priority.fg
    } else if d == today {
        p.org.todo.fg
    } else {
        p.muted
    };
    Some((text, col))
}

/// A pill: the kit `Button` in the palette's colours. `on` is a filter's state from the model (`None`: a plain
/// action). Not a tab stop (Tab is an agenda key). The label is a child so its size and the ellipsis apply.
fn chip(id: String, label: String, count: Option<usize>, on: Option<bool>, p: &theme::Palette) -> Button {
    let lit = on == Some(true);
    let mut text = truncate(div()).w_full().flex().items_center().gap_1().text_size(px(12.));
    text = text.font_weight(if lit { FontWeight::MEDIUM } else { FontWeight::NORMAL }).child(truncate(div()).child(label.clone()));
    if let Some(n) = count {
        text = text.child(div().flex_none().text_color(p.muted).child(n.to_string()));
    }
    let mut el = Button::new(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .accessibility_label(label)
        .tab_stop(false)
        .selected(lit)
        .rounded(px(13.))
        .px(px(10.))
        .h(px(26.))
        .max_w(px(208.))
        .cursor_pointer()
        .border_1()
        .border_color(if lit { p.fg } else { p.border })
        .bg(if lit { p.selection } else { p.bg_alt })
        .text_color(if lit { p.fg } else { p.muted })
        .child(text);
    if let Some(on) = on {
        el = el.toggled(on);
    }
    el
}

fn section(title: &str, p: &theme::Palette) -> Div {
    div().pt_3().pb_1().text_size(px(11.)).text_color(p.muted).font_weight(FontWeight::SEMIBOLD).child(title.to_uppercase())
}

/// A click that edits the view's state and rebuilds.
fn edit_on(ws: &WeakEntity<Workspace>, f: impl Fn(&mut TodoUi) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let ws = ws.clone();
    move |_, _, cx| {
        ws.update(cx, |w, cx| w.todo_edit(cx, &f)).ok();
    }
}

impl AgendaView {
    /// The filter column.
    pub(crate) fn todo_column(&self, m: &TodoModel, p: &theme::Palette, user_views: &[SavedView]) -> AnyElement {
        let ui = &self.todo;
        let ws = &self.ws;
        let mut col = div().id("todo-column").w(px(COLUMN_W)).h_full().overflow_y_scroll().track_scroll(&self.scrolls.column).pl_3().pr(px(8. + BAR_GUTTER)).pb_3().flex().flex_col().gap_1().border_r_1().border_color(p.border);
        // The search box: a click asks for the text in the minibuffer.
        let search = ui.text.clone();
        let wsb = ws.clone();
        col = col.child(
            div()
                .id("todo-search")
                .mt_2()
                .px_2()
                .h(px(26.))
                .flex()
                .items_center()
                .rounded_sm()
                .border_1()
                .border_color(p.border)
                .cursor_text()
                .text_color(if search.is_empty() { p.muted } else { p.fg })
                .child(if search.is_empty() { "Search, +tag -tag".to_string() } else { search })
                .on_click(move |_, window, cx| {
                    wsb.update(cx, |w, cx| w.todo_search_prompt(window, cx)).ok();
                }),
        );
        col = col.child(section("Views", p));
        for (k, n) in &m.facets.saved_views {
            let k = *k;
            let on = ui.saved == (k != SavedViewKind::Everything).then_some(k) && ui.view.is_none();
            col = col.child(chip(format!("todo-view:{}", k.label()), k.label().into(), Some(*n), Some(on), p).on_click(edit_on(ws, move |u| {
                u.clear();
                u.saved = (k != SavedViewKind::Everything).then_some(k);
            })));
        }
        for v in user_views {
            let (name, saved) = (v.name.clone(), v.clone());
            col = col.child(chip(format!("todo-view:{name}"), name.clone(), None, Some(ui.view.as_deref() == Some(name.as_str())), p).on_click(edit_on(ws, move |u| u.apply(&saved))));
        }
        let wsv = ws.clone();
        col = col.child(chip("todo-save-view".into(), "Save view...".into(), None, None, p).on_click(move |_, window, cx| {
            wsv.update(cx, |w, cx| w.todo_save_prompt(window, cx)).ok();
        }));
        col = col.child(section("State", p));
        let mut states = div().flex().flex_wrap().gap_1();
        for (k, n) in &m.facets.states {
            let key = k.clone();
            states = states.child(chip(format!("todo-state:{k}"), k.clone(), Some(*n), Some(ui.keywords.contains(k)), p).on_click(edit_on(ws, move |u| toggle(&mut u.keywords, key.clone()))));
        }
        col = col.child(states);
        col = col.child(chip("todo-show-done".into(), "Show DONE".into(), None, Some(ui.show_done), p).on_click(edit_on(ws, |u| u.show_done = !u.show_done)));
        col = col.child(section("Priority", p));
        let mut pris = div().flex().flex_wrap().gap_1();
        for (label, c) in [("A", Some('A')), ("B", Some('B')), ("C", Some('C')), ("none", None)] {
            let n = m.facets.priorities.get(label).copied();
            pris = pris.child(chip(format!("todo-pri:{label}"), label.into(), n, Some(ui.priorities.contains(&c)), p).on_click(edit_on(ws, move |u| toggle(&mut u.priorities, c))));
        }
        col = col.child(pris);
        col = col.child(section("When", p));
        let mut whens = div().flex().flex_wrap().gap_1();
        for (w, label) in WHENS {
            whens = whens.child(chip(format!("todo-when:{label}"), label.into(), None, Some(ui.when == w), p).on_click(edit_on(ws, move |u| u.when = w)));
        }
        col = col.child(whens);
        col = col.child(section("Files", p));
        let mut files = div().flex().flex_wrap().gap_1();
        for (f, n) in &m.facets.files {
            let key = f.clone();
            files = files.child(chip(format!("todo-file:{f}"), f.clone(), Some(*n), Some(ui.files.contains(f)), p).on_click(edit_on(ws, move |u| toggle(&mut u.files, key.clone()))));
        }
        col = col.child(files);
        col = col.child(section("Tags (all must match)", p));
        let mut tags = div().flex().flex_wrap().gap_1();
        for (t, n) in &m.facets.tags {
            let key = t.clone();
            tags = tags.child(chip(format!("todo-tag:{t}"), t.clone(), Some(*n), Some(ui.all_tags.contains(t)), p).on_click(edit_on(ws, move |u| toggle(&mut u.all_tags, key.clone()))));
        }
        div().relative().flex_none().h_full().child(col.child(tags)).vertical_scrollbar(&self.scrolls.column).into_any_element()
    }

    /// The TODOs view: the filter column and the grouped list.
    pub(crate) fn todo_content(&self, m: &Rc<TodoModel>, look: &crate::agenda_view::Look, today: Date, user_views: &[SavedView], view: Entity<AgendaView>) -> AnyElement {
        let p = look.p.clone();
        let column = self.todo_column(m, &p, user_views);
        let lines = self.todo_lines.clone();
        let shown = lines.iter().filter(|l| matches!(l, TodoLine::Row { .. })).count();
        let bar = self.todo_group_bar(&p, shown);
        let body = if lines.is_empty() {
            div().px_4().py_3().text_color(p.muted).child(self.state.message.clone().unwrap_or_default()).into_any_element()
        } else {
            let (drawn, range_out) = (self.drawn.clone(), self.shown.clone());
            let (selected, checked) = (self.state.selected.clone(), self.todo.checked.clone());
            let ws = self.ws.clone();
            let by_tag = self.todo.group == GroupBy::Tag;
            let look = look.clone();
            let cols = cols_of(&lines);
            uniform_list("todo-lines", lines.len(), move |range, _, _| {
                let measuring = range == (0..1) && lines.len() > 1;
                if !measuring {
                    *range_out.borrow_mut() = range.clone();
                }
                range
                    .filter_map(|ix| {
                        let line = lines.get(ix)?;
                        Some(match line {
                            TodoLine::Header(name, n) => {
                                let id = format!("todo-group-head:{name}");
                                drawn.borrow_mut().push(id.clone());
                                div()
                                    .id(SharedString::from(id))
                                    .h(px(ROW_H))
                                    .pl_3().pr(px(12. + BAR_GUTTER))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(look.p.muted)
                                    .child(name.clone())
                                    .child(div().font_weight(FontWeight::NORMAL).child(n.to_string()))
                                    .into_any_element()
                            }
                            TodoLine::Row { group, row, done } => {
                                let id = if by_tag { format!("{}:g{group}", row_id(&row.key)) } else { row_id(&row.key) };
                                drawn.borrow_mut().push(id.clone());
                                let (key, key2) = (row.key.clone(), row.key.clone());
                                let (view, ws) = (view.clone(), ws.clone());
                                todo_row_element(row, id, *done, selected.as_ref() == Some(&row.key), checked.contains(&row.key), today, &look.p, &look.colors, cols, move |_, cx| {
                                    ws.update(cx, |w, cx| w.todo_toggle_checked(key2.clone(), cx)).ok();
                                })
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |t, cx| t.set_selected(key.clone(), cx));
                                })
                                .into_any_element()
                            }
                        })
                    })
                    .collect()
            })
            .track_scroll(&self.list)
            .size_full()
            .into_any_element()
        };
        let bulk = self.todo_bulk_bar(&p);
        let list = div().flex_1().min_w_0().h_full().flex().flex_col().child(bar).children(bulk).child(div().relative().flex_1().min_h_0().overflow_hidden().child(body).vertical_scrollbar(&self.list));
        // The kit's buttons, tabs and checkboxes keep a press from moving focus; the old chips let a click focus
        // the agenda, so the view does it on the way down (before a click that opens a prompt takes it over).
        let focus = self.focus.clone();
        div().flex_1().min_h_0().flex().capture_any_mouse_down(move |_, window, cx| focus.focus(window, cx)).child(column).child(list).into_any_element()
    }

    /// The bulk bar: shown while at least one row is ticked.
    pub(crate) fn todo_bulk_bar(&self, p: &theme::Palette) -> Option<AnyElement> {
        let n = self.todo.checked.len();
        if n == 0 {
            return None;
        }
        let ws = self.ws.clone();
        let btn = |id: &'static str, label: &'static str, f: fn(&mut Workspace, &mut Window, &mut Context<Workspace>)| {
            let ws = ws.clone();
            chip(format!("todo-bulk:{id}"), label.into(), None, None, p).on_click(move |_, window, cx| {
                ws.update(cx, |w, cx| f(w, window, cx)).ok();
            })
        };
        Some(
            div()
                .flex_none()
                .h(px(34.))
                .pl_3().pr(px(12. + BAR_GUTTER))
                .flex()
                .items_center()
                .gap_1()
                .child(div().text_color(p.muted).pr_1().child(format!("{n} selected")))
                .child(btn("done", "Mark DONE", |w, _, cx| {
                    w.todo_bulk(crate::agenda_bulk::BulkOp::Done, cx).detach();
                }))
                .child(btn("schedule", "Schedule…", |w, window, cx| w.todo_bulk_schedule_prompt(window, cx)))
                .child(btn("priority", "Priority…", |w, window, cx| w.todo_bulk_priority_prompt(window, cx)))
                .child(btn("tag", "Tag…", |w, window, cx| w.todo_bulk_tag_prompt(window, cx)))
                .child(btn("refile", "Refile…", |w, window, cx| w.todo_bulk_refile_prompt(window, cx)))
                .child(btn("clear", "Clear", |w, _, cx| {
                    w.todo_edit(cx, |u| u.checked.clear());
                }))
                .into_any_element(),
        )
    }

    /// The group switcher over the list: the kit's segmented `TabBar`, the lit segment from the model.
    pub(crate) fn todo_group_bar(&self, p: &theme::Palette, shown: usize) -> AnyElement {
        let at = GROUPS.iter().position(|(g, _)| *g == self.todo.group).unwrap_or_default();
        let tabs = GROUPS.iter().enumerate().map(|(i, (_, label))| {
            let label = *label;
            Tab::new().aria_label(label).px(px(0.)).child(
                div()
                    .debug_selector(move || format!("todo-group:{label}"))
                    .text_size(px(12.))
                    .font_weight(if i == at { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                    .text_color(if i == at { p.fg } else { p.muted })
                    .child(label),
            )
        });
        let ws = self.ws.clone();
        div()
            .flex_none()
            .h(px(34.))
            .pl_3().pr(px(12. + BAR_GUTTER))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(p.fg).child(format!("{shown} shown")))
            .child(div().flex_1())
            .child(div().text_size(px(12.)).text_color(p.muted).child("Group by"))
            .child(
                div().flex_none().child(
                    TabBar::new("todo-groups").segmented().small().bg(p.track).selected_index(at).children(tabs).on_click(move |ix, _, cx| {
                        let Some(&(g, _)) = GROUPS.get(*ix) else { return };
                        ws.update(cx, |w, cx| w.todo_edit(cx, |u| u.group = g)).ok();
                    }),
                ),
            )
            .into_any_element()
    }
}

/// The widths the list's columns share, so every row's title starts on one line: worked out once per render from
/// the lines (by characters, never by measuring text).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TodoCols {
    /// The state badge's slot; 0 when no row has a keyword.
    pub keyword_w: f32,
    /// Whether any row has a priority cookie (its slot is kept on every row).
    pub priority: bool,
    /// Whether any row has a date (its slot is kept on every row).
    pub dates: bool,
}

const PRIORITY_W: f32 = 18.;
const DATE_W: f32 = 76.;

pub fn cols_of(lines: &[TodoLine]) -> TodoCols {
    let rows = || lines.iter().filter_map(|l| if let TodoLine::Row { row, .. } = l { Some(row) } else { None });
    let longest = rows().map(|r| r.keyword.chars().count()).max().unwrap_or(0);
    TodoCols {
        // A 10 px bold capital is about 6.8 px wide; the badge adds its padding.
        keyword_w: if longest == 0 { 0. } else { (longest as f32 * 6.8 + 14.).clamp(40., 120.) },
        priority: rows().any(|r| r.priority.is_some()),
        dates: rows().any(|r| r.scheduled.is_some() || r.deadline.is_some()),
    }
}

/// A file name without a leading Denote-style identifier (`20250101T120000-` or `--`): the id says when the note was
/// made, and in a narrow column it would hide the name. A name that is only an id is kept.
fn without_note_id(stem: &str) -> &str {
    let b = stem.as_bytes();
    let id = b.len() > 16 && b[..8].iter().all(u8::is_ascii_digit) && b[8] == b'T' && b[9..15].iter().all(u8::is_ascii_digit) && b[15] == b'-';
    if !id {
        return stem;
    }
    let rest = stem[15..].trim_start_matches('-');
    if rest.is_empty() { stem } else { rest }
}

/// Where a row lives, for the list's location column: the file's name without its folders and extension, then the
/// headings above it.
pub fn location_of(row: &TodoRow) -> String {
    let stem = row.rel.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let file = without_note_id(&stem).to_string();
    std::iter::once(file).chain(row.olpath.iter().take(row.olpath.len().saturating_sub(1)).cloned()).collect::<Vec<_>>().join(" \u{203a} ")
}

/// One row of the list, in columns: checkbox, state, priority, title with its tags, location, date.
pub fn todo_row_element(
    row: &TodoRow,
    id: String,
    done: bool,
    on: bool,
    checked: bool,
    today: Date,
    p: &theme::Palette,
    colors: &std::collections::BTreeMap<String, Hsla>,
    cols: TodoCols,
    on_check: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    // By tag, one heading is drawn in several groups: the row's id (not the heading's) keeps the box's id unique.
    let check = format!("todo-check:{id}");
    let selector = format!("todo-check:{}", row_id(&row.key));
    let hover = p.well;
    let mut el = div()
        .id(SharedString::from(id))
        .w_full()
        .h(px(ROW_H))
        .pl_3().pr(px(12. + BAR_GUTTER))
        .flex()
        .items_center()
        .gap(px(10.))
        .bg(if on { p.selection } else { p.bg })
        .child(
            div().flex_none().debug_selector(move || selector).child(
                // Checked is the model's; the click stops here so it does not also select the row.
                Checkbox::new(SharedString::from(check))
                    .checked(checked)
                    .with_size(Size::Small)
                    .tab_stop(false)
                    .accessibility_label(row.title.clone())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        on_check(window, cx)
                    }),
            ),
        );
    if !on {
        el = el.hover(move |s| s.bg(hover));
    }
    if cols.keyword_w > 0. {
        let mut slot = div().flex_none().w(px(cols.keyword_w)).flex();
        if !row.keyword.is_empty() {
            slot = slot.child(keyword_badge(p, &row.keyword, done, colors).text_size(px(10.)));
        }
        el = el.child(slot);
    }
    if cols.priority {
        el = el.child(div().flex_none().w(px(PRIORITY_W)).flex().children(row.priority.map(|c| priority_badge(p, c).text_size(px(10.)))));
    }
    let mut title = truncate(div()).text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(if done { p.muted } else { p.fg }).child(row.title.clone());
    if done {
        title = title.line_through();
    }
    let mut main = div().flex_1().min_w_0().flex().items_center().gap(px(8.)).child(title);
    if !row.tags.is_empty() {
        main = main.child(
            tag(p.org.tag.fg, p.bg_alt)
                .max_w(px(160.))
                .overflow_hidden()
                .rounded_full()
                .px(px(6.))
                .py_0()
                .text_size(px(10.))
                .child(truncate(div()).child(format!(":{}:", row.tags.join(":")))),
        );
    }
    el = el.child(main).child(truncate(div()).flex_none().w(relative(0.3)).max_w(px(380.)).text_size(px(12.)).text_color(p.muted).child(location_of(row)));
    if cols.dates {
        let chip = date_chip(row, today, p).map(|(t, col)| div().text_size(px(12.)).font_family(p.ui_mono_font).text_color(col).whitespace_nowrap().child(t));
        el = el.child(div().flex_none().w(px(DATE_W)).flex().justify_end().children(chip));
    }
    el
}

/// The ticked rows kept to those still shown.
pub fn prune_checked(checked: &mut Vec<RowKey>, m: &TodoModel) {
    let keys: BTreeSet<RowKey> = m.groups.iter().flat_map(|(_, r)| r.iter().map(|r| r.key.clone())).collect();
    checked.retain(|k| keys.contains(k));
}

impl Workspace {
    /// Edits the TODOs view's filter state and rebuilds.
    pub fn todo_edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut TodoUi)) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        a.update(cx, |a, _| f(&mut a.todo));
        self.agenda_request(cx);
    }

    /// The TODOs view's model as last landed.
    pub fn todo_model(&self, cx: &App) -> Option<TodoModel> {
        self.agenda_panel(cx).and_then(|(_, a)| a.read(cx).todos.as_ref().map(|m| (**m).clone()))
    }

    /// The TODOs view's filter state.
    pub fn todo_ui(&self, cx: &App) -> Option<TodoUi> {
        self.agenda_panel(cx).map(|(_, a)| a.read(cx).todo.clone())
    }

    /// Ticks or unticks a row for the bulk bar (no rebuild).
    pub fn todo_toggle_checked(&mut self, key: RowKey, cx: &mut Context<Self>) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        a.update(cx, |a, cx| {
            toggle(&mut a.todo.checked, key);
            cx.notify();
        });
    }

    /// The rows ticked for the bulk bar.
    pub fn todo_checked(&self, cx: &App) -> Vec<RowKey> {
        self.todo_ui(cx).map(|u| u.checked).unwrap_or_default()
    }

    /// Saves the current filter as a user view of that name (replacing one of the same name).
    pub fn todo_save_view(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        let Some(ui) = self.todo_ui(cx).filter(|_| !name.is_empty()) else { return };
        let v = ui.to_saved(name);
        match self.settings.todo_saved_views.iter_mut().find(|s| s.name == name) {
            Some(s) => *s = v,
            None => self.settings.todo_saved_views.push(v),
        }
        if let Some(d) = &self.data {
            let _ = crate::settings::save(d, &self.settings);
        }
        self.todo_edit(cx, |u| u.view = Some(name.to_string()));
    }

    pub(crate) fn todo_user_views(&self) -> Vec<SavedView> {
        self.settings.todo_saved_views.clone()
    }

    pub(crate) fn todo_text_prompt(&mut self, prompt: &str, history: &'static str, accept: impl Fn(&mut Workspace, String, &mut Context<Workspace>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        use crate::completing::{Accepted, Request};
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            if let Accepted::Input(t) = a {
                accept(w, t, cx);
            }
        });
        let mut req = Request::new(prompt, history, Vec::new(), accept);
        req.require_match = false;
        self.completing_read(req, window, cx);
    }

    /// The search box: asks for words and `+tag -tag`.
    pub(crate) fn todo_search_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.todo_text_prompt("Search: ", "todo-search", |w, t, cx| w.todo_edit(cx, |u| u.text = t.trim().to_string()), window, cx);
    }

    /// "Schedule...": one date for every ticked row.
    pub(crate) fn todo_bulk_schedule_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.todo_text_prompt("Schedule (date+time): ", "org-date", |w, t, cx| match crate::date_prompt::read_date(&t, w.now(), None) {
            Ok(a) => {
                w.todo_bulk(crate::agenda_bulk::BulkOp::Schedule(a), cx).detach();
            }
            Err(m) => w.message(m, cx),
        }, window, cx);
    }

    /// "Priority...": one letter (SPC removes) for every ticked row.
    pub(crate) fn todo_bulk_priority_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.todo_text_prompt("Priority A-C, SPC to remove: ", "org-priority", |w, t, cx| match crate::date_prompt::read_priority(&t) {
            Ok(c) => {
                w.todo_bulk(crate::agenda_bulk::BulkOp::Priority(Some(c)), cx).detach();
            }
            Err(m) => w.message(m, cx),
        }, window, cx);
    }

    /// "Tag...": one tag added to every ticked row.
    pub(crate) fn todo_bulk_tag_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.todo_text_prompt("Add tag: ", "todo-bulk-tag", |w, t, cx| {
            let t = t.trim().trim_matches(':').to_string();
            if t.is_empty() || !t.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '%')) {
                return w.message("Not a valid tag", cx);
            }
            w.todo_bulk(crate::agenda_bulk::BulkOp::Tag(t), cx).detach();
        }, window, cx);
    }

    /// "Save view...": asks for a name.
    pub(crate) fn todo_save_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.todo_text_prompt("Save view as: ", "todo-view-name", |w, t, cx| w.todo_save_view(&t, cx), window, cx);
    }
}
