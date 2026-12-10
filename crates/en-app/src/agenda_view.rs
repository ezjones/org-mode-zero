//! The Agenda tab (plan 7, Task 12): day and week views built from the index. Reads the index only (the
//! `AgendaSource` snapshot); a big index builds on the background executor and a generation counter drops
//! answers a newer request has outrun. Rows are virtualised.
use gpui_kit::component::scroll::ScrollableElement as _;
use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc, time::Duration};

use en_editor::MotionEvent;
use en_search::completion::SYNC_MAX;
use gpui_kit::component::{tab::{Tab, TabBar}, Sizable as _};
use gpui_kit::*;
use org_core::{Date, Interval, Unit};
use org_index::{
    build_agenda, filter_agenda, match_list, parse_match, AgendaDay, AgendaRow, AgendaSource, AgendaSpec, FileSet, Filter, GridLine, GroupBy,
    RowKey, RowKind, Span, TimeGrid, TodoRow,
};

use crate::completing::{Accepted, Candidate, Payload, Request, Source};

use crate::agenda_day;
use crate::agenda_todos::{self, TodoLine, TodoModel, TodoUi};
use crate::agenda_month;
use crate::agenda_week;
use crate::agenda_visual::{self, Extras};
use crate::dock::{TabContent, TabPanel};
use crate::motion::{fx, tokens, Level, Motion};
use crate::theme;
use crate::workspace::Workspace;

/// Org's `org-deadline-warning-days`.
pub const WARNING_DAYS: u32 = 14;
const ROW_H: f32 = 26.;
/// The view switcher's segments.
const SEGMENTS: [&str; 5] = ["Day", "Week", "Month", "TODOs", "Match"];
/// The registry command each switcher segment runs (Match asks for its query).
const SEGMENT_COMMANDS: [&str; 5] = ["agenda::day", "agenda::week", "agenda::month", "app::todo_list", "app::tags_view"];
const EMPTY: &str = "Nothing scheduled";
const EMPTY_TODO: &str = "No TODO entries";
const EMPTY_MATCH: &str = "No matching entries";

/// What the agenda tab shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewId {
    Agenda { start: Date, span: Span },
    Todo,
    Match(String),
}

/// The widest the agenda page is drawn; a wider tab centres it.
const PAGE_MAX_W: f32 = 1560.;

fn span_name(s: &Span) -> String {
    match s {
        Span::Day => "day".into(),
        Span::Week => "week".into(),
        Span::Fortnight => "fortnight".into(),
        Span::Month => "month".into(),
        Span::Days(n) => format!("days-{n}"),
    }
}

impl ViewId {
    /// `agenda:<yyyy-mm-dd>:<span>`, `todo`, `match:<m>`.
    pub fn as_string(&self) -> String {
        match self {
            ViewId::Agenda { start, span } => format!("agenda:{}:{}", date_str(*start), span_name(span)),
            ViewId::Todo => "todo".into(),
            ViewId::Match(m) => format!("match:{m}"),
        }
    }
}

/// The agenda tab's state, for the view and for tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaState {
    pub view: ViewId,
    pub days: Vec<AgendaDay>,
    pub selected: Option<RowKey>,
    /// `Nothing scheduled` when the view has no row.
    pub message: Option<String>,
    /// The match the shown rows are filtered by (`/`), as typed.
    pub filter: Option<String>,
}

fn date_str(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// Org's `org-agenda-time-grid`.
pub fn default_grid() -> TimeGrid {
    TimeGrid {
        hours: vec![800, 1000, 1200, 1400, 1600, 1800, 2000],
        only_today: true,
        require_timed: true,
        fill: "......".into(),
        now_label: "now - - - - - - - - - - - - - - - - - - - - - - - - -".into(),
    }
}

/// The stable element id of an agenda row.
pub fn row_id(key: &RowKey) -> String {
    format!("agenda-row:{}:{}:{}:{}:{}", key.rel.display(), key.olpath.join("/"), key.nth, date_str(key.date), key.kind)
}

pub(crate) fn day_id(d: Date) -> String {
    format!("agenda-day:{}", date_str(d))
}

#[derive(Clone)]
enum Line {
    Day(usize),
    Grid(usize, usize),
    Row(usize, usize),
}

/// The segment of the view switcher that stands for `view`.
fn segment(view: &ViewId) -> usize {
    match view {
        ViewId::Agenda { span: Span::Day, .. } => 0,
        ViewId::Agenda { span: Span::Month, .. } => 2,
        ViewId::Agenda { .. } => 1,
        ViewId::Todo => 3,
        ViewId::Match(_) => 4,
    }
}

/// The rows that were on screen when the view changed, kept only until they have faded.
struct Leaving {
    from: String,
    /// The switcher segment that stood for `from`.
    segment: usize,
    days: Rc<Vec<AgendaDay>>,
    lines: Rc<Vec<Line>>,
    shown: Range<usize>,
    is_list: bool,
}

/// A view change being painted (plan 8, Task 9). Paint only: the state and rows never wait for it.
struct ViewFx {
    epoch: usize,
    /// The build whose rows are the new view's; nothing starts before it lands.
    serial: usize,
    old: Leaving,
    /// The end timer runs (set by the first draw of the new rows).
    timed: bool,
}

/// One scroll handle per scrolling area of the agenda, so each keeps its own place and carries a scrollbar.
#[derive(Clone, Default)]
pub(crate) struct Scrolls {
    pub day: ScrollHandle,
    pub rail: ScrollHandle,
    pub week: ScrollHandle,
    pub month: ScrollHandle,
    pub column: ScrollHandle,
}

pub struct AgendaView {
    pub(crate) ws: WeakEntity<Workspace>,
    pub(crate) state: AgendaState,
    days: Rc<Vec<AgendaDay>>,
    lines: Rc<Vec<Line>>,
    /// The snapshot the shown rows were built from.
    seen: Option<Arc<std::collections::BTreeMap<std::path::PathBuf, Arc<org_index::SourceFile>>>>,
    pub(crate) serial: usize,
    /// The serial of the build whose rows are shown; behind `serial` while a newer build is in flight.
    landed: usize,
    pub(crate) list: UniformListScrollHandle,
    /// The scroll places of the Day view, its rail, the Week and Month boards and the TODOs filter column.
    pub(crate) scrolls: Scrolls,
    pub(crate) drawn: Rc<RefCell<Vec<String>>>,
    pub focus: FocusHandle,
    /// The lines the last draw built.
    pub(crate) shown: Rc<RefCell<Range<usize>>>,
    /// Taken before a switch's build, claimed by its motion event.
    leaving: Option<Leaving>,
    fx: Option<ViewFx>,
    fx_epoch: usize,
    fx_keys: Rc<RefCell<Vec<String>>>,
    /// What the visual views need besides the rows (header summary, Day model); from the landed build.
    pub(crate) extras: Option<Rc<Extras>>,
    /// The TODOs view's filter column state, its model as last landed, and the list's lines.
    pub(crate) todo: TodoUi,
    pub(crate) todos: Option<Rc<TodoModel>>,
    pub(crate) todo_lines: Rc<Vec<TodoLine>>,
}

impl AgendaView {
    pub fn new(ws: WeakEntity<Workspace>, view: ViewId, cx: &mut Context<Self>) -> Self {
        AgendaView {
            ws,
            state: AgendaState { view, days: Vec::new(), selected: None, message: None, filter: None },
            days: Rc::new(Vec::new()),
            lines: Rc::new(Vec::new()),
            seen: None,
            serial: 0,
            landed: 0,
            list: UniformListScrollHandle::new(),
            scrolls: Scrolls::default(),
            drawn: Rc::default(),
            focus: cx.focus_handle(),
            shown: Rc::default(),
            leaving: None,
            fx: None,
            fx_epoch: 0,
            fx_keys: Rc::default(),
            extras: None,
            todo: TodoUi::default(),
            todos: None,
            todo_lines: Rc::default(),
        }
    }

    /// The Day view draws its timed rows as grid blocks, so its list holds the untimed rows only.
    fn is_day(view: &ViewId) -> bool {
        matches!(view, ViewId::Agenda { span: Span::Day, .. })
    }

    fn lines_of(days: &[AgendaDay], headers: bool, day_mode: bool) -> Vec<Line> {
        let mut out = Vec::new();
        if day_mode {
            for (di, d) in days.iter().enumerate() {
                out.extend(agenda_day::anytime_rows(&d.rows).into_iter().map(|(ri, _)| Line::Row(di, ri)));
            }
            return out;
        }
        for (di, d) in days.iter().enumerate() {
            if headers {
                out.push(Line::Day(di));
            }
            // Grid lines before the first row at or after them are shown ahead of the rows, as Org's grid is.
            for gi in 0..d.grid.len() {
                out.push(Line::Grid(di, gi));
            }
            for ri in 0..d.rows.len() {
                out.push(Line::Row(di, ri));
            }
        }
        out
    }

    fn row_keys(days: &[AgendaDay]) -> Vec<RowKey> {
        days.iter().flat_map(|d| d.rows.iter().map(|r| r.key.clone())).collect()
    }

    /// Installs a build: rows, lines, the kept selection (else the first row) and the empty message.
    pub(crate) fn land(&mut self, days: Vec<AgendaDay>, cx: &mut Context<Self>) {
        let keys = Self::row_keys(&days);
        let keep = self.state.selected.clone().filter(|k| keys.contains(k));
        self.state.selected = keep.or_else(|| keys.first().cloned());
        self.state.message = keys.is_empty().then(|| {
            match self.state.view {
                ViewId::Agenda { .. } => EMPTY,
                ViewId::Todo => EMPTY_TODO,
                ViewId::Match(_) => EMPTY_MATCH,
            }
            .to_string()
        });
        self.lines = Rc::new(Self::lines_of(&days, matches!(self.state.view, ViewId::Agenda { .. }), Self::is_day(&self.state.view)));
        self.days = Rc::new(days.clone());
        self.state.days = days;
        cx.notify();
    }

    /// The tab's title: the todo list shows how many rows it has.
    pub fn title(&self) -> String {
        let n = self.state.days.iter().map(|d| d.rows.len()).sum::<usize>();
        match &self.state.view {
            ViewId::Agenda { .. } => "*Agenda*".into(),
            ViewId::Todo => format!("*All TODOs* ({n})"),
            ViewId::Match(m) => format!("*Match: {m}* ({n})"),
        }
    }

    pub(crate) fn select(&mut self, by: isize, cx: &mut Context<Self>) {
        let keys = Self::row_keys(&self.state.days);
        if keys.is_empty() {
            return;
        }
        let at = self.state.selected.as_ref().and_then(|k| keys.iter().position(|x| x == k)).unwrap_or(0) as isize;
        let to = (at + by).clamp(0, keys.len() as isize - 1) as usize;
        self.set_selected(keys[to].clone(), cx);
    }

    /// `AgendaViewChanged`: starts the motion when both ids are ones this view holds (`from` the view
    /// just left, `to` the one shown); anything else is ignored.
    fn view_changed(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        if from == to || self.state.view.as_string() != to || self.leaving.as_ref().is_none_or(|l| l.from != from) {
            return;
        }
        let Some(old) = self.leaving.take() else { return };
        if Motion::level(cx) == Level::Off {
            return;
        }
        self.fx_epoch += 1;
        self.fx = Some(ViewFx { epoch: self.fx_epoch, serial: self.serial, old, timed: false });
        cx.notify();
    }

    /// The end of change `epoch`: the old rows are let go.
    fn fx_done(&mut self, epoch: usize, cx: &mut Context<Self>) {
        if self.fx.as_ref().is_some_and(|f| f.epoch == epoch) {
            self.fx = None;
            cx.notify();
        }
    }

    /// The change to paint now (its rows have landed), with its end timer running.
    fn fx_now(&mut self, cx: &mut Context<Self>) -> Option<usize> {
        let landed = self.landed;
        let f = self.fx.as_mut().filter(|f| landed >= f.serial)?;
        let epoch = f.epoch;
        if !std::mem::replace(&mut f.timed, true) {
            // Past the last cascaded row's end, even if no frame came.
            let window = Duration::from_millis(fx::cascade_delay(tokens::STAGGER_MAX_ROWS) + tokens::MID);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(window).await;
                this.update(cx, |a, cx| a.fx_done(epoch, cx)).ok();
            })
            .detach();
        }
        Some(epoch)
    }

    /// The view switcher: the kit's segmented `TabBar`, one tab per kind of view. A click runs the segment's command
    /// (`SEGMENT_COMMANDS`), as its key or M-x would. The kit's indicator springs between tabs and snaps unless motion is full (`reduce_motion`
    /// mirrors the level); `glide` marks that while a view change is being painted.
    fn switcher(&self, p: &theme::Palette, cx: &mut Context<Self>) -> AnyElement {
        let at = segment(&self.state.view);
        if self.fx.as_ref().is_some_and(|f| f.old.segment != at) && Motion::level(cx) == Level::Full {
            self.fx_keys.borrow_mut().push("glide".into());
        }
        // Sizes and weights are the mockup's; the label is a child so they and the palette colours apply.
        let tabs = SEGMENTS.iter().enumerate().map(|(i, name)| {
            Tab::new().aria_label(*name).px(px(0.)).child(
                div()
                    .debug_selector(move || format!("agenda-segment:{name}"))
                    .text_size(px(13.))
                    // One weight for every label: a bolder selected label would widen its segment and shift the rest.
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if i == at { p.fg } else { p.muted })
                    .child(*name),
            )
        });
        let focus = self.focus.clone();
        let ws = self.ws.clone();
        // A kit tab keeps its press to itself, so the agenda takes the focus on the way down.
        div()
            .id("agenda-switcher")
            .debug_selector(|| "agenda-switcher".to_string())
            .flex_none()
            .capture_any_mouse_down(move |_, window, cx| focus.focus(window, cx))
            .child(
                TabBar::new("agenda-views")
                    .segmented()
                    .large()
                    .bg(p.track)
                    .rounded(px(10.))
                    .selected_index(at)
                    .children(tabs)
                    .on_click(move |ix, window, cx| {
                        let Some(id) = SEGMENT_COMMANDS.get(*ix) else { return };
                        ws.update(cx, |w, cx| w.run_command(id, window, cx)).ok();
                    }),
            )
            .into_any_element()
    }

    pub(crate) fn set_selected(&mut self, key: RowKey, cx: &mut Context<Self>) {
        let todo_ix = self.todo_lines.iter().position(|l| matches!(l, TodoLine::Row { row, .. } if row.key == key));
        let ix = if matches!(self.state.view, ViewId::Todo) { todo_ix } else { self.lines.iter().position(|l| matches!(l, Line::Row(d, r) if self.days[*d].rows[*r].key == key)) };
        if let Some(ix) = ix {
            self.list.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        self.state.selected = Some(key);
        cx.notify();
    }
}

fn month_name(m: u8) -> &'static str {
    const N: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    N[(m as usize).saturating_sub(1) % 12]
}

fn day_title(d: Date) -> String {
    const W: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    format!("{} {} {} {}", W[d.weekday() as usize % 7], d.day, month_name(d.month), d.year)
}

fn hhmm((h, m): (u8, u8)) -> String {
    format!("{h:02}:{m:02}")
}

fn grid_text(g: &GridLine, grid: &TimeGrid) -> String {
    match g {
        GridLine::Hour { at } => format!("{:02}:{:02} {}", at / 100, at % 100, grid.fill),
        GridLine::Now { at } => format!("{} {}", hhmm(*at), grid.now_label),
    }
}

/// What a line is drawn from.
#[derive(Clone)]
pub(crate) struct Look {
    pub(crate) p: theme::Palette,
    pub(crate) colors: Rc<std::collections::BTreeMap<String, Hsla>>,
    grid: TimeGrid,
}

fn line_id(days: &[AgendaDay], line: &Line, is_list: bool) -> Option<String> {
    match *line {
        Line::Day(di) => Some(day_id(days[di].date)),
        Line::Grid(..) => None,
        Line::Row(di, ri) => {
            let id = row_id(&days[di].rows[ri].key);
            Some(if is_list { id.replacen("agenda-row:", "todo-row:", 1) } else { id })
        }
    }
}

fn day_element(id: String, date: Date, look: &Look) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .h(px(ROW_H))
        .px_4()
        .flex()
        .items_center()
        .font_weight(FontWeight::BOLD)
        .text_color(look.p.accent)
        .child(day_title(date))
        .into_any_element()
}

fn grid_element(g: &GridLine, look: &Look) -> AnyElement {
    div()
        .h(px(ROW_H))
        .px_4()
        .flex()
        .items_center()
        .font_family(look.p.ui_mono_font)
        .text_color(look.p.muted)
        .child(grid_text(g, &look.grid))
        .into_any_element()
}

/// The rows left behind, over the new ones, fading out (`FAST`). Nothing here takes input.
fn leaving_overlay(old: &Leaving, epoch: usize, look: &Look, cx: &App) -> AnyElement {
    let (days, lines, shown, is_list, look) = (old.days.clone(), old.lines.clone(), old.shown.clone(), old.is_list, look.clone());
    fx::ink_out(("agenda-out", epoch), cx, move |d| {
        let rows = shown.filter_map(|ix| {
            let line = lines.get(ix)?;
            let id = format!("old:{}", line_id(&days, line, is_list).unwrap_or_default());
            Some(match *line {
                Line::Day(di) => day_element(id, days[di].date, &look),
                Line::Grid(di, gi) => grid_element(&days[di].grid[gi], &look),
                Line::Row(di, ri) => row_element(&days[di].rows[ri], id, false, &look.p, &look.colors).into_any_element(),
            })
        });
        div().opacity(1.0 - d).children(rows).into_any_element()
    })
}

impl Render for AgendaView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(ws) = self.ws.upgrade() else { return div().into_any_element() };
        let look = {
            let w = ws.read(cx);
            Look { p: w.palette(), colors: theme::keyword_colors(&w.settings.todo_faces), grid: default_grid() }
        };
        let p = look.p.clone();
        self.drawn.borrow_mut().clear();
        self.drawn.borrow_mut().push("agenda-tab".into());
        self.fx_keys.borrow_mut().clear();
        let epoch = self.fx_now(cx);
        let switcher = self.switcher(&p, cx);
        let (days, lines, drawn) = (self.days.clone(), self.lines.clone(), self.drawn.clone());
        let (shown, fx_keys) = (self.shown.clone(), self.fx_keys.clone());
        let selected = self.state.selected.clone();
        let view = cx.entity();
        let focus = self.focus.clone();
        let is_list = !matches!(self.state.view, ViewId::Agenda { .. });
        let today = ws.read(cx).today().0;
        let eyebrow = Some(agenda_visual::header_eyebrow(&self.state.view, today));
        // Every view has the header, so the switcher and the step buttons never move when the view changes.
        let n = self.state.days.iter().map(|d| d.rows.len()).sum::<usize>();
        let entries = format!("{n} {}", if n == 1 { "entry" } else { "entries" });
        let (title, summary) = match &self.state.view {
            ViewId::Agenda { .. } => (agenda_visual::header_title(&self.state.view, &self.days), self.extras.as_ref().map(|e| e.summary.text())),
            _ => (agenda_visual::header_title(&self.state.view, &self.days), Some(entries)),
        };
        let selected_ref = self.state.selected.clone();
        let view_e = cx.entity();
        let overlay = epoch.and_then(|e| {
            let f = self.fx.as_ref()?;
            fx_keys.borrow_mut().push("out".into());
            Some(div().absolute().top_0().left_0().w_full().child(leaving_overlay(&f.old, e, &look, cx)))
        });
        let extras = self.extras.clone().filter(|_| matches!(self.state.view, ViewId::Agenda { .. }));
        let day_model = extras.as_ref().and_then(|e| e.day.clone()).filter(|_| AgendaView::is_day(&self.state.view));
        let anytime = day_model.as_ref().map(|m| Rc::new(m.anytime.clone()));
        let body = match &self.state.message {
            Some(m) => {
                *shown.borrow_mut() = 0..0;
                div().px_4().py_3().text_color(p.muted).child(m.clone()).into_any_element()
            }
            None => {
                let look = look.clone();
                uniform_list("agenda-lines", lines.len(), move |range, _, cx| {
                // The list also builds one line just to measure it: that one is not on screen.
                let measuring = range == (0..1) && lines.len() > 1;
                if !measuring {
                    *shown.borrow_mut() = range.clone();
                }
                let first = range.start;
                range
                    .filter_map(|ix| {
                        let line = lines.get(ix)?;
                        let id = line_id(&days, line, is_list);
                        if let Some(id) = &id {
                            drawn.borrow_mut().push(id.clone());
                        }
                        let el = match *line {
                            Line::Day(di) => day_element(id.unwrap_or_default(), days[di].date, &look),
                            Line::Grid(di, gi) => grid_element(&days[di].grid[gi], &look),
                            Line::Row(di, ri) => {
                                let row = &days[di].rows[ri];
                                let on = selected.as_ref() == Some(&row.key);
                                let key = row.key.clone();
                                let view = view.clone();
                                let pick = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    view.update(cx, |t, cx| t.set_selected(key.clone(), cx));
                                };
                                match anytime.as_ref().and_then(|a| a.get(ix)) {
                                    Some(item) => agenda_day::anytime_line(agenda_day::anytime_element(row, item, on, &look, &focus).on_click(pick)).into_any_element(),
                                    None => row_element(row, id.unwrap_or_default(), on, &look.p, &look.colors).on_click(pick).into_any_element(),
                                }
                            }
                        };
                        let Some(epoch) = epoch.filter(|_| !measuring) else { return Some(el) };
                        // The first rows cascade; the rest of the screen fades in together.
                        let at = ix - first;
                        fx_keys.borrow_mut().push(format!("in:{at}"));
                        let key = ("agenda-in", (epoch << 24) | (ix & 0xff_ffff));
                        Some(if at < tokens::STAGGER_MAX_ROWS {
                            fx::rise_in(el, key, tokens::ROW_RISE_PX, fx::cascade_delay(at), cx)
                        } else {
                            fx::fade_in(el, key, cx)
                        })
                    })
                    .collect()
            })
            .track_scroll(&self.list)
            .size_full()
            .into_any_element()
            }
        };
        let week_model = extras.as_ref().and_then(|e| e.week.clone()).filter(|_| matches!(self.state.view, ViewId::Agenda { span: Span::Week, .. }));
        let month_model = extras.as_ref().and_then(|e| e.month.clone()).filter(|_| matches!(self.state.view, ViewId::Agenda { span: Span::Month, .. }));
        let content = match &day_model {
            Some(m) => {
                let mut ids = Vec::new();
                let strip = agenda_day::strip_element(m, &p, &self.ws, cx);
                let grid = agenda_day::grid_element(m, &look, selected_ref.as_ref(), &view_e, &mut ids);
                let rail = agenda_day::rail_element(m, &look, &view_e, &self.scrolls.rail, &mut ids, cx);
                self.drawn.borrow_mut().extend(ids);
                let left = div()
                    .id("agenda-left")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scrolls.day)
                    .flex()
                    .flex_col()
                    .child(strip)
                    .children(grid)
                    .child(agenda_day::anytime_card(&p, body));
                let left = div().relative().flex_1().min_w_0().flex().flex_col().child(left).vertical_scrollbar(&self.scrolls.day);
                div().flex_1().min_h_0().flex().child(left).child(rail).into_any_element()
            }
            None => match (&week_model, &month_model) {
                (_, Some(m)) if self.state.message.is_none() => {
                    let mut ids = Vec::new();
                    let board = agenda_month::month_element(m, &look, selected_ref.as_ref(), &view_e, &self.ws, &self.scrolls.month, &mut ids, cx);
                    self.drawn.borrow_mut().extend(ids);
                    div().relative().flex_1().min_h_0().flex().flex_col().child(board).vertical_scrollbar(&self.scrolls.month).into_any_element()
                }
                _ => match &week_model {
                Some(m) if self.state.message.is_none() => {
                    let mut ids = Vec::new();
                    let board = agenda_week::week_element(m, &look, selected_ref.as_ref(), &view_e, &self.scrolls.week, &mut ids, cx);
                    self.drawn.borrow_mut().extend(ids);
                    div().relative().flex_1().min_h_0().flex().flex_col().child(board).vertical_scrollbar(&self.scrolls.week).into_any_element()
                }
                _ => div().relative().flex_1().min_h_0().overflow_hidden().child(body).children(overlay).vertical_scrollbar(&self.list).into_any_element(),
                },
            },
        };
        let content = match (&self.state.view, self.todos.clone()) {
            (ViewId::Todo, Some(m)) => {
                let (today, views) = {
                    let w = ws.read(cx);
                    (w.today().0, w.todo_user_views())
                };
                self.todo_content(&m, &look, today, &views, cx.entity())
            }
            _ => content,
        };
        let header = agenda_visual::header_element(eyebrow, title, summary, switcher, !is_list, &p, self.ws.clone(), self.focus.clone());
        div()
            .id("agenda-tab")
            .size_full()
            .flex()
            .justify_center()
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(p.ui_font)
            .track_focus(&self.focus)
            .key_context("Agenda")
            .child(
                // The page: at most `PAGE_MAX_W` wide and centred, so a wide window does not stretch the cards
                // apart; 32 px sides (this and the views' own 16), 20 px top.
                div()
                    .h_full()
                    .w_full()
                    .max_w(px(PAGE_MAX_W))
                    .flex()
                    .flex_col()
                    .px_4()
                    .pt(px(20.))
                    .pb_2()
                    .child(header)
                    .child(content),
            )
            .into_any_element()
    }
}

fn row_element(row: &AgendaRow, id: String, on: bool, p: &theme::Palette, colors: &std::collections::BTreeMap<String, Hsla>) -> Stateful<Div> {
    let time = match (row.time, row.end_time) {
        (Some(a), Some(b)) => format!("{}-{}", hhmm(a), hhmm(b)),
        (Some(a), None) => hhmm(a),
        _ => String::new(),
    };
    let mut el = div()
        .id(SharedString::from(id))
        .h(px(ROW_H))
        .px_4()
        .flex()
        .items_center()
        .gap_2()
        .bg(if on { p.selection } else { p.bg })
        .child(div().w(px(110.)).flex_none().font_family(p.ui_mono_font).text_color(p.muted).child(format!("{}:", row.category)))
        .child(div().w(px(96.)).flex_none().font_family(p.ui_mono_font).child(time));
    if !row.lead.is_empty() {
        el = el.child(div().flex_none().text_color(if row.kind == RowKind::Deadline || row.kind == RowKind::Overdue { p.org.priority.fg } else { p.muted }).child(row.lead.clone()));
    }
    if let Some(k) = &row.keyword {
        let chip = theme::keyword_chip(p, k, row.done, colors);
        // The row's own text size; `badge`'s is the Day view's.
        el = el.child(agenda_day::badge(k.clone(), chip.fg, chip.bg).text_size(rems(1.)).font_weight(FontWeight::NORMAL));
    }
    if let Some(c) = row.priority {
        el = el.child(div().flex_none().text_color(p.org.priority.fg).child(format!("[#{c}]")));
    }
    el = el.child(div().flex_none().child(row.title.clone()));
    if !row.tags.is_empty() {
        el = el.child(div().flex_none().text_color(p.org.tag.fg).child(format!(":{}:", row.tags.join(":"))));
    }
    el
}

fn first_of_month(d: Date) -> Date {
    Date { day: 1, ..d }
}

/// Where `f` (`dir` 1) and `b` (`dir` -1) take a view: by its span.
fn step(view: &ViewId, dir: i64) -> Option<ViewId> {
    let ViewId::Agenda { start, span } = view else { return None };
    let (start, span) = (*start, span.clone());
    let to = match &span {
        Span::Day => start.add_days(dir),
        Span::Week => start.add_days(7 * dir),
        Span::Fortnight => start.add_days(14 * dir),
        Span::Days(n) => start.add_days(i64::from(*n) * dir),
        Span::Month => {
            let f = first_of_month(start);
            if dir > 0 {
                f.add(Interval { n: 1, unit: Unit::Month })
            } else {
                first_of_month(f.add_days(-1))
            }
        }
    };
    Some(ViewId::Agenda { start: to, span })
}

impl Workspace {
    pub(crate) fn agenda_panel(&self, cx: &App) -> Option<(Entity<TabPanel>, Entity<AgendaView>)> {
        self.live(cx).into_iter().find_map(|p| match &p.read(cx).content {
            TabContent::Agenda(a) => Some((p.clone(), a.clone())),
            _ => None,
        })
    }

    pub(crate) fn today(&self) -> (Date, (u8, u8)) {
        let s = self.now();
        (Date { year: s.year, month: s.month, day: s.day }, (s.hour, s.minute))
    }

    /// A new agenda tab on `view`, not yet in the dock.
    pub(crate) fn new_agenda_panel(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) -> (Entity<TabPanel>, Entity<AgendaView>) {
        let ws = cx.weak_entity();
        let a = cx.new(|cx| AgendaView::new(ws.clone(), view, cx));
        let panel = cx.new(|cx| TabPanel::new(TabContent::Agenda(a.clone()), None, ws, window, cx));
        self.panels.push(panel.clone());
        (panel, a)
    }

    /// The week from today.
    pub(crate) fn week_view(&self) -> ViewId {
        ViewId::Agenda { start: self.today().0, span: Span::Week }
    }

    /// Opens the agenda tab on `view` (one tab; a second open focuses it and shows `view`).
    pub fn open_agenda(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        match self.agenda_panel(cx) {
            Some((panel, a)) => {
                self.reveal_panel(&panel, window, cx);
                a.read(cx).focus.clone().focus(window, cx);
                if a.read(cx).state.view != view {
                    self.agenda_set_view(view, cx);
                }
            }
            None => {
                let (panel, a) = self.new_agenda_panel(view, window, cx);
                self.place(&panel, window, cx);
                self.reveal_panel(&panel, window, cx);
                a.read(cx).focus.clone().focus(window, cx);
                self.agenda_request(cx);
            }
        }
    }

    /// `C-c a`: the week agenda at once when `agenda_default` is `a`; an open tab is only focused.
    pub(crate) fn agenda_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((panel, a)) = self.agenda_panel(cx) {
            self.reveal_panel(&panel, window, cx);
            a.read(cx).focus.clone().focus(window, cx);
            return;
        }
        match self.settings.agenda_default.as_str() {
            "a" => self.agenda_open_week(window, cx),
            "t" => self.open_agenda(ViewId::Todo, window, cx),
            "m" => self.agenda_match_prompt(window, cx),
            _ => self.agenda_dispatcher(window, cx),
        }
    }

    pub(crate) fn agenda_open_week(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_agenda(self.week_view(), window, cx);
    }

    /// The agenda tab's state; `None` with no agenda tab open.
    pub fn agenda_state(&self, cx: &App) -> Option<AgendaState> {
        self.agenda_panel(cx).map(|(_, a)| a.read(cx).state.clone())
    }

    /// Agenda builds started (any thread).
    pub fn agenda_builds(&self) -> usize {
        self.agenda_builds
    }

    /// Agenda builds that ran on the background executor.
    pub fn agenda_background_builds(&self) -> usize {
        self.agenda_bg_builds
    }

    /// The generation of the newest build request.
    pub fn agenda_generation(&self, cx: &App) -> usize {
        self.agenda_panel(cx).map_or(0, |(_, a)| a.read(cx).serial)
    }

    /// The element ids built by the last draw (the virtualised rows, the day headers and the tab).
    pub fn agenda_drawn_ids(&self, cx: &App) -> Vec<String> {
        self.agenda_panel(cx).map(|(_, a)| a.read(cx).drawn.borrow().clone()).unwrap_or_default()
    }

    /// The effects the agenda's last draw asked for (test accessor).
    pub fn agenda_fx_keys(&self, cx: &App) -> Vec<String> {
        self.agenda_panel(cx).map(|(_, a)| a.read(cx).fx_keys.borrow().clone()).unwrap_or_default()
    }

    /// The motion layer's arm for the agenda; every other event, and any with no agenda tab, is ignored.
    pub(crate) fn agenda_motion_event(&mut self, ev: &MotionEvent, cx: &mut Context<Self>) {
        let MotionEvent::AgendaViewChanged { from, to } = ev else { return };
        if let Some((_, a)) = self.agenda_panel(cx) {
            a.update(cx, |a, cx| a.view_changed(from, to, cx));
        }
    }

    pub fn agenda_source(&self) -> &AgendaSource {
        &self.agenda
    }

    /// Whether a build newer than the shown rows is still in flight (their offsets may not match the index).
    pub(crate) fn agenda_pending(&self, cx: &App) -> bool {
        self.agenda_panel(cx).is_some_and(|(_, a)| a.read(cx).landed != a.read(cx).serial)
    }

    /// Test seam: hold finished builds back (`true`) or let them land again (`false`).
    pub fn hold_agenda_landing(&mut self, on: bool) {
        self.agenda_hold = on;
    }

    /// An answer for build `serial`: installed unless a newer request has been made since.
    pub fn agenda_land(&mut self, serial: usize, days: Vec<AgendaDay>, cx: &mut Context<Self>) -> bool {
        let Some((_, a)) = self.agenda_panel(cx) else { return false };
        let extras = {
            let v = a.read(cx);
            (v.serial == serial && !self.agenda_hold)
                .then(|| match &v.state.view {
                    view @ ViewId::Agenda { .. } => {
                        let (today, now) = self.today();
                        Some(agenda_visual::build_extras(&self.agenda, &self.agenda_file_set(), view, &days, today, now, self.settings.agenda_plain_timestamps))
                    }
                    _ => None,
                })
                .flatten()
        };
        self.agenda_land_with(serial, days, extras, None, cx)
    }

    fn agenda_file_set(&self) -> FileSet {
        FileSet {
            include: self.settings.agenda_files.iter().map(Into::into).collect(),
            exclude: self.settings.agenda_exclude.iter().map(Into::into).collect(),
        }
    }

    /// `agenda_land` with the visual extras already built (on the background executor for a big index).
    fn agenda_land_with(&mut self, serial: usize, days: Vec<AgendaDay>, extras: Option<Extras>, model: Option<TodoModel>, cx: &mut Context<Self>) -> bool {
        let Some((_, a)) = self.agenda_panel(cx) else { return false };
        if self.agenda_hold || a.read(cx).serial != serial {
            return false;
        }
        a.update(cx, |a, cx| {
            a.landed = serial;
            a.extras = extras.map(Rc::new);
            a.todo_lines = Rc::new(model.as_ref().map(|m| agenda_todos::lines_of(m, a.todo.group != GroupBy::None)).unwrap_or_default());
            if let Some(m) = &model {
                agenda_todos::prune_checked(&mut a.todo.checked, m);
            }
            a.todos = model.map(Rc::new);
            a.land(days, cx)
        });
        self.agenda_habit_history(serial, cx);
        true
    }

    /// Fills the Day view's habit squares: each habit's LOGBOOK is read from its file on the background executor
    /// (the index holds no body text) and lands only while build `serial` is still the one shown.
    fn agenda_habit_history(&mut self, serial: usize, cx: &mut Context<Self>) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        let wants: Vec<(std::path::PathBuf, usize)> = a
            .read(cx)
            .extras
            .as_ref()
            .and_then(|e| e.day.as_ref())
            .map(|d| d.habits.iter().map(|h| (h.rel.clone(), h.offset)).collect())
            .unwrap_or_default();
        if wants.is_empty() {
            return;
        }
        let root = self.root.clone();
        let task = cx.background_spawn(async move {
            let mut texts: std::collections::BTreeMap<std::path::PathBuf, Option<String>> = Default::default();
            wants
                .into_iter()
                .map(|(rel, offset)| {
                    let text = texts.entry(rel.clone()).or_insert_with(|| std::fs::read_to_string(root.join(&rel)).ok());
                    let days = text.as_deref().map(|t| agenda_day::habit_done_days(t, offset)).unwrap_or_default();
                    (rel, offset, days)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |w, cx| {
                let Some((_, a)) = w.agenda_panel(cx) else { return };
                a.update(cx, |a, cx| {
                    if a.landed != serial {
                        return;
                    }
                    let Some(day) = a.extras.as_mut().and_then(|e| Rc::make_mut(e).day.as_mut()) else { return };
                    let date = day.date;
                    for h in day.habits.iter_mut() {
                        if let Some((_, _, days)) = got.iter().find(|(rel, offset, _)| *rel == h.rel && *offset == h.offset) {
                            h.set_history(days, date);
                        }
                    }
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
    }

    /// The Day view's model (test accessor); `None` outside the Day view.
    pub fn agenda_day_model(&self, cx: &App) -> Option<agenda_day::DayModel> {
        self.agenda_panel(cx).and_then(|(_, a)| a.read(cx).extras.as_ref().and_then(|e| e.day.clone()))
    }

    /// The Week view's model (test accessor); `None` outside the Week view.
    pub fn agenda_week_model(&self, cx: &App) -> Option<crate::agenda_week::WeekModel> {
        self.agenda_panel(cx).and_then(|(_, a)| a.read(cx).extras.as_ref().and_then(|e| e.week.clone()))
    }

    /// The Month view's model (test accessor); `None` outside the Month view.
    pub fn agenda_month_model(&self, cx: &App) -> Option<crate::agenda_month::MonthModel> {
        self.agenda_panel(cx).and_then(|(_, a)| a.read(cx).extras.as_ref().and_then(|e| e.month.clone()))
    }

    /// How many lines the body list draws (test accessor).
    pub fn agenda_line_count(&self, cx: &App) -> usize {
        self.agenda_panel(cx).map_or(0, |(_, a)| a.read(cx).lines.len())
    }

    /// The header's one-line summary (test accessor).
    pub fn agenda_summary_text(&self, cx: &App) -> Option<String> {
        self.agenda_panel(cx).and_then(|(_, a)| a.read(cx).extras.as_ref().map(|e| e.summary.text()))
    }

    /// Called when the index or its snapshot may have changed: rebuilds only while the tab is open and only when
    /// the snapshot is not the one its rows came from.
    pub(crate) fn agenda_refresh(&mut self, cx: &mut Context<Self>) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        let same = a.read(cx).seen.as_ref().is_some_and(|s| Arc::ptr_eq(s, &self.agenda.files));
        if !same {
            self.agenda_request(cx);
        }
    }

    /// Starts a build of the shown view: in place, or on the background executor over a clone of the snapshot when
    /// the index has more than `SYNC_MAX` entries with planning data.
    pub(crate) fn agenda_request(&mut self, cx: &mut Context<Self>) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        let (view, filter, ui) = {
            let v = a.read(cx);
            (v.state.view.clone(), v.state.filter.clone(), v.todo.clone())
        };
        self.agenda_builds += 1;
        let (today, now) = self.today();
        let (start, span) = match &view {
            ViewId::Agenda { start, span } => (*start, span.clone()),
            _ => (today, Span::Week),
        };
        let spec = AgendaSpec {
            start,
            span,
            warning_days: WARNING_DAYS,
            week_start: 0,
            plain_stamps: self.settings.agenda_plain_timestamps,
            grid: Some(default_grid()),
        };
        let files = self.agenda_file_set();
        let plain = self.settings.agenda_plain_timestamps;
        let src = self.agenda.clone();
        let serial = a.update(cx, |a, _| {
            a.serial += 1;
            a.seen = Some(src.files.clone());
            a.serial
        });
        let size = match view {
            ViewId::Agenda { .. } => src.planned,
            _ => src.files.values().map(|f| f.headings.len()).sum(),
        };
        if size > SYNC_MAX {
            self.agenda_bg_builds += 1;
            let task = cx.background_spawn(async move {
                let (days, model) = build_view(&src, &files, &view, filter.as_deref(), &spec, today, now, &ui);
                let extras = matches!(view, ViewId::Agenda { .. }).then(|| agenda_visual::build_extras(&src, &files, &view, &days, today, now, plain));
                (days, extras, model)
            });
            cx.spawn(async move |this, cx| {
                let (days, extras, model) = task.await;
                this.update(cx, |w, cx| {
                    w.agenda_land_with(serial, days, extras, model, cx);
                })
                .ok();
            })
            .detach();
        } else {
            let (days, model) = build_view(&src, &files, &view, filter.as_deref(), &spec, today, now, &ui);
            let extras = matches!(view, ViewId::Agenda { .. }).then(|| agenda_visual::build_extras(&src, &files, &view, &days, today, now, plain));
            self.agenda_land_with(serial, days, extras, model, cx);
        }
    }

    /// Makes `to` the shown view, rebuilds, then tells the motion layer (state first, event after).
    pub(crate) fn agenda_set_view(&mut self, to: ViewId, cx: &mut Context<Self>) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        let from = a.read(cx).state.view.as_string();
        let new = to.as_string();
        a.update(cx, |a, _| {
            // The rows on screen, held for the motion event's fade before the build replaces them.
            a.leaving = (from != new).then(|| Leaving {
                from: from.clone(),
                segment: segment(&a.state.view),
                days: a.days.clone(),
                lines: a.lines.clone(),
                shown: a.shown.borrow().clone(),
                is_list: !matches!(a.state.view, ViewId::Agenda { .. }),
            });
            // A filter belongs to a kind of view: it survives `f`/`b`/`d`/`w`/`m`, not a switch to another list.
            let same_kind = match (&a.state.view, &to) {
                (ViewId::Agenda { .. }, ViewId::Agenda { .. }) | (ViewId::Todo, ViewId::Todo) => true,
                (ViewId::Match(x), ViewId::Match(y)) => x == y,
                _ => false,
            };
            if !same_kind {
                a.state.filter = None;
            }
            a.state.view = to;
        });
        self.agenda_request(cx);
        if from != new {
            cx.emit(MotionEvent::AgendaViewChanged { from, to: new });
        }
    }

    fn agenda_view_now(&self, cx: &App) -> Option<ViewId> {
        self.agenda_panel(cx).map(|(_, a)| a.read(cx).state.view.clone())
    }

    /// `f` (1) and `b` (-1): by the span.
    pub(crate) fn agenda_step(&mut self, dir: i64, cx: &mut Context<Self>) {
        if let Some(to) = self.agenda_view_now(cx).and_then(|v| step(&v, dir)) {
            self.agenda_set_view(to, cx);
        }
    }

    /// `.`: today, same span.
    pub(crate) fn agenda_today(&mut self, cx: &mut Context<Self>) {
        let (today, _) = self.today();
        if let Some(ViewId::Agenda { span, .. }) = self.agenda_view_now(cx) {
            self.agenda_set_view(ViewId::Agenda { start: today, span }, cx);
        }
    }

    /// `d`, `w`, `m`: the shown span's start; from the TODOs or a Match list, today.
    pub(crate) fn agenda_span(&mut self, span: Span, cx: &mut Context<Self>) {
        let start = match self.agenda_view_now(cx) {
            None => return,
            Some(ViewId::Agenda { start, .. }) => start,
            Some(_) => self.today().0,
        };
        self.agenda_set_view(ViewId::Agenda { start, span }, cx);
    }

    /// `n` / `p`.
    pub(crate) fn agenda_select(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some((_, a)) = self.agenda_panel(cx) {
            a.update(cx, |a, cx| a.select(by, cx));
        }
    }

    /// `q`.
    pub(crate) fn agenda_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((panel, _)) = self.agenda_panel(cx) {
            self.close_checked(panel, window, cx);
        }
    }
}

/// The rows of `view` over the snapshot, filtered by `filter` when it parses. Pure: runs on either thread.
fn build_view(
    src: &AgendaSource,
    files: &FileSet,
    view: &ViewId,
    filter: Option<&str>,
    spec: &AgendaSpec,
    today: Date,
    now: (u8, u8),
    ui: &TodoUi,
) -> (Vec<AgendaDay>, Option<TodoModel>) {
    let mut model = None;
    let days = match view {
        ViewId::Agenda { .. } => build_agenda(src, files, spec, today, now),
        ViewId::Todo => {
            let m = agenda_todos::build_model(src, files, ui, today);
            let days = list_days(src, m.flat(), today);
            model = Some(m);
            days
        }
        ViewId::Match(m) => match parse_match(m) {
            Ok(m) => list_days(src, match_list(src, files, &m), today),
            Err(_) => Vec::new(),
        },
    };
    let days = match filter.and_then(|f| parse_match(f).ok()) {
        Some(m) => {
            let f = Filter { tags: Some(m), include_done: true, ..Filter::default() };
            filter_agenda(&days, &f)
        }
        None => days,
    };
    // The `/` filter narrows the TODOs model to the rows that stayed.
    if let Some(m) = model.as_mut().filter(|_| filter.is_some()) {
        let keep: std::collections::BTreeSet<RowKey> = days.iter().flat_map(|d| d.rows.iter().map(|r| r.key.clone())).collect();
        for (_, rows) in m.groups.iter_mut() {
            rows.retain(|r| keep.contains(&r.key));
        }
        m.groups.retain(|(_, r)| !r.is_empty());
    }
    (days, model)
}

/// A list view's rows as one headerless "day" (empty when there is no row), so that every view shares the row
/// machinery, the keys and the state change path.
fn list_days(src: &AgendaSource, rows: Vec<TodoRow>, today: Date) -> Vec<AgendaDay> {
    if rows.is_empty() {
        return Vec::new();
    }
    let rows = rows
        .into_iter()
        .map(|r| {
            let done = src
                .files
                .get(&r.rel)
                .and_then(|f| {
                    let i = f.headings.partition_point(|h| h.offset < r.offset);
                    f.headings.get(i).filter(|h| h.offset == r.offset).map(|h| h.done)
                })
                .unwrap_or(false);
            AgendaRow {
                key: r.key,
                kind: if done { RowKind::Done } else { RowKind::Scheduled },
                rel: r.rel,
                offset: r.offset,
                olpath: r.olpath,
                category: r.category,
                keyword: (!r.keyword.is_empty()).then_some(r.keyword),
                done,
                priority: r.priority,
                title: r.title,
                tags: r.tags,
                time: None,
                end_time: None,
                lead: String::new(),
            }
        })
        .collect();
    vec![AgendaDay { date: today, rows, grid: Vec::new() }]
}

impl Workspace {
    /// `C-c a` with no default: Org's dispatcher, `a` Agenda, `t` All TODOs, `m` Match.
    pub(crate) fn agenda_dispatcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cand = |k: &str, what: &str| Candidate { text: k.into(), annotation: Some(what.into()), payload: Payload::Key(k.into()) };
        let src = Source { name: "", narrow: None, candidates: vec![cand("a", "Agenda"), cand("t", "All TODOs"), cand("m", "Match")] };
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let Accepted::Candidate(Candidate { payload: Payload::Key(k), .. }) = a else { return };
            match k.as_str() {
                "a" => w.agenda_open_week(window, cx),
                "t" => w.open_agenda(ViewId::Todo, window, cx),
                "m" => w.later(cx, |w, window, cx| w.agenda_match_prompt(window, cx)),
                _ => {}
            }
        });
        let mut req = Request::new("Agenda command: ", "org-agenda", vec![src], accept);
        req.sort = en_search::sort::SortMode::Keep;
        self.completing_read(req, window, cx);
    }

    /// `M-x org-tags-view`: asks for a match, then shows every heading that has it, done ones included.
    pub(crate) fn agenda_match_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            if let Accepted::Input(m) = a {
                w.open_agenda(ViewId::Match(m.trim().to_string()), window, cx);
            }
        });
        let mut req = Request::new("Match: ", "org-tags-view", Vec::new(), accept);
        req.require_match = false;
        req.validate = Some(Rc::new(|t, _| parse_match(t).map(|_| ())));
        self.completing_read(req, window, cx);
    }

    /// `/`: asks for a match and keeps only the shown rows that have it.
    pub(crate) fn agenda_filter_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agenda_panel(cx).is_none() {
            return;
        }
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            if let Accepted::Input(m) = a {
                w.agenda_set_filter(Some(m.trim().to_string()), cx);
            }
        });
        let mut req = Request::new("Filter: ", "agenda-filter", Vec::new(), accept);
        req.require_match = false;
        req.validate = Some(Rc::new(|t, _| parse_match(t).map(|_| ())));
        self.completing_read(req, window, cx);
    }

    /// `\`.
    pub(crate) fn agenda_clear_filter(&mut self, cx: &mut Context<Self>) {
        self.agenda_set_filter(None, cx);
    }

    /// Sets the filter, then rebuilds: the state holds only the matching rows as soon as the build lands.
    fn agenda_set_filter(&mut self, f: Option<String>, cx: &mut Context<Self>) {
        let Some((_, a)) = self.agenda_panel(cx) else { return };
        a.update(cx, |a, _| a.state.filter = f);
        self.agenda_request(cx);
    }
}
