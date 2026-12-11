//! The sidebar's look and the motion of a fold. The maths is `fold_anim` (pure); the row vector is
//! `sidebar_rows` (pure). Here: the tween state the workspace keeps, and the elements.
use crate::fold_anim::{self, Tween};
use crate::filter::Chip;
use crate::sidebar_drag::{DropPlan, Mark, Pointer};
use crate::sidebar_rows::{display_label, Counts, Row, RowKind};
use std::path::PathBuf;
use crate::status_ring::ring;
use crate::theme::Palette;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Instant;

/// Every row is this tall, so the clip a folding row is drawn at ends on the laid-out height.
pub const ROW_H: f32 = 24.;

/// What the workspace keeps while folds move.
pub struct SidebarAnim {
    /// The clock the tweens read: the executor's, so a test can move it.
    pub t0: Instant,
    pub tweens: BTreeMap<String, Tween>,
    /// Rows that grow into their new place after a move (plan 8): the row itself, not its children.
    pub slides: BTreeMap<String, Tween>,
    /// Keys of rows that were mid-motion on a frame; remeasured once more when the motion ends.
    pub touched: BTreeSet<String>,
    /// Per row of the current row vector, the share of its height shown (empty when nothing runs).
    pub factors: Vec<f32>,
}

impl SidebarAnim {
    pub fn new(t0: Instant) -> Self {
        SidebarAnim { t0, tweens: BTreeMap::new(), slides: BTreeMap::new(), touched: BTreeSet::new(), factors: Vec::new() }
    }

    pub fn now_ms(&self, cx: &App) -> u64 {
        cx.background_executor().now().saturating_duration_since(self.t0).as_millis() as u64
    }

    /// The factors of `rows` at `now`; all 1 when nothing runs.
    pub fn factors_of(&self, rows: &[Row], now: u64) -> Vec<f32> {
        if self.tweens.is_empty() && self.slides.is_empty() {
            return Vec::new();
        }
        let keys: Vec<String> = rows.iter().map(|r| r.key.clone()).collect();
        let depths: Vec<usize> = rows.iter().map(|r| r.depth).collect();
        let mut out = fold_anim::row_factors(&keys, &depths, &self.tweens, now);
        for (f, key) in out.iter_mut().zip(&keys) {
            *f *= self.slides.get(key).map_or(1., |t| t.value(now));
        }
        out
    }

    pub fn factor(&self, ix: usize) -> f32 {
        self.factors.get(ix).copied().unwrap_or(1.)
    }

    /// The keys that stay open in the row vector while their fold closes.
    pub fn closing(&self, now: u64) -> impl Iterator<Item = &String> {
        self.tweens.iter().filter(move |(_, t)| fold_anim::drawn_open(false, Some(t), now)).map(|(k, _)| k)
    }
}

/// The keys, in `new`, of `rel`'s heading rows that differ in place from `old` (by depth and label,
/// since a move changes offsets): the rows between where a moved heading was and where it is.
pub fn moved_span(old: &[Row], new: &[Row], rel: &std::path::Path) -> Vec<String> {
    let first = crate::sidebar_rows::heading_key(rel, 0);
    let prefix = &first[..first.len() - 1];
    let of = |v: &'_ [Row]| v.iter().filter(|r| r.key.starts_with(prefix)).map(|r| (r.depth, r.label.clone(), r.key.clone())).collect::<Vec<_>>();
    let (a, b) = (of(old), of(new));
    let same = |x: &(usize, String, String), y: &(usize, String, String)| x.0 == y.0 && x.1 == y.1;
    let pre = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| same(x, y)).count();
    b[pre..b.len() - suf].iter().map(|r| r.2.clone()).collect()
}

/// A sidebar row being carried: its row key and its label (the ghost's text).
#[derive(Clone)]
pub struct SidebarDrag {
    pub key: String,
    pub title: SharedString,
}

/// Where a drop would land, as computed for the row `over` (None: the empty area below the rows).
#[derive(Debug, Clone, PartialEq)]
pub struct Hover {
    pub over: Option<usize>,
    pub pointer: Pointer,
    pub plan: DropPlan,
}

/// What the workspace keeps while a heading row is carried. The row is named by file, outline path and its
/// place among headings of that path, not by key, because a refresh from the buffer can move every offset.
#[derive(Debug, Clone, PartialEq)]
pub struct DragState {
    pub rel: PathBuf,
    pub olpath: Vec<String>,
    pub nth: usize,
    /// The carried row is the file `rel` itself, not a heading.
    pub file: bool,
    pub hover: Option<Hover>,
}

/// Left edge of a sidebar row's content at `depth`: the sidebar's own margin, then one step per level.
pub(crate) const ROW_PAD: f32 = 10.;
/// What each level of the tree indents by.
pub(crate) const ROW_STEP: f32 = 12.;

/// Where a row at `depth` starts, in px from the sidebar's left edge (rows, drop lines and cards share it).
pub(crate) fn row_indent(depth: usize) -> f32 {
    ROW_PAD + ROW_STEP * depth as f32
}

/// What a row draws for `mark`: `into` is the accent wash, `line` is (line at the row's top?, depth).
pub fn mark_for(mark: &Mark, ix: usize, rows_len: usize) -> (bool, Option<(bool, usize)>) {
    match *mark {
        Mark::Into { row } => (row == ix, None),
        Mark::Line { boundary, depth } if boundary == ix => (false, Some((true, depth))),
        Mark::Line { boundary, depth } if boundary == rows_len && ix + 1 == rows_len => (false, Some((false, depth))),
        _ => (false, None),
    }
}

/// Wraps the row list: the empty area below the last row is `Pointer::Below`, and a release there ends the drag.
pub fn list_area(list: AnyElement, scroll: &en_editor::scroll::RowScroll, cx: &mut Context<Workspace>) -> Div {
    use gpui_kit::component::scroll::ScrollableElement as _;
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .vertical_scrollbar(scroll)
        .on_drag_move(cx.listener(|w, e: &DragMoveEvent<SidebarDrag>, _, cx| {
            if !e.bounds.contains(&e.event.position) {
                return;
            }
            let below = match w.sidebar_rows().len().checked_sub(1) {
                Some(last) => w.sidebar_list().bounds_for_item(last).is_some_and(|b| e.event.position.y > b.bottom()),
                None => true,
            };
            if below {
                let key = e.drag(cx).key.clone();
                w.sidebar_hover(&key, None, Pointer::Below, cx);
            }
        }))
        .on_drop(cx.listener(|w, _: &SidebarDrag, _, cx| w.sidebar_drop(None, cx)))
        .child(list)
}

/// Runs of consecutive indices, as ranges.
pub fn runs(ixs: impl IntoIterator<Item = usize>) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for i in ixs {
        match out.last_mut() {
            Some(r) if r.end == i => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// A 24 px icon button of the sidebar header: muted, ink and a wash on hover, the accent while `on`; `tip` on hover.
fn header_button(id: &'static str, icon: impl gpui_kit::assets::IconNamed, tip: impl Into<SharedString>, on: bool, p: Palette) -> Stateful<Div> {
    let (fg, bg, border) = (p.fg, p.bg, p.border);
    let tip: SharedString = tip.into();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_none()
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(if on { p.accent } else { p.muted })
        .hover(move |d| d.bg(border.opacity(0.6)).text_color(fg))
        .child(Icon::new(icon).size(px(14.)))
        .tooltip(move |_, cx| cx.new(|_| RowTip { text: tip.clone(), fg, bg, border, hidden: false }).into())
}

/// The ‹ › history buttons: dimmed to 0.35 when there is nowhere to go.
fn nav_button(id: &'static str, icon: IconName, tip: &'static str, enabled: bool, p: Palette) -> Stateful<Div> {
    let b = header_button(id, icon, tip, false, p);
    if enabled { b } else { b.opacity(0.35).cursor_default() }
}

/// One row: the tree/library toggle (while `LIBRARY_VIEW_SHOWN`) and ‹ › at the left; open file, open folder, expand all, collapse all and, in
/// the tree view, the counts button at the right. Every button says what it does on hover.
pub fn header(p: Palette, can_back: bool, can_fwd: bool, counts: Counts, cards: bool, cx: &mut Context<Workspace>) -> Div {
    let label = match counts {
        Counts::Off => "Counts: off",
        Counts::Headings => "Counts: headings",
        Counts::Words => "Counts: words",
    };
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.))
        .px_2()
        .h(px(34.))
        .children(crate::settings::LIBRARY_VIEW_SHOWN.then(|| {
            header_button("sidebar-view-toggle", IconName::BookOpen, if cards { "Show the file tree" } else { "Show the library" }, cards, p).on_click(cx.listener(|w, _, window, cx| {
                let _ = w.run_command("app::toggle_sidebar_view", window, cx);
            }))
        }))
        .child(nav_button("sidebar-back", IconName::ChevronLeft, "Back", can_back, p).on_click(cx.listener(|w, _, window, cx| w.go_back(window, cx))))
        .child(nav_button("sidebar-forward", IconName::ChevronRight, "Forward", can_fwd, p).on_click(cx.listener(|w, _, window, cx| w.go_forward(window, cx))))
        .child(div().flex_1())
        .child(header_button("sidebar-open-file", IconName::File, "Open a file\u{2026}", false, p).on_click(cx.listener(|w, _, window, cx| w.prompt_open_file(window, cx))))
        .child(header_button("sidebar-open-folder", IconName::FolderOpen, "Open a folder\u{2026}", false, p).on_click(cx.listener(|w, _, _, cx| w.prompt_open_folder(cx))))
        .child(header_button("sidebar-expand-all", IconName::ChevronsUpDown, "Expand all", false, p).on_click(cx.listener(|w, _, _, cx| w.expand_all(cx))))
        .child(header_button("sidebar-collapse-all", gpui_kit::assets::IconName::ChevronsDownUp, "Collapse all", false, p).on_click(cx.listener(|w, _, _, cx| w.collapse_all(cx))))
        .children((!cards).then(|| header_button("sidebar-counts", gpui_kit::assets::IconName::Hash, label, counts != Counts::Off, p).on_click(cx.listener(|w, _, _, cx| w.cycle_counts(cx)))))
}

/// The filter box.
pub fn filter_box(input: &Entity<InputState>) -> Div {
    div().debug_selector(|| "sidebar-filter".to_string()).key_context("SidebarFilter").flex_none().px_3().pb(px(4.)).child(Input::new(input).appearance(false).bordered(true).focus_bordered(true).prefix(Icon::new(IconName::Search).size(px(13.))))
}

/// The TODO chips: a wrapping row, one per keyword in use, with its count. A click toggles it.
pub fn chip_row(chips: &[Chip], on: &BTreeSet<String>, p: Palette, colors: &BTreeMap<String, Hsla>, cx: &mut Context<Workspace>) -> Div {
    let mut row = div().flex_none().flex().flex_row().flex_wrap().items_center().gap_1().px_3().pb_1();
    for (i, chip) in chips.iter().enumerate() {
        let is_on = on.contains(&chip.keyword);
        let colours = crate::theme::keyword_chip(&p, &chip.keyword, chip.done, colors);
        let kw = chip.keyword.clone();
        row = row.child(
            div()
                .id(("sidebar-chip", i))
                .debug_selector(move || format!("sidebar-chip-{i}"))
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .px(px(6.))
                .py(px(1.))
                .rounded_full()
                .border_1()
                .border_color(if is_on { p.accent } else { p.border })
                .bg(if is_on { p.accent.opacity(0.12) } else { p.fg.opacity(0.03) })
                .font_family(p.ui_font)
                .text_size(px(10.))
                .text_color(if is_on { p.fg } else { p.muted })
                .child(ring(chip.done, 9., colours.fg, p.bg))
                .child(chip.keyword.clone())
                .child(chip.count.to_string())
                .on_click(cx.listener(move |w, _, _, cx| w.toggle_chip(&kw, cx))),
        );
    }
    row
}

/// Shown instead of the list while there are no rows.
pub fn empty(text: String, p: Palette) -> Div {
    div().p_4().font_family(p.ui_font).italic().text_size(px(13.)).text_color(p.muted).child(text)
}

/// The disclosure arrow: its own press folds and goes no further.
fn disclosure(ix: usize, row: &Row, value: f32, p: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    if !row.has_children {
        return div().w(px(14.)).flex_none().into_any_element();
    }
    let fg = p.fg;
    div()
        .id(("sidebar-chevron", ix))
        .w(px(14.))
        .h(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(p.muted)
        .hover(move |d| d.text_color(fg))
        .child(Icon::new(IconName::ChevronRight).size(px(11.)).rotate(Radians(crate::motion::fx::chevron_angle(value))))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |w, _, _, cx| {
            cx.stop_propagation();
            w.toggle_row(ix, cx);
        }))
        .into_any_element()
}

/// The narrow dot at a row's right end, the twin of the editor's heading bullet: muted, shown on hover and on the
/// selected row; under the pointer it takes the accent and a halo. Its press goes no further.
fn narrow_icon(ix: usize, row: &Row, selected: bool, group: SharedString, p: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let tip = if matches!(row.kind, RowKind::File { .. }) { "Open whole file" } else { "Narrow" };
    let (fg, bg, border, muted, accent) = (p.fg, p.bg, p.border, p.muted, p.accent);
    let selector = format!("sidebar-narrow-{ix}");
    let dot_group = SharedString::from(format!("sidebar-narrow-dot-{ix}"));
    div()
        .id(("sidebar-narrow", ix))
        .debug_selector(move || selector.clone())
        .group(dot_group.clone())
        .size(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .opacity(if selected { 1. } else { 0. })
        .group_hover(group, |s| s.opacity(1.))
        .hover(move |d| d.bg(accent.opacity(0.22)))
        .child(div().size(px(8.)).rounded_full().bg(muted.opacity(0.7)).group_hover(dot_group, move |s| s.bg(accent)))
        .tooltip(move |_, cx| {
            cx.new(|_| RowTip { text: tip.into(), fg, bg, border, hidden: false }).into()
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |w, _, window, cx| {
            cx.stop_propagation();
            w.narrow_row(ix, window, cx);
        }))
        .into_any_element()
}

/// What `row_el` needs to know about the moment.
pub struct RowCtx {
    pub p: Palette,
    /// Keyword colours of the `todo_faces` setting.
    pub colors: std::rc::Rc<BTreeMap<String, Hsla>>,
    pub selected: bool,
    /// The row is the active tab's file.
    pub current: bool,
    /// Chevron turn, 0 closed .. 1 open (a tween's value mid-fold).
    pub chevron: f32,
    /// Share of the row's height shown, 1 when at rest.
    pub factor: f32,
    /// A press and a move may carry this row (heading rows, no filter).
    pub draggable: bool,
    /// This row is the one being carried: drawn at 0.4 opacity.
    pub lifted: bool,
    /// Drop-into mark: an accent wash.
    pub into: bool,
    /// Insertion line: (at the row's top, else its bottom, depth).
    pub line: Option<(bool, usize)>,
    /// The mark above is fading in under this key.
    pub mark_in: Option<usize>,
    /// The mark just left, fading out: (wash, line, key).
    pub mark_out: Option<(bool, Option<(bool, usize)>, usize)>,
}

/// A row's name colour: its own colour when it has one, else the kind's usual one.
pub fn label_colour(row: &Row, current: bool, p: &Palette) -> Hsla {
    if let Some(c) = row.style.and_then(|s| s.color) {
        return crate::item_style::resolve_color(c, p);
    }
    match &row.kind {
        RowKind::Folder { top: true, .. } => p.accent,
        RowKind::Folder { .. } | RowKind::Heading { .. } => p.muted,
        RowKind::File { .. } => if current { p.fg } else { p.muted },
    }
}

/// One sidebar row: chevron, label with an ellipsis, hover and selection washes, a tooltip with the full label.
pub fn row_el(ix: usize, row: &Row, c: RowCtx, cx: &mut Context<Workspace>) -> AnyElement {
    let p = c.p;
    let label: SharedString = display_label(&row.label).into();
    let text = match row.kind {
        RowKind::Folder { top: true, .. } => SharedString::from(label.to_uppercase()),
        _ => label.clone(),
    };
    let (size, weight) = match &row.kind {
        RowKind::Folder { top: true, .. } => (px(10.5), FontWeight::MEDIUM),
        RowKind::Folder { .. } => (px(12.), FontWeight::NORMAL),
        RowKind::File { .. } => (px(12.5), FontWeight::NORMAL),
        RowKind::Heading { .. } => (px(11.), FontWeight::NORMAL),
    };
    let colour = label_colour(row, c.current, &p);
    // The label's laid-out width, so the tooltip shows only when the ellipsis has cut the label.
    let room: Rc<Cell<Option<Pixels>>> = Rc::new(Cell::new(None));
    let room_w = room.clone();
    let l = div()
        .relative()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .font_family(p.ui_font)
        .font_weight(weight)
        .text_size(size)
        .text_color(colour)
        .child(text.clone())
        .child(canvas(move |b, _, _| room_w.set(Some(b.size.width)), |_, _, _, _| {}).absolute().size_full());
    let chip = match &row.kind {
        RowKind::Heading { todo: Some(k), .. } => {
            let done = org_core::Defaults::default().todo.iter().any(|s| s.done.contains(k));
            let ch = crate::theme::keyword_chip(&p, k, done, &c.colors);
            Some(
                div()
                    .flex_none()
                    .px(px(4.))
                    .rounded(px(3.))
                    .text_size(px(9.))
                    .bg(ch.bg)
                    .text_color(ch.fg)
                    .child(k.clone()),
            )
        }
        _ => None,
    };
    let (tip_fg, tip_bg, tip_border) = (p.fg, p.bg, p.border);
    let text_font = p.ui_font;
    let tip = label;
    let selector = format!("sidebar-row-{ix}");
    let accent = p.accent;
    let hover = p.border.opacity(0.5);
    let group: SharedString = format!("sidebar-row-g-{ix}").into();
    let mut el = div()
        .id(("sidebar-row", ix))
        .group(group.clone())
        .debug_selector(move || selector.clone())
        .relative()
        .w_full()
        .h(px(ROW_H))
        .flex_none()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .pl(px(row_indent(row.depth)))
        .pr_3()
        .py(px(3.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .tooltip(move |window, cx| {
            let mut f = font(SharedString::from(text_font));
            f.weight = weight;
            let run = TextRun { len: text.len(), font: f, color: tip_fg, background_color: None, underline: None, strikethrough: None };
            let need = window.text_system().shape_line(text.clone(), size, &[run], None).width;
            let hidden = room.get().is_some_and(|r| need <= r + px(0.5));
            let text = tip.clone();
            cx.new(|_| RowTip { text, fg: tip_fg, bg: tip_bg, border: tip_border, hidden }).into()
        });
    if matches!(row.kind, RowKind::Folder { top: true, .. }) && ix > 0 {
        el = el.mt_2();
    }
    if c.selected {
        el = el.bg(p.border.opacity(0.35));
    }
    if c.current {
        el = el.child(div().absolute().left(px(0.)).top(px(4.)).w(px(2.)).h(px(14.)).bg(accent));
    }
    if c.lifted {
        el = el.opacity(0.4);
    }
    for el_mark in crate::sidebar_motion::mark_els(&c, accent, cx) {
        el = el.child(el_mark);
    }
    if c.draggable {
        let title: SharedString = display_label(&row.label).into();
        let key = row.key.clone();
        let view = cx.entity();
        el = el.on_drag(SidebarDrag { key, title }, move |d, offset, window, cx| {
            let (key, title, at) = (d.key.clone(), d.title.clone(), window.mouse_position());
            view.update(cx, |w, cx| {
                if w.sidebar_drag_start(&key, cx) {
                    w.drag_ghost_begin(title, at, offset, cx);
                }
            });
            // The ghost is drawn by the workspace, so that it can lag on a spring.
            cx.new(|_| Empty)
        });
    }
    el = el
        .on_drag_move(cx.listener(move |w, e: &DragMoveEvent<SidebarDrag>, _, cx| {
            if e.bounds.contains(&e.event.position) && e.bounds.size.height > px(0.) {
                let frac = (e.event.position.y - e.bounds.origin.y) / e.bounds.size.height;
                let key = e.drag(cx).key.clone();
                w.sidebar_hover(&key, Some(ix), Pointer::Row { index: ix, frac }, cx);
            }
        }))
        .on_drop(cx.listener(move |w, _: &SidebarDrag, _, cx| w.sidebar_drop(Some(ix), cx)));
    let icon = (!matches!(row.kind, RowKind::Folder { .. })).then(|| narrow_icon(ix, row, c.selected, group, p, cx));
    let el = el
        .on_click(cx.listener(move |w, _, window, cx| w.click_row(ix, window, cx)))
        .on_mouse_down(MouseButton::Right, cx.listener(move |w, e: &MouseDownEvent, window, cx| w.open_row_menu(ix, e.position, window, cx)))
        .child(disclosure(ix, row, c.chevron, p, cx))
        .children(row.style.and_then(|s| match row.kind {
            // A colour-only heading has no default glyph.
            RowKind::Heading { .. } if s.icon.is_none() => None,
            _ => Some(glyph(&s, matches!(row.kind, RowKind::Folder { .. }), 13., &p)),
        }))
        .child(l)
        .children(chip)
        .children(row.count.map(|n| {
            div().flex_none().font_family(p.ui_font).text_size(px(10.)).text_color(p.muted).child(n.to_string())
        }))
        .children(icon)
        .into_any_element();
    // Children grow from nothing or shrink away: height clipped and faded by the share shown.
    if c.factor < 1. {
        div()
            .w_full()
            .flex_none()
            .h(px(fold_anim::row_px(ROW_H, c.factor)))
            .overflow_hidden()
            .opacity(c.factor)
            .child(el)
            .into_any_element()
    } else {
        el
    }
}

/// Hover tooltip carrying a sidebar row's full label; `hidden` (the label fits) draws nothing, so the tip never
/// covers a row that already shows all of itself.
struct RowTip {
    text: SharedString,
    fg: Hsla,
    bg: Hsla,
    border: Hsla,
    hidden: bool,
}

impl Render for RowTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.hidden {
            return div();
        }
        div()
            .max_w(px(480.))
            .px_2()
            .py_1()
            .text_size(px(12.))
            .bg(self.bg)
            .text_color(self.fg)
            .border_1()
            .border_color(self.border)
            .rounded(px(4.))
            .child(self.text.clone())
    }
}

/// A file or folder's own glyph, in its colour (or the muted one).
pub(crate) fn glyph(s: &crate::item_style::ItemStyle, folder: bool, size: f32, p: &crate::theme::Palette) -> impl IntoElement + use<> {
    let color = s.color.map(|c| crate::item_style::resolve_color(c, p)).unwrap_or(p.muted);
    Icon::new(crate::item_style::row_glyph(s, folder)).size(px(size)).text_color(color).flex_none()
}
