//! The Telescope overlay (view): a query box, a results column and a footer, drawn over the whole window.
//! Plan 3 Task 11a fills the Text source; the preview pane (11b) and the other sources (11c) come later.
use gpui_kit::component::scroll::ScrollableElement as _;
use crate::commands::search as act;
use crate::mb_motion::{note, Cascade};
use crate::motion::tokens::{DROP_PX, ROW_RISE_PX, STAGGER_MAX_ROWS};
use crate::motion::{fx, Level, Motion};
use crate::search_ui::{
    DEBOUNCE_MS, FADE_MS, ROW_H, ResultRow, SearchSource, Target, footer, step,
};
use crate::search_sources::{Feed, TabInfo, answer, file_items, heading_items, tab_items};
use crate::theme::Palette;
use gpui_kit::prelude::FluentBuilder as _;
use crate::workspace::{JumpTo, Workspace};
use org_core::{Defaults, Document, Startup};
use org_view::InitialFold;
use en_editor::OrgEditor;
use en_search::orderless::Mark;
use en_search::text::{Corpus, Hit, LIMIT, query};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub struct SearchOverlay {
    ws: WeakEntity<Workspace>,
    source: SearchSource,
    input: Entity<InputState>,
    /// Shared with the list's row builder each render: a pointer copy, not a copy of every row.
    rows: std::rc::Rc<Vec<ResultRow>>,
    selected: usize,
    /// Bumped by every change to the query; an answer carrying an older one is dropped.
    generation: u64,
    /// The query the current rows answer has been given for.
    settled: bool,
    list: UniformListScrollHandle,
    serial: usize,
    preview: Option<Entity<OrgEditor>>,
    preview_parses: usize,
    /// Bumped by every change of the previewed row; a parse carrying an older one is dropped.
    preview_gen: u64,
    /// What the current source answers from.
    feed: Feed,
    /// Motion (paint only): the effect-key ledger and the cascade of a source's first answer.
    fx_keys: Vec<String>,
    cascade: Cascade,
    cascade_pending: bool,
    _sub: Subscription,
}

impl SearchOverlay {
    fn new(
        ws: WeakEntity<Workspace>,
        source: SearchSource,
        serial: usize,
        feed: Feed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(source.label()));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.requery(None, cx);
            }
        });
        input.update(cx, |s, cx| s.focus(window, cx));
        let mut fx_keys = Vec::new();
        if Motion::level(cx) != Level::Off {
            note(&mut fx_keys, format!("overlay-fade:{serial}"));
            note(&mut fx_keys, format!("overlay-drop:{serial}"));
        }
        SearchOverlay {
            ws,
            source,
            input,
            rows: Default::default(),
            selected: 0,
            generation: 0,
            settled: false,
            list: UniformListScrollHandle::new(),
            serial,
            preview: None,
            preview_parses: 0,
            preview_gen: 0,
            feed,
            fx_keys,
            cascade: Cascade::default(),
            cascade_pending: true,
            _sub: sub,
        }
    }

    pub fn source(&self) -> SearchSource {
        self.source
    }

    /// The read-only preview of the selected row's file, once parsed.
    pub fn preview(&self) -> Option<&Entity<OrgEditor>> {
        self.preview.as_ref()
    }

    /// How many files the preview has parsed so far (the same file is kept, not parsed again).
    pub fn preview_parses(&self) -> usize {
        self.preview_parses
    }

    /// The text in the query box.
    pub fn query(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    pub fn rows(&self) -> &[ResultRow] {
        &self.rows
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Keys of the effects the overlay started (each once).
    pub fn motion_keys(&self) -> Vec<String> {
        self.fx_keys.clone()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Stores an answer unless a newer query has been made since; true when it was stored.
    pub fn apply_result(
        &mut self,
        gen_: u64,
        rows: Vec<ResultRow>,
        cx: &mut Context<Self>,
    ) -> bool {
        if gen_ != self.generation {
            return false;
        }
        if self.cascade_pending && !rows.is_empty() && Motion::level(cx) != Level::Off {
            // The first answer of an open or a source change fades its first rows in; later queries do not.
            self.cascade_pending = false;
            self.cascade.restart(cx.background_executor().now());
            for ix in 0..rows.len().min(STAGGER_MAX_ROWS) {
                self.cascade.row_started(ix);
                note(&mut self.fx_keys, format!("search-row:{}:{}:{ix}", self.serial, self.cascade.epoch()));
            }
        }
        self.rows = std::rc::Rc::new(rows);
        self.selected = 0;
        self.settled = true;
        self.list.scroll_to_item(0, ScrollStrategy::Nearest);
        self.update_preview(cx);
        cx.notify();
        true
    }

    /// The status or empty line shown instead of rows, if any.
    pub fn notice(&self, cx: &App) -> Option<String> {
        let ws = self.ws.upgrade()?;
        let ws = ws.read(cx);
        if self.source != SearchSource::Text {
            if matches!(self.source, SearchSource::Headings | SearchSource::Files)
                && ws.index().is_none()
            {
                let s = ws.index_status();
                return Some(if s.is_empty() {
                    "Indexing files\u{2026}".to_string()
                } else {
                    s.to_string()
                });
            }
            return (self.settled && self.rows.is_empty())
                .then(|| self.source.empty_message().to_string());
        }
        if ws.corpus().is_none() {
            let s = ws.corpus_status();
            return Some(if s.is_empty() {
                "Reading files for search\u{2026}".to_string()
            } else {
                s.to_string()
            });
        }
        let typed = !self.input.read(cx).value().trim().is_empty();
        (typed && self.settled && self.rows.is_empty())
            .then(|| self.source.empty_message().to_string())
    }

    /// Debounced, off-thread query of the current source. `feed` replaces what the source answers from
    /// (given when the Workspace is being updated and cannot be read from here).
    pub(crate) fn requery(&mut self, feed: Option<Feed>, cx: &mut Context<Self>) {
        if let Some(f) = feed {
            self.feed = f;
        }
        self.generation += 1;
        self.settled = false;
        let gen_ = self.generation;
        let q = self.input.read(cx).value().to_string();
        let source = self.source;
        if source == SearchSource::Text && q.trim().is_empty() {
            self.rows = Default::default();
            self.selected = 0;
            self.update_preview(cx);
            cx.notify();
            return;
        }
        let feed = self.feed.clone();
        if source == SearchSource::Text && feed.corpus.is_none() {
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(DEBOUNCE_MS))
                .await;
            if this.update(cx, |t, _| t.generation != gen_).unwrap_or(true) {
                return;
            }
            if source == SearchSource::Text {
                let Some(corpus) = feed.corpus else { return };
                let hits = cx
                    .background_spawn(async move { query(&corpus, &q, LIMIT) })
                    .await;
                this.update(cx, |t, cx| {
                    if t.generation != gen_ {
                        return;
                    }
                    let rows = match t.ws.upgrade() {
                        Some(w) => w.read(cx).text_rows(&hits),
                        None => Vec::new(),
                    };
                    t.apply_result(gen_, rows, cx);
                })
                .ok();
            } else {
                let rows = cx
                    .background_spawn(async move {
                        answer(source, &feed.items, &q, feed.history.as_ref())
                    })
                    .await;
                this.update(cx, |t, cx| {
                    t.apply_result(gen_, rows, cx);
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Switches to `s` (answering from `feed`), keeping the query.
    pub(crate) fn show_source_with(
        &mut self,
        s: SearchSource,
        feed: Feed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.source = s;
        self.cascade_pending = true;
        self.requery(Some(feed), cx);
        self.input.update(cx, |i, cx| i.focus(window, cx));
    }

    /// Like `show_source_with`, building the feed from the Workspace (for callers outside its update).
    fn show_source(&mut self, s: SearchSource, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.ws.upgrade() else { return };
        let feed = ws.read(cx).search_feed(s, cx);
        self.show_source_with(s, feed, window, cx);
    }

    /// What can be searched, in sight: the four sources as small tabs, the current one lit. A click switches (Tab
    /// still cycles).
    fn source_tabs(&self, p: &crate::theme::Palette, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex_none().flex().items_center().gap(px(2.)).p(px(2.)).rounded(px(7.)).bg(p.track);
        for (i, s) in SearchSource::ALL.into_iter().enumerate() {
            let on = s == self.source;
            let label = s.label();
            let hover = p.fg;
            row = row.child(
                div()
                    .id(("search-source", i))
                    .debug_selector(move || format!("search-source-{label}"))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(5.))
                    .text_size(px(11.5))
                    .font_weight(if on { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                    .text_color(if on { p.fg } else { p.muted })
                    .when(on, |d| d.bg(p.bg).shadow_sm())
                    .when(!on, |d| d.cursor_pointer().hover(move |d| d.text_color(hover)))
                    .child(label)
                    .on_click(cx.listener(move |t, _, window, cx| t.show_source(s, window, cx))),
            );
        }
        row
    }

    fn move_by(&mut self, by: isize, cx: &mut Context<Self>) {
        self.selected = step(self.selected, self.rows.len(), by);
        self.list
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        self.update_preview(cx);
        cx.notify();
    }

    /// The file, point and marks the selected row previews: the match, the heading, the file's start or the
    /// tab's point.
    fn preview_target(&self, cx: &App) -> Option<(PathBuf, usize, Vec<Range<usize>>)> {
        match self.rows.get(self.selected)?.target.clone() {
            Target::Point {
                path,
                offset,
                marks,
            } => Some((path, offset, marks)),
            Target::Heading { path, offset } => Some((path, offset, Vec::new())),
            Target::File(path) => Some((path, 0, Vec::new())),
            Target::Tab(ix) => {
                let t = self.ws.upgrade()?.read(cx).tab_infos(cx).into_iter().nth(ix)?;
                Some((t.path?, t.point, Vec::new()))
            }
        }
    }

    /// Shows the selected row's file at its match: the kept preview when the file is the same, else a fresh
    /// parse of the corpus text on a background thread.
    fn update_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_gen += 1;
        let gen_ = self.preview_gen;
        let Some((path, offset, marks)) = self.preview_target(cx) else {
            self.preview = None;
            return;
        };
        if let Some(p) = self.preview.clone() {
            if p.read(cx).path(cx) == Some(&path) {
                p.update(cx, |e, cx| {
                    e.set_marks(marks, cx);
                    e.reveal_point(offset, 1.0 / 3.0, cx);
                });
                return;
            }
        }
        let Some(ws) = self.ws.upgrade() else { return };
        let (corpus, root) = {
            let w = ws.read(cx);
            (w.corpus().cloned(), w.root().to_path_buf())
        };
        let (Some(corpus), Ok(rel)) = (corpus, path.strip_prefix(&root).map(|r| r.to_path_buf()))
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let doc = cx
                .background_spawn(async move {
                    let text = corpus.text(&rel)?.to_string();
                    Some(Document::parse(text, &Defaults::default()))
                })
                .await;
            this.update(cx, |t, cx| {
                let Some(doc) = doc else { return };
                if t.preview_gen != gen_ {
                    return;
                }
                let Some(ws) = t.ws.upgrade() else { return };
                let (theme, opts, color, caret) = {
                    let w = ws.read(cx);
                    (w.editor_theme_now(), w.display_options(), w.palette().selection, w.settings().cursor_style)
                };
                let ed = cx.new(|cx| {
                    let mut e = OrgEditor::new(
                        doc,
                        Some(path),
                        InitialFold::Startup(Startup::Overview),
                        theme,
                        cx,
                    );
                    e.set_display(opts, cx);
                    e.set_caret_style(caret, cx);
                    e.set_mark_color(color, cx);
                    e.set_marks(marks, cx);
                    e.reveal_point(offset, 1.0 / 3.0, cx);
                    e
                });
                t.preview = Some(ed);
                t.preview_parses += 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Enter: closes the overlay and opens the selected row at its place.
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        let target = row.target.clone();
        self.ws
            .update(cx, |w, cx| match target {
                Target::Point { path, offset, .. } => {
                    w.close_search(window, cx);
                    w.open_at(&path, JumpTo::Point(offset), window, cx);
                }
                Target::Heading { path, offset } => {
                    w.close_search(window, cx);
                    w.open_at(&path, JumpTo::Heading(offset), window, cx);
                }
                Target::File(path) => {
                    w.close_search(window, cx);
                    w.open_file(&path, window, cx);
                }
                Target::Tab(ix) => {
                    w.close_search(window, cx);
                    w.switch_to_tab(ix, window, cx);
                }
            })
            .ok();
    }

    fn marked(
        text: &str,
        marks: &[Mark],
        p: Palette,
        by_component: bool,
        window: &Window,
    ) -> StyledText {
        let style = |component: u8| HighlightStyle {
            color: Some(if by_component {
                p.match_colors[component as usize % p.match_colors.len()]
            } else {
                p.accent
            }),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let ranges: Vec<(Range<usize>, HighlightStyle)> = marks
            .iter()
            .filter(|m| {
                m.range.end <= text.len()
                    && text.is_char_boundary(m.range.start)
                    && text.is_char_boundary(m.range.end)
            })
            .map(|m| (m.range.clone(), style(m.component)))
            .collect();
        StyledText::new(text.to_string()).with_default_highlights(&window.text_style(), ranges)
    }
}

impl Render for SearchOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (p, preset) = match self.ws.upgrade() {
            Some(w) => {
                let w = w.read(cx);
                (w.palette(), w.preset())
            }
            None => return div().into_any_element(),
        };
        let size = window.viewport_size();
        let (w, h) = (f32::from(size.width) * 0.8, f32::from(size.height) * 0.72);
        let top = px(f32::from(size.height) * 0.09);
        // An empty text search says what to do rather than showing two blank panes.
        let idle = self.source == SearchSource::Text && self.rows.is_empty() && self.input.read(cx).value().trim().is_empty();
        let notice = self.notice(cx).or_else(|| idle.then(|| "Type to search the text of every file".to_string()));
        let count = self.rows.len();
        let selected = self.selected;
        let rows = self.rows.clone();
        let by_component = self.source != SearchSource::Text;
        let view = cx.entity();
        let (serial, epoch) = (self.serial, self.cascade.epoch());
        let cascade_until = self.cascade.until();
        let list = match notice {
            Some(n) => div()
                .px_4()
                .py_3()
                .text_color(p.muted)
                .child(n)
                .into_any_element(),
            None => uniform_list("search-rows", count, move |range, window, cx| {
                let cascading = cascade_until.is_some_and(|u| cx.background_executor().now() < u);
                range
                    .filter_map(|ix| {
                        let row = rows.get(ix)?;
                        let on = ix == selected;
                        let view = view.clone();
                        let el = div()
                                .id(("search-row", ix))
                                .h(px(ROW_H))
                                .px_4()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .cursor_pointer()
                                .bg(if on { p.selection } else { p.bg_alt })
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |t, cx| {
                                        t.selected = ix;
                                        t.update_preview(cx);
                                        cx.notify();
                                    });
                                })
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .text_color(p.fg)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(SearchOverlay::marked(
                                            &row.line1,
                                            &row.line1_marks,
                                            p,
                                            by_component,
                                            window,
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(p.muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(SearchOverlay::marked(
                                            &row.line2,
                                            &row.line2_marks,
                                            p,
                                            by_component,
                                            window,
                                        )),
                                )
                                .into_any_element();
                        Some(if cascading && ix < STAGGER_MAX_ROWS {
                            fx::rise_in(el, SharedString::from(format!("search-row:{serial}:{epoch}:{ix}")), ROW_RISE_PX, fx::cascade_delay(ix), cx)
                        } else {
                            el
                        })
                    })
                    .collect()
            })
            .track_scroll(&self.list)
            .size_full()
            .into_any_element(),
        };
        let dialog = div()
            .w(px(w))
            .h(px(h))
            .flex()
            .flex_col()
            .bg(p.bg_alt)
            .text_color(p.fg)
            .border_1()
            .border_color(p.border)
            .rounded(px(10.))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px_4()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .border_b_1()
                    .border_color(p.border)
                    .child(gpui_kit::component::Icon::new(gpui_kit::component::IconName::Search).size(px(15.)).text_color(p.muted).flex_none())
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.input)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false),
                        ),
                    )
                    .child(self.source_tabs(&p, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(div().relative().w(relative(0.46)).h_full().child(list).vertical_scrollbar(&self.list))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .border_l_1()
                            .border_color(p.border)
                            .children(self.preview.clone()),
                    ),
            )
            .child(
                div()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(p.border)
                    .text_size(px(10.5))
                    .text_color(p.muted)
                    .child(footer(preset)),
            );
        let dialog = fx::drop_in(dialog, SharedString::from(format!("overlay-drop:{}", self.serial)), DROP_PX, cx);
        let ws = self.ws.clone();
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .occlude()
            .bg(p.bg.opacity(0.55))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                ws.update(cx, |w, cx| w.close_search(window, cx)).ok();
            })
            .child(
                div()
                    .id("search-overlay")
                    .key_context("SearchOverlay")
                    .on_action(cx.listener(|t, _: &act::Next, _, cx| t.move_by(1, cx)))
                    .on_action(cx.listener(|t, _: &act::Prev, _, cx| t.move_by(-1, cx)))
                    .on_action(cx.listener(|t, _: &act::Open, window, cx| t.open_selected(window, cx)))
                    .on_action(cx.listener(|t, _: &act::NextSource, window, cx| {
                        let s = t.source.next();
                        t.show_source(s, window, cx)
                    }))
                    .on_action(cx.listener(|t, _: &act::PrevSource, window, cx| {
                        let s = t.source.prev();
                        t.show_source(s, window, cx)
                    }))
                    .on_action(cx.listener(|t, _: &act::Close, window, cx| {
                        t.ws.update(cx, |w, cx| w.close_search(window, cx)).ok();
                    }))
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pt(top)
                    .child(dialog),
            )
            .with_animation(
                ("overlay-fade", self.serial),
                Animation::new(Duration::from_millis(FADE_MS)),
                |d, delta| d.opacity(delta),
            )
            .into_any_element()
    }
}

impl Workspace {
    /// Opens the Telescope overlay on `s` (or switches an open one to it) and focuses its query box.
    pub fn open_search(&mut self, s: SearchSource, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(o) = self.search.clone() {
            let feed = self.search_feed(s, cx);
            o.update(cx, |o, cx| o.show_source_with(s, feed, window, cx));
            return;
        }
        self.search_prior = window.focused(cx);
        let ws = cx.entity().downgrade();
        self.search_serial += 1;
        let serial = self.search_serial;
        let feed = self.search_feed(s, cx);
        let o = cx.new(|cx| SearchOverlay::new(ws, s, serial, feed, window, cx));
        o.update(cx, |o, cx| o.requery(None, cx));
        self.search = Some(o);
        cx.notify();
    }

    /// Closes the overlay and gives focus back to what had it.
    pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.take().is_none() {
            return;
        }
        match self.search_prior.take() {
            Some(h) => h.focus(window, cx),
            None => self.focus_workspace(window, cx),
        }
        cx.notify();
    }

    pub fn search_overlay(&self) -> Option<&Entity<SearchOverlay>> {
        self.search.as_ref()
    }

    /// What source `s` answers from now: the corpus, or its items (built here, off no thread: they are the
    /// index's headings or files, or the open tabs).
    pub(crate) fn search_feed(&self, s: SearchSource, cx: &App) -> Feed {
        let items = match s {
            SearchSource::Text => Vec::new(),
            SearchSource::Headings => self.index().map(heading_items).unwrap_or_default(),
            SearchSource::Files => self.index().map(file_items).unwrap_or_default(),
            SearchSource::Tabs => tab_items(self, cx),
        };
        Feed {
            corpus: self.corpus().cloned(),
            items: Arc::new(items),
            history: self.histories().get("file").cloned(),
        }
    }

    /// The index or the corpus changed: an open overlay answers again from fresh items.
    pub(crate) fn refresh_search(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.search.clone() {
            let s = o.read(cx).source();
            let feed = self.search_feed(s, cx);
            o.update(cx, |o, cx| o.requery(Some(feed), cx));
        }
    }

    /// A finished corpus build: an open overlay answers its pending query.
    pub(crate) fn search_corpus_ready(&mut self, _corpus: Arc<Corpus>, cx: &mut Context<Self>) {
        self.refresh_search(cx);
    }

    /// The open tabs, in open order.
    pub(crate) fn tab_infos(&self, cx: &App) -> Vec<TabInfo> {
        self.live(cx)
            .iter()
            .map(|p| {
                let p = p.read(cx);
                let ed = p.editor().map(|e| e.read(cx));
                TabInfo {
                    title: p.label(cx),
                    path: p.path().map(|x| x.to_path_buf()),
                    narrowed: ed.is_some_and(|e| e.view().narrowed().is_some()),
                    point: ed.map_or(0, |e| e.point()),
                }
            })
            .collect()
    }

    /// Result rows of the Text source: the file title, then the hit's outline path, over the excerpt.
    pub(crate) fn text_rows(&self, hits: &[Hit]) -> Vec<ResultRow> {
        hits.iter()
            .map(|h| {
                let olpath = h.heading.and_then(|off| {
                    self.index()?
                        .files
                        .get(&h.rel)?
                        .headings
                        .iter()
                        .find(|e| e.offset == off)
                        .map(|e| e.olpath.join(" / "))
                });
                let line1 = match olpath {
                    Some(o) if !o.is_empty() => format!("{} \u{b7} {}", h.title, o),
                    _ => h.title.clone(),
                };
                let offset = h.words.first().map_or(h.paragraph.start, |w| w.start);
                ResultRow {
                    line1,
                    line1_marks: Vec::new(),
                    line2: h.excerpt.clone(),
                    line2_marks: h
                        .excerpt_marks
                        .iter()
                        .map(|r| Mark {
                            range: r.clone(),
                            component: 0,
                        })
                        .collect(),
                    target: Target::Point {
                        path: self.root().join(&h.rel),
                        offset,
                        marks: h.words.clone(),
                    },
                }
            })
            .collect()
    }
}
