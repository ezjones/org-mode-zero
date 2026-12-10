use crate::actions::*;
use crate::row::{DrawnRow, RowElement, Sinks};
use crate::theme::EditorTheme;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::buffer::{map_view_point, Buffer, BufferEvent, Change};
use crate::edit::EditKind;
use crate::heading_drag::{mark_el, DragGhost, HeadingDrag};
use org_core::{heading_index_at, Defaults, Document, Moved, Splice, TodoHow};
use org_view::{DisplayOptions, Face, InitialFold, LineKind, Lines, RowsChange, Styler, View};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum EditorEvent {
    PointMoved { heading: Option<usize> },
    ViewChanged,
    Edited { version: u64 },
    /// Follows each `Edited`: what the edit that made text `version` re-scanned, relative to the text of
    /// `version - 1` (events arrive after the update, when the document may be further on).
    Reparsed { version: u64, reparse: org_core::Reparse },
    Message(String),
    /// Change the TODO state of heading `heading` (index into the outline) as `how` says; the app applies it.
    Todo { heading: usize, how: org_core::TodoHow },
    /// `set-file-todo-keywords`: the app asks for the file's `#+TODO` line and applies it.
    EditTodoKeywords,
    /// An outline command changed the text or the headings' places (the sidebar follows at once).
    OutlineChanged,
    /// `org-refile`: the app asks where heading `heading` (an index into the outline) goes.
    Refile { heading: usize },
    /// Capture role: `C-c C-c` finishes the capture (the app runs `capture::finalize`).
    CaptureFinalize,
    /// Capture role: `C-c C-w` refiles the capture (the app runs `capture::refile`).
    CaptureRefile,
    /// `org-open-at-point`: the app follows the link whose target text is `target`.
    FollowLink { target: String },
    /// The link under the mouse changed: `target` as in `FollowLink` (`None`: on no link), `anchor` the
    /// bottom left of the link's start in window coordinates.
    LinkHover { target: Option<String>, anchor: Point<Pixels> },
    /// Ask for a date for `purpose`; the answer carries `version` and `at` (plan 6).
    AskDate { purpose: DatePurpose, version: u64, at: usize },
    /// Ask for a priority letter for heading `heading` (plan 6).
    AskPriority { heading: usize, version: u64 },
    /// Ask for a table size `CxR` (plan 6).
    AskTableSize { version: u64, at: usize },
    /// A bullet press became a drag of heading `heading` (an index into the outline) of the text at `version`.
    HeadingDragStart { heading: usize, version: u64 },
    /// A heading drag (from any view) is over heading row `row`, `frac` of the way down it (0 top, 1 bottom).
    HeadingHover { row: usize, frac: f32 },
    /// A heading drag was released over heading row `row`.
    HeadingDrop { row: usize },
}

/// `frac` is a pointer's place within a row of non-zero height: never NaN.
impl Eq for EditorEvent {}

/// What a date prompt is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatePurpose {
    Insert { active: bool },
    Schedule,
    Deadline,
}

/// The list overdraw above and below the viewport.
const OVERDRAW: f32 = 400.;

/// Default column width, the least side margin and the top/bottom padding (ezwrite's measure).
pub const DEFAULT_MEASURE_PX: f32 = 667.;
/// Alpha of the ink outside the caret's paragraph while the zen fade is on.
pub const FADE_ALPHA: f32 = 0.35;
pub const MIN_MARGIN: f32 = 34.;
const VERTICAL_PAD: f32 = 8.;

/// The width text wraps at in a pane `pane_w` wide.
pub fn wrap_width(pane_w: f32, measure: f32) -> f32 {
    (pane_w - 2. * MIN_MARGIN).clamp(0., measure)
}

/// The margin on each side of the column.
pub fn side_pad(pane_w: f32, measure: f32) -> f32 {
    ((pane_w - wrap_width(pane_w, measure)) / 2.).max(MIN_MARGIN)
}

/// Where another view's point `p` lands: `map_view_point`, except that a move (a removal and an insert)
/// takes a point in the removed subtree along with it.
fn moved_point(splices: &[Splice], moved: &[Moved], p: usize) -> usize {
    if moved.is_empty() {
        return map_view_point(splices, p);
    }
    let removal = splices.iter().find(|s| s.insert.is_empty() && (s.from..s.to).contains(&p));
    match (removal, splices.iter().find(|s| !s.insert.is_empty())) {
        (Some(out), Some(ins)) => {
            let at = if ins.from >= out.to { ins.from - (out.to - out.from) } else { ins.from };
            let lead = ins.insert.len() - ins.insert.trim_start_matches(['\r', '\n']).len();
            at + lead + (p - out.from)
        }
        _ => org_core::map_offset(splices, p),
    }
}

/// A saved place in the editor: point, folds/narrowing and the list's scroll position (consult's restore).
#[derive(Debug, Clone, PartialEq)]
pub struct ViewState {
    /// The buffer's version when it was taken: `view` is only good for that text.
    pub(crate) version: u64,
    point: usize,
    pub(crate) view: View,
    scroll: ListOffset,
}

/// A view of `b`'s text from one made for an older text: folds by heading index, no narrowing.
fn rebuilt(old: &View, b: &Buffer) -> View {
    View::new(b.document(), b.lines(), InitialFold::Remembered(old.remember()))
}

/// Timer step of the blink and the glide (about 60 Hz); repaints only when the caret's look changes.
const TICK_MS: u64 = 16;

/// A heading's own icon and colour, as the host resolved them from its drawer.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadingMark {
    pub icon: Option<gpui_kit::assets::IconName>,
    pub color: Option<Hsla>,
}

/// Maps a heading's `:ICON:` and `:COLOR:` values to its mark; `None` when neither is known.
pub type HeadingMarks = Rc<dyn Fn(Option<&str>, Option<&str>) -> Option<HeadingMark>>;

pub struct OrgEditor {
    heading_marks: Option<HeadingMarks>,
    /// Raw range of the link last reported under the mouse.
    pub(crate) hover_link: Option<std::ops::Range<usize>>,
    /// The file: text, line table, undo history and facts. Everything below is this view's own.
    pub(crate) buffer: Entity<Buffer>,
    pub(crate) view: View,
    pub(crate) styler: Styler,
    pub(crate) list: ListState,
    fx_hook: Option<crate::fold_fx::FoldFxHook>,
    fold_fx: Option<crate::fold_fx::PendingFx>,
    fx_serial: u64,
    /// The first row on screen and how many rows fit, read in `render` (the list is borrowed while rows build).
    fx_rows: Option<(usize, usize)>,
    fx_log: Vec<crate::fold_fx::FxLog>,
    list_hook: Option<crate::list_fx::ListFxHook>,
    list_log: Vec<crate::list_fx::ListFxReq>,
    list_fx: Vec<crate::list_fx::PendingList>,
    list_gen: u64,
    move_hook: Option<crate::move_fx::MoveFxHook>,
    move_fx: Option<crate::move_fx::PendingMove>,
    move_log: Vec<crate::move_fx::MoveFxReq>,
    move_serial: u64,
    /// The last `apply_moved`: where the heading was (line start, row) and is now.
    pub(crate) last_move: Option<((usize, usize), usize)>,
    reveal_hook: Option<crate::reveal_fx::RevealFxHook>,
    /// At most the effects of the caret's row and the row it just left.
    reveal_fx: Vec<crate::reveal_fx::PendingReveal>,
    reveal_log: Vec<crate::reveal_fx::RevealFxReq>,
    reveal_serial: usize,
    /// The text version at the last `place`.
    reveal_version: u64,
    pub(crate) fold_rebuilds: u64,
    pub(crate) point: usize,
    role: crate::role::Role,
    focus: FocusHandle,
    theme: EditorTheme,
    display: DisplayOptions,
    caret_style: crate::caret::CaretStyle,
    window_active: bool,
    /// False while this view's pane is not the focused one.
    pane_active: bool,
    /// `remeasure_all` calls on a laid-out view.
    remeasures: u64,
    caret_blink: crate::caret::CaretBlink,
    caret_smooth: bool,
    /// Clock reading of the last edit or move (the blink waits `IDLE_RESUME_MS` after it).
    last_activity: std::time::Instant,
    /// The caret's current opacity and width factor, refreshed by the ticker.
    look: (f32, f32),
    /// The glide is animating until this time.
    glide_until: std::time::Instant,
    /// Paint cost of the last frame, and a test override of it.
    frame_ms: f32,
    frame_ms_override: Option<f32>,
    /// The blink/glide timer, present only while there is something to animate.
    ticker: Option<Task<()>>,
    drawn: Sinks,
    /// Display column kept across consecutive up/down moves.
    goal: Option<usize>,
    /// Heading owning the point, for `PointMoved`.
    owner: Option<usize>,
    /// Renders so far (the timing mode waits for the frame an action causes).
    frames: u64,
    /// Column width setting, and the pane width the rows were last measured at.
    measure: f32,
    pane_w: f32,
    /// The zen fade is on: rows outside `lit` draw at `FADE_ALPHA`.
    fade: bool,
    /// The caret's paragraph (raw byte range), kept while the fade is on.
    lit: Option<std::ops::Range<usize>>,
    /// Raw ranges painted behind the text, and their colour.
    marks: Vec<std::ops::Range<usize>>,
    mark_color: Hsla,
    /// Pane height, and a reveal waiting for it: (row, fraction of the viewport).
    pane_h: f32,
    pending_scroll: Option<(usize, f32)>,
    /// Where the next `recenter` puts point's row: 0 middle, 1 top, 2 bottom.
    recenter_step: u8,
    /// The heading and text version at the last `org-todo`, to tell a repeated press.
    last_todo: Option<(usize, u64)>,
    /// The row under the mouse (rows shift on a view change, so it is cleared then).
    hovered: Option<usize>,
    /// The drop mark of a heading drag, as the host gave it (view rows).
    drop_mark: Option<crate::heading_drag::Mark>,
    last_kind: Option<EditKind>,
    /// Where the open date prompt was asked (`AskDate.at`).
    pub(crate) ask_at: usize,
    /// `line_context`'s cache: version, caret line, answer.
    pub(crate) ctx_cache: std::cell::Cell<Option<(u64, usize, org_core::LineContext)>>,
    /// The open IME composition: raw byte range of the marked text.
    pub(crate) marked: Option<std::ops::Range<usize>>,
    /// The last key went down with ctrl and without alt (AltGr is ctrl+alt): the platform may also hand its
    /// character to the text input (Windows `WM_CHAR`), which must not reach the file.
    pub(crate) ctrl_key: bool,
    _keys: gpui_kit::Subscription,
    /// The mark (raw offset) and how it was set.
    /// Raw offset a mouse drag started from (cleared on release).
    pub(crate) drag_anchor: Option<usize>,
    pub(crate) mark: Option<(usize, crate::select::MarkKind)>,
    pub(crate) kills: crate::kill::KillRing,
    /// The open find, if any.
    pub(crate) find: Option<crate::find::FindState>,
    /// A mark that is set but not active (find accept); `selection` ignores it while it is unchanged.
    pub(crate) quiet_mark: Option<(usize, crate::select::MarkKind)>,
    /// The rows the last follow of another view's edit replaced.
    last_follow: Option<RowsChange>,
}

impl OrgEditor {
    pub fn new(
        doc: Document,
        path: Option<PathBuf>,
        initial: InitialFold,
        theme: EditorTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_defaults(doc, path, Defaults::default(), initial, theme, cx)
    }

    /// `new`, with the defaults `doc` was parsed with.
    fn with_defaults(
        doc: Document,
        path: Option<PathBuf>,
        defaults: Defaults,
        initial: InitialFold,
        theme: EditorTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let buffer = cx.new(|_| Buffer::new(doc, path, defaults));
        let b = buffer.read(cx);
        let view = View::new(b.document(), b.lines(), initial);
        Self::over(buffer, view, theme, cx)
    }

    /// Another view of `buffer`, starting from `state` (a `view_state()` of one of its views): point,
    /// folds, narrowing and scroll. Nothing is re-read or re-parsed. A state older than the buffer's text
    /// keeps its folds by heading index and loses its narrowing.
    pub fn new_view(buffer: &Entity<Buffer>, state: ViewState, theme: EditorTheme, cx: &mut Context<Self>) -> Self {
        let b = buffer.read(cx);
        let view = if state.version == b.version() { state.view } else { rebuilt(&state.view, b) };
        let mut e = Self::over(buffer.clone(), view, theme, cx);
        // Not `place`: it would close the buffer's open undo group.
        e.point = e.clamp(state.point, cx);
        e.reveal_version = e.version(cx);
        e.list.scroll_to(state.scroll);
        e
    }

    /// A view of `buffer` showing `view`, registered with the buffer, its point at 0.
    fn over(buffer: Entity<Buffer>, view: View, theme: EditorTheme, cx: &mut Context<Self>) -> Self {
        let me = cx.weak_entity();
        buffer.update(cx, |b, _| b.add_view(me));
        let list = ListState::new(view.rows().len(), ListAlignment::Top, px(OVERDRAW));
        OrgEditor {
            buffer,
            view,
            styler: Styler::new(),
            list,
            fx_hook: None,
            fold_fx: None,
            fx_serial: 0,
            fx_rows: None,
            fx_log: Vec::new(),
            list_hook: None,
            list_log: Vec::new(),
            list_fx: Vec::new(),
            list_gen: 0,
            move_hook: None,
            move_fx: None,
            move_log: Vec::new(),
            move_serial: 0,
            last_move: None,
            reveal_hook: None,
            reveal_fx: Vec::new(),
            reveal_log: Vec::new(),
            reveal_serial: 0,
            reveal_version: 0,
            fold_rebuilds: 0,
            point: 0,
            role: crate::role::Role::Normal,
            focus: cx.focus_handle(),
            theme,
            display: DisplayOptions::default(),
            caret_style: Default::default(),
            window_active: true,
            pane_active: true,
            remeasures: 0,
            caret_blink: Default::default(),
            caret_smooth: false,
            last_activity: cx.background_executor().now(),
            look: (1.0, 1.0),
            glide_until: cx.background_executor().now(),
            frame_ms: 0.0,
            frame_ms_override: None,
            ticker: None,
            drawn: Default::default(),
            goal: None,
            owner: None,
            frames: 0,
            measure: DEFAULT_MEASURE_PX,
            pane_w: 0.,
            fade: false,
            lit: None,
            marks: Vec::new(),
            mark_color: hsla(0.13, 0.9, 0.5, 0.35),
            pane_h: 0.,
            pending_scroll: None,
            recenter_step: 0,
            last_todo: None,
            hovered: None,
            drop_mark: None,
            heading_marks: None,
            hover_link: None,
            last_kind: None,
            ask_at: 0,
            ctx_cache: Default::default(),
            marked: None,
            ctrl_key: false,
            _keys: cx.observe_keystrokes(|t, ev, _, _| {
                let k = &ev.keystroke;
                if !matches!(k.key.as_str(), "control" | "alt" | "shift" | "platform" | "function") {
                    t.ctrl_key = k.modifiers.control && !k.modifiers.alt;
                }
            }),
            mark: None,
            drag_anchor: None,
            kills: Default::default(),
            find: None,
            quiet_mark: None,
            last_follow: None,
        }
    }

    /// Turn the zen fade on or off; only rows drawn afterwards pay for it.
    pub fn set_fade(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.fade {
            return;
        }
        self.fade = on;
        self.update_lit(cx);
        cx.notify();
    }

    fn update_lit(&mut self, cx: &App) {
        self.lit = if self.fade { org_view::fade::lit_range(&self.document(cx).text, self.point) } else { None };
    }

    /// Set the column width (px); rows re-wrap.
    pub fn set_measure(&mut self, measure: f32, cx: &mut Context<Self>) {
        if measure == self.measure {
            return;
        }
        self.measure = measure;
        self.remeasure_all();
        cx.notify();
    }

    fn set_pane_width(&mut self, w: f32, cx: &mut Context<Self>) {
        if w > 0. && w != self.pane_w {
            self.pane_w = w;
            self.remeasure_all();
            cx.notify();
        }
    }

    fn set_pane_height(&mut self, h: f32, cx: &mut Context<Self>) {
        if h > 0. && h != self.pane_h {
            self.pane_h = h;
            if self.pending_scroll.is_some() {
                self.apply_scroll();
                cx.notify();
            }
        }
    }

    fn remeasure_all(&mut self) {
        // Nothing is laid out yet: the first paint measures at its width.
        if self.pane_w == 0. {
            return;
        }
        self.remeasures += 1;
        let n = self.view.rows().len();
        if n > 0 {
            self.list.remeasure_items(0..n);
        }
    }

    /// The display options in force.
    pub fn display(&self) -> DisplayOptions {
        self.display
    }

    /// Restyle and remeasure every row under new display options.
    pub fn set_display(&mut self, o: DisplayOptions, cx: &mut Context<Self>) {
        if o == self.display {
            return;
        }
        self.display = o;
        self.styler.set_options(o);
        self.remeasure_all();
        cx.notify();
    }

    /// The caret style in force.
    pub fn caret_style(&self) -> crate::caret::CaretStyle {
        self.caret_style
    }

    /// Draws the caret as `style` from the next frame; no row is rebuilt or remeasured.
    pub fn set_caret_style(&mut self, style: crate::caret::CaretStyle, cx: &mut Context<Self>) {
        if style != self.caret_style {
            self.caret_style = style;
            cx.notify();
        }
    }

    /// Tells the editor whether its window is active; an inactive window draws a hollow, solid caret and
    /// runs no timer.
    pub fn set_window_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if active != self.window_active {
            self.window_active = active;
            self.caret_activity(cx);
            cx.notify();
        }
    }

    /// Tells the editor whether its pane is the focused one; the caret of another is drawn as in an inactive
    /// window.
    pub fn set_pane_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if active != self.pane_active {
            self.pane_active = active;
            self.caret_activity(cx);
            cx.notify();
        }
    }

    pub fn pane_active(&self) -> bool {
        self.pane_active
    }

    /// How often every row was marked for measuring again (test accessor).
    pub fn remeasures(&self) -> u64 {
        self.remeasures
    }

    /// The window and the pane are both active.
    fn caret_live(&self) -> bool {
        self.window_active && self.pane_active
    }

    /// The blink mode in force.
    pub fn caret_blink(&self) -> crate::caret::CaretBlink {
        self.caret_blink
    }

    /// Sets the blink mode; the caret is solid until the idle wait passes. Repaints only.
    pub fn set_caret_blink(&mut self, mode: crate::caret::CaretBlink, cx: &mut Context<Self>) {
        if mode != self.caret_blink {
            self.caret_blink = mode;
            self.caret_activity(cx);
            cx.notify();
        }
    }

    /// Whether the caret glides to its new place.
    pub fn caret_smooth(&self) -> bool {
        self.caret_smooth
    }

    pub fn set_caret_smooth(&mut self, on: bool, cx: &mut Context<Self>) {
        if on != self.caret_smooth {
            self.caret_smooth = on;
            self.caret_activity(cx);
            cx.notify();
        }
    }

    /// The caret's opacity as of the last tick (test accessor).
    pub fn caret_alpha(&self) -> f32 {
        self.look.0
    }

    /// True while the blink/glide timer exists (test accessor).
    pub fn blink_running(&self) -> bool {
        self.ticker.is_some()
    }

    /// The origin the caret was painted at last frame, after the glide (test accessor).
    pub fn drawn_caret_origin(&self) -> Option<Point<Pixels>> {
        *self.drawn.caret_origin.borrow()
    }

    /// Pretends the last frame took `ms` (None: measure), for tests of the over-budget switch.
    pub fn force_frame_ms(&mut self, ms: Option<f32>, _cx: &mut Context<Self>) {
        self.frame_ms_override = ms;
    }

    fn glide_on(&self) -> bool {
        crate::caret::smooth_enabled(self.caret_smooth, self.frame_ms_override.unwrap_or(self.frame_ms))
    }

    /// An edit, move or setting change: the caret is solid again and the idle wait restarts; a glide arms.
    fn caret_activity(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.last_activity = now;
        self.look = (1.0, 1.0);
        if self.glide_on() {
            self.drawn.glide.borrow_mut().armed = true;
            self.glide_until = now + std::time::Duration::from_millis(crate::caret::SMOOTH_MS);
        }
        self.sync_ticker(cx);
    }

    fn needs_tick(&self, now: std::time::Instant) -> bool {
        crate::caret::blink_active(self.caret_blink, self.caret_live()) || now < self.glide_until
    }

    /// Starts the timer when there is something to animate and drops it when there is not.
    fn sync_ticker(&mut self, cx: &mut Context<Self>) {
        if !self.needs_tick(cx.background_executor().now()) {
            self.ticker = None;
        } else if self.ticker.is_none() {
            self.ticker = Some(cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(std::time::Duration::from_millis(TICK_MS)).await;
                if !this.update(cx, |e, cx| e.tick(cx)).unwrap_or(false) {
                    break;
                }
            }));
        }
    }

    /// One timer step: refresh the caret's look and repaint (no row is rebuilt). False ends the timer.
    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let idle = now.saturating_duration_since(self.last_activity).as_millis() as u64;
        let look = if crate::caret::blink_active(self.caret_blink, self.caret_live()) {
            (crate::caret::caret_alpha(self.caret_blink, idle), crate::caret::caret_width_scale(self.caret_blink, idle))
        } else {
            (1.0, 1.0)
        };
        if look != self.look || now < self.glide_until {
            self.look = look;
            cx.notify();
        }
        let keep = self.needs_tick(now);
        if !keep {
            self.ticker = None;
        }
        keep
    }

    /// The shape the caret was drawn with last frame (test accessor): the style, or hollow while the window is inactive.
    pub fn drawn_caret_shape(&self) -> Option<crate::caret::CaretStyle> {
        *self.drawn.caret_shape.borrow()
    }

    /// The theme in force.
    pub fn theme(&self) -> &EditorTheme {
        &self.theme
    }

    /// Installs the resolver that gives a heading its icon and colour.
    pub fn set_heading_marks(&mut self, f: HeadingMarks, cx: &mut Context<Self>) {
        self.heading_marks = Some(f);
        cx.notify();
    }

    /// The mark of the heading drawn on `row`, read from the live document (that heading's own drawer only).
    pub fn heading_mark(&self, row: usize, cx: &App) -> Option<HeadingMark> {
        let f = self.heading_marks.as_ref()?;
        let hi = self.heading_of_row(row, cx)?;
        f(self.document(cx).property(Some(hi), "ICON"), self.document(cx).property(Some(hi), "COLOR"))
    }

    /// Replace the theme; restyles and remeasures every row.
    pub fn set_theme(&mut self, t: EditorTheme, cx: &mut Context<Self>) {
        self.theme = t;
        let n = self.view.rows().len();
        if n > 0 {
            self.list.remeasure_items(0..n);
        }
        cx.notify();
    }

    pub fn buffer(&self) -> &Entity<Buffer> {
        &self.buffer
    }

    pub fn document<'a>(&self, cx: &'a App) -> &'a Document {
        self.buffer.read(cx).document()
    }

    pub(crate) fn lines<'a>(&self, cx: &'a App) -> &'a Lines {
        self.buffer.read(cx).lines()
    }

    /// Close the buffer's open undo group.
    pub(crate) fn close_group(&self, cx: &mut Context<Self>) {
        self.buffer.update(cx, |b, _| b.close_group());
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn defaults<'a>(&self, cx: &'a App) -> &'a Defaults {
        self.buffer.read(cx).defaults()
    }

    /// Stores `d` and re-parses the buffer's text with it, in every view. Text, point, undo history, the saved id
    /// and the dirty state stay as they were; each view's folds are carried by outline path. Not
    /// `reload_document`: that marks the text saved.
    pub fn set_defaults(&mut self, d: Defaults, cx: &mut Context<Self>) {
        if d == *self.defaults(cx) {
            return;
        }
        let old = self.buffer.update(cx, |b, cx| {
            cx.notify(); // observers of the buffer: a swap is no `Edited`
            b.set_defaults(d)
        });
        self.replaced_everywhere(&old, false, cx);
    }

    /// Replace the whole document (a reload) in every view: undo history cleared, the text marked saved. Each
    /// view keeps its own folds, point and narrowing by outline path.
    pub fn reload_document(&mut self, doc: Document, read_only: bool, cx: &mut Context<Self>) {
        let old = self.buffer.update(cx, |b, cx| {
            cx.notify(); // observers of the buffer: a reload is no `Edited`
            b.set_read_only(read_only);
            b.swap(doc, true)
        });
        self.replaced_everywhere(&old, true, cx);
    }

    /// The buffer's document was swapped for `old`: this view and every other one carry their places across.
    /// Only this one `place`s (and so says `PointMoved`).
    fn replaced_everywhere(&mut self, old: &Document, reload: bool, cx: &mut Context<Self>) {
        self.carry_replaced(old, reload, cx);
        self.place(self.point, cx);
        self.each_other_view(cx, |v, cx| {
            v.carry_replaced(old, reload, cx);
            v.update_lit(cx);
            cx.emit(EditorEvent::ViewChanged);
            cx.notify();
        });
        cx.emit(EditorEvent::ViewChanged);
    }

    /// Run `f` on every other live view of the buffer. This one is leased (and, inside `cx.new`, not yet built),
    /// so it is skipped.
    fn each_other_view(&mut self, cx: &mut Context<Self>, f: impl Fn(&mut Self, &mut Context<Self>)) {
        let me = cx.entity_id();
        for other in self.buffer.read(cx).views() {
            if other.entity_id() != me {
                // An error means the view has been dropped.
                other.update(cx, |v, cx| f(v, cx)).ok();
            }
        }
    }

    /// Rebuild this view over the buffer's new document from its own view of `old`. `reload`: the text may
    /// differ, so point and narrowing are found by outline path and what holds an old offset is dropped;
    /// otherwise (a re-parse of the same text) offsets stand.
    fn carry_replaced(&mut self, old: &Document, reload: bool, cx: &mut Context<Self>) {
        let (doc, lines) = (self.document(cx), self.lines(cx));
        let initial = org_view::carry_folds(old, &self.view, doc, lines);
        let narrow = if reload {
            self.view.narrow_root().and_then(|root| {
                let path = org_core::outline_path(&old.outline, &old.text, root);
                let found = (0..doc.outline.headlines.len()).find(|&i| org_core::outline_path(&doc.outline, &doc.text, i) == path);
                found.map(|i| doc.outline.headlines[i].line_start)
            })
        } else {
            self.view.narrowed().map(|n| n.start)
        };
        let point = if reload { org_view::carry_point(old, self.point, doc) } else { self.point };
        let mut view = View::new(doc, lines, initial);
        if let Some(at) = narrow {
            view.narrow_to_subtree(doc, lines, at);
        }
        self.view = view;
        self.styler.apply_edit(&org_view::LinesChange { old: 0..0, new_len: 0 }, true);
        self.list.reset(self.view.rows().len());
        if reload {
            self.marked = None;
            self.mark = None;
            self.quiet_mark = None;
            self.pending_scroll = None;
        }
        if reload {
            // The open find's matches and saved view are of the old text: drop it, restoring nothing.
            self.find = None;
            self.marks.clear();
        } else if let Some(f) = &mut self.find {
            // Same text, so an open find stays; what a cancel restores must be a view of the new document.
            let b = self.buffer.read(cx);
            let (doc, lines) = (b.document(), b.lines());
            let initial = org_view::carry_folds(old, &f.saved.view, doc, lines);
            let narrow = f.saved.view.narrowed();
            f.saved.version = b.version();
            f.saved.view = View::new(doc, lines, initial);
            if let Some(n) = narrow {
                f.saved.view.narrow_to_subtree(doc, lines, n.start);
            }
        }
        self.goal = None;
        self.owner = None;
        self.hovered = None;
        self.drop_mark = None;
        self.drag_anchor = None;
        self.last_todo = None;
        self.last_move = None;
        self.recenter_step = 0;
        self.fold_fx = None;
        self.reveal_fx.clear();
        self.reveal_version = self.version(cx);
        self.point = self.clamp(point, cx);
    }

    pub fn text<'a>(&self, cx: &'a App) -> &'a str {
        self.buffer.read(cx).text()
    }

    pub fn version(&self, cx: &App) -> u64 {
        self.buffer.read(cx).version()
    }

    /// The kind of the last applied edit (set before `Edited` is emitted).
    pub fn last_edit_kind(&self) -> Option<EditKind> {
        self.last_kind
    }

    pub fn read_only(&self, cx: &App) -> bool {
        self.buffer.read(cx).read_only()
    }

    pub fn set_read_only(&mut self, on: bool, cx: &mut Context<Self>) {
        if on != self.read_only(cx) {
            self.buffer.update(cx, |b, _| b.set_read_only(on));
            cx.notify();
            self.each_other_view(cx, |_, cx| cx.notify());
        }
    }

    /// The one door for a change to the text: apply `splices` (an op's, or typing's), re-row, restyle,
    /// put the point at `caret`. Refused (false) when read-only. No fold guard here; callers decide.
    pub fn apply(&mut self, splices: Vec<Splice>, caret: usize, kind: EditKind, cx: &mut Context<Self>) -> bool {
        self.apply_carrying(splices, caret, kind, Vec::new(), cx)
    }

    /// `apply` for an edit that moves the headings `moved` (`Change.moved`).
    pub(crate) fn apply_carrying(
        &mut self,
        splices: Vec<Splice>,
        caret: usize,
        kind: EditKind,
        moved: Vec<Moved>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return false;
        }
        if kind != EditKind::Compose {
            self.marked = None;
        }
        self.mark = None;
        let before = self.point;
        let origin = cx.entity_id().as_u64();
        let ch = self.buffer.update(cx, |b, _| {
            let ch = b.edit(splices, kind, origin, before, caret);
            b.set_last_moved(moved.clone());
            Change { moved, ..ch }
        });
        // The group as recording left it: `place` closes it, and typing must go on merging.
        let open = self.buffer.read(cx).group_open();
        let b = self.buffer.read(cx);
        // Against this view's levels before it is patched: only the replaced headlines are compared.
        let r = &ch.reparse;
        let heads_changed = r.full
            || r.heads.len() != r.new_heads
            || self.view.levels()[r.heads.clone()]
                .iter()
                .zip(&b.document().outline.headlines[r.heads.start..r.heads.start + r.new_heads])
                .any(|(&level, h)| level != h.level);
        let rows = self.view.apply_edit(b.document(), b.lines(), &ch.splices, &ch.reparse, &ch.lines);
        self.styler.apply_edit(&ch.lines, ch.reparse.full);
        self.list.splice(rows.old, rows.new_len);
        if ch.reparse.full {
            self.list.reset(self.view.rows().len());
        }
        self.goal = None;
        self.last_kind = Some(kind);
        let p = self.clamp(caret, cx);
        self.place(p, cx);
        self.buffer.update(cx, |b, _| {
            b.set_group_open(open);
            b.set_last_after(p);
        });
        // Every other view, now: nothing reads the buffer before they have followed.
        let me = cx.entity_id();
        for other in self.buffer.update(cx, |b, _| b.live_views()) {
            if other.entity_id() != me {
                // An error means the view was dropped since the list was copied.
                other.update(cx, |v, cx| v.follow(&ch, cx)).ok();
            }
        }
        self.buffer.update(cx, |_, cx| cx.emit(BufferEvent::Edited { heads_changed }));
        if !self.view.rows().is_empty() {
            self.list.scroll_to_reveal_item(self.view.row_of_point(self.lines(cx), p));
        }
        cx.emit(EditorEvent::ViewChanged);
        self.drop_link_hover(cx);
        cx.emit(EditorEvent::Edited { version: ch.version });
        cx.emit(EditorEvent::Reparsed { version: ch.version, reparse: ch.reparse.clone() });
        true
    }

    /// Another view of the buffer made `ch`: patch this view's rows and carry its places across.
    /// Never `place` (it closes the shared undo group), never `Edited`, `PointMoved` or a motion event.
    fn follow(&mut self, ch: &Change, cx: &mut Context<Self>) {
        // First: the mark it saves is in the old text's offsets, so it is mapped below with the rest.
        if self.find.is_some() {
            self.find_end(true, cx);
        }
        let top = self.list.logical_scroll_top();
        // As the origin does for a move: read the moved headings' folds before the view is patched.
        let carried: Vec<_> = ch.moved.iter().map(|mv| (mv.to, self.view.head_folds(mv.from.clone()))).collect();
        // A narrowing on a moved heading goes with it.
        let narrow_to = self.view.narrow_root().and_then(|r| ch.moved.iter().find(|mv| mv.from.contains(&r)).map(|mv| mv.to + r - mv.from.start));
        let b = self.buffer.read(cx);
        let rows = self.view.apply_edit(b.document(), b.lines(), &ch.splices, &ch.reparse, &ch.lines);
        self.styler.apply_edit(&ch.lines, ch.reparse.full);
        self.list.splice(rows.old.clone(), rows.new_len);
        if ch.reparse.full {
            // Unlike the origin, nothing scrolls to the point afterwards: keep the place.
            self.list.reset(self.view.rows().len());
            self.list.scroll_to(top);
        }
        // A scroll waiting for the pane's height names a row; it moves with the rows.
        if let Some((row, _)) = &mut self.pending_scroll {
            if *row >= rows.old.end {
                *row = row.saturating_add_signed(rows.row_shift());
            } else {
                *row = (*row).min(self.view.rows().len().saturating_sub(1));
            }
        }
        self.last_follow = Some(rows);
        if !carried.is_empty() {
            let at = narrow_to.and_then(|i| self.document(cx).outline.headlines.get(i)).map(|h| h.line_start);
            let b = self.buffer.read(cx);
            let (doc, lines) = (b.document(), b.lines());
            if let Some(at) = at {
                self.view.widen(doc, lines);
                self.view.narrow_to_subtree(doc, lines, at);
            }
            self.view.set_head_folds(doc, lines, &carried);
            self.list.reset(self.view.rows().len());
            self.list.scroll_to(top);
        }

        // The old caret's row, wherever the edit took it. A moved subtree takes the point with it.
        let moved = moved_point(&ch.splices, &ch.moved, self.point);
        let moved_to = self.clamp(moved, cx);
        let old = self.view.row_of_point(self.lines(cx), moved.min(self.document(cx).text.len()));
        self.point = moved_to;
        // Silently: the next `place` compares with the heading the point is in now.
        self.owner = heading_index_at(&self.document(cx).outline, moved_to);
        let carry = |e: &Self, m: Option<(usize, crate::select::MarkKind)>| {
            m.map(|(at, kind)| (e.clamp(map_view_point(&ch.splices, at), cx), kind))
        };
        let (mark, quiet) = (carry(self, self.mark), carry(self, self.quiet_mark));
        self.mark = mark;
        self.quiet_mark = quiet;

        // Everything else that holds an offset or a row of the old text is dropped.
        self.goal = None;
        self.hovered = None;
        self.drop_mark = None;
        self.drag_anchor = None;
        // A composition's text stays as typed; its range no longer names it.
        self.marked = None;
        self.marks.clear();
        self.last_todo = None;
        self.last_move = None;
        self.recenter_step = 0;
        self.fold_fx = None;
        self.reveal_fx.clear();
        self.reveal_version = ch.version;

        self.update_lit(cx);
        let n = self.view.rows().len();
        for r in [old, self.view.row_of_point(self.lines(cx), self.point)] {
            if r < n {
                self.list.remeasure_items(r..r + 1);
            }
        }
        cx.emit(EditorEvent::ViewChanged);
        cx.notify();
    }

    /// Write fold states in a view that is not the one being used: no `place`, so no `PointMoved` and the
    /// shared undo group stays as it is. The scroll stays.
    fn set_folds_quietly(&mut self, sets: &[(usize, Vec<org_view::HeadFold>)], cx: &mut Context<Self>) {
        let top = self.list.logical_scroll_top();
        let b = self.buffer.read(cx);
        self.view.set_head_folds(b.document(), b.lines(), sets);
        self.list.reset(self.view.rows().len());
        self.list.scroll_to(top);
        self.hovered = None;
        self.drop_mark = None;
        let p = self.view.visible_point(self.lines(cx), self.point);
        self.point = self.clamp(p, cx);
        self.update_lit(cx);
        cx.emit(EditorEvent::ViewChanged);
        cx.notify();
    }

    /// Fold the headings `heads` in this view and every other one (a subtree arriving from another file).
    pub fn fold_arrived(&mut self, heads: std::ops::Range<usize>, cx: &mut Context<Self>) {
        if heads.is_empty() {
            return;
        }
        self.fold_heads(heads.clone(), cx);
        let sets = [(heads.start, vec![org_view::HeadFold { local: org_view::Local::Folded }; heads.len()])];
        self.each_other_view(cx, |v, cx| v.set_folds_quietly(&sets, cx));
    }

    /// The rows the last follow replaced (test accessor).
    pub fn last_follow(&self) -> Option<RowsChange> {
        self.last_follow.clone()
    }

    pub fn kill_ring(&self) -> &crate::kill::KillRing {
        &self.kills
    }

    /// Type `text` at the point: the fold guard, then one `Typing` edit. Newlines become the file's.
    pub fn insert_at_point(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.read_only(cx) {
            cx.emit(EditorEvent::Message("Buffer is read-only".into()));
            return false;
        }
        let sel = self.selection();
        if sel.is_none() && self.guard_hidden(cx) {
            return false;
        }
        let insert = crate::input::normalize_newlines(text, self.document(cx).newline());
        let r = sel.unwrap_or(self.point..self.point);
        let caret = r.start + insert.len();
        self.apply(vec![Splice { from: r.start, to: r.end, insert }], caret, EditKind::Typing, cx)
    }

    /// The invisible-edit guard: when the point touches hidden text, reveal it, say so and return true
    /// (the caller edits nothing).
    pub(crate) fn guard_hidden(&mut self, cx: &mut Context<Self>) -> bool {
        self.guard_hidden_at(Vec::new(), cx)
    }

    /// `guard_hidden` for the point and also the raw offsets `extra`.
    pub(crate) fn guard_hidden_at(&mut self, extra: Vec<usize>, cx: &mut Context<Self>) -> bool {
        let p = self.point;
        let mut places = vec![p];
        if p > 0 {
            places.push(p - 1);
        }
        places.extend(extra);
        places.sort_unstable();
        places.dedup();
        let hidden: Vec<usize> = places.into_iter().filter(|&o| self.view.is_hidden(self.lines(cx), o)).collect();
        if hidden.is_empty() {
            return false;
        }
        self.other_command();
        for o in hidden {
            // A newline ending a folded row hides the next line: unfold that one.
            let i = self.lines(cx).line_at(o);
            let has_row = self.view.rows()[self.view.row_of_point(self.lines(cx), o)].line == i;
            let target = match self.lines(cx).lines.get(i) {
                Some(l) if has_row && l.next < self.document(cx).text.len() => l.next,
                _ => o,
            };
            if let Some(ch) = self.view.reveal(self.document(cx), self.lines(cx), target) {
                self.list.splice(ch.old, ch.new_len);
            }
        }
        let p = self.clamp(p, cx);
        self.place(p, cx);
        cx.emit(EditorEvent::ViewChanged);
        cx.emit(EditorEvent::Message("Folded text revealed; repeat the edit to apply it".into()));
        true
    }

    pub(crate) fn view_note_other(&mut self, cx: &mut Context<Self>) {
        self.close_group(cx);
        self.other_command();
        self.goal = None;
    }

    /// Heading `idx` when the point is on its headline (not its body).
    fn heading_line_at_point(&self, cx: &App) -> Option<usize> {
        let idx = heading_index_at(&self.document(cx).outline, self.point)?;
        let h = &self.document(cx).outline.headlines[idx];
        (self.point >= h.line_start && self.point <= h.line_end).then_some(idx)
    }

    /// `org-todo`: ask the app to cycle the TODO state of the heading owning the point. A press right
    /// after another `org-todo` on the same heading is a repeat (Org's `last-command`).
    pub(crate) fn todo_command(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = heading_index_at(&self.document(cx).outline, self.point) else {
            cx.emit(EditorEvent::Message("Not on a heading".into()));
            return;
        };
        let start = self.document(cx).outline.headlines[idx].line_start;
        let repeated = self.last_todo == Some((idx, self.version(cx).wrapping_sub(1))) && self.point == start;
        self.last_todo = Some((idx, self.version(cx)));
        cx.emit(EditorEvent::Todo { heading: idx, how: TodoHow::Cycle { repeated } });
    }

    /// Shift and Ctrl+Shift arrows: on a headline with no region they change the TODO state or keyword
    /// set; elsewhere they select by `motion`.
    pub(crate) fn shift_todo(&mut self, how: TodoHow, cx: &mut Context<Self>, motion: impl FnOnce(&mut Self, &mut Context<Self>)) {
        match self.heading_line_at_point(cx).filter(|_| self.mark.is_none()) {
            Some(idx) => cx.emit(EditorEvent::Todo { heading: idx, how }),
            None => self.shifted_motion(cx, motion),
        }
    }

    pub fn point(&self) -> usize {
        self.point
    }

    /// What this editor is for (a file tab, or the capture panel's scratch buffer).
    pub fn role(&self) -> crate::role::Role {
        self.role
    }

    /// A scratch editor for the capture panel: no path, never tracked against a file, `Role::Capture`.
    /// Its theme is a placeholder; the workspace sets the real one (and the display options) at once.
    pub fn new_scratch(text: &str, caret: usize, defaults: &Defaults, cx: &mut Context<Self>) -> Self {
        let doc = Document::parse(text.to_string(), defaults);
        let faces: crate::theme::Faces = std::rc::Rc::new(|_| (hsla(0., 0., 0., 1.), None, FontWeight::NORMAL, false));
        let theme = EditorTheme {
            text_font: "".into(),
            mono_font: "".into(),
            size: px(16.),
            line_height: px(24.),
            fg: hsla(0., 0., 0., 1.),
            bg: hsla(0., 0., 1., 1.),
            faces,
            heading_colors: [hsla(0., 0., 0., 1.); 8],
            heading_weights: [FontWeight::BOLD, FontWeight::NORMAL],
            selection: hsla(0.6, 0.5, 0.5, 0.3),
            keyword_colors: Default::default(),
        };
        let fold = InitialFold::Startup(org_core::Startup::ShowAll);
        let mut e = OrgEditor::with_defaults(doc, None, defaults.clone(), fold, theme, cx);
        e.role = crate::role::Role::Capture;
        e.set_point(caret, cx);
        e
    }

    pub fn path<'a>(&self, cx: &'a App) -> Option<&'a PathBuf> {
        self.buffer.read(cx).path()
    }

    /// The file moved on disk: the buffer, its undo history and its expectations stay; the tab label follows.
    pub fn set_path(&mut self, p: PathBuf, cx: &mut Context<Self>) {
        self.buffer.update(cx, |b, cx| {
            b.set_path(p);
            cx.emit(BufferEvent::PathChanged);
        });
        cx.notify();
        self.each_other_view(cx, |_, cx| cx.notify());
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Frames rendered so far; with `drawn_rows` non-empty, a frame has also been painted.
    pub fn frame_count(&self) -> u64 {
        self.frames
    }

    /// Install the motion layer's fold hook (`None` for none).
    pub fn set_fold_fx(&mut self, hook: Option<crate::fold_fx::FoldFxHook>) {
        self.fx_hook = hook;
    }

    /// Install the motion layer's list hook (`None` for none).
    /// What the move hook was asked for last frame (test accessor).
    pub fn move_fx_log(&self) -> Vec<crate::move_fx::MoveFxReq> {
        self.move_log.clone()
    }

    pub fn set_move_fx(&mut self, hook: Option<crate::move_fx::MoveFxHook>) {
        self.move_hook = hook;
    }

    pub fn set_list_fx(&mut self, hook: Option<crate::list_fx::ListFxHook>) {
        self.list_hook = hook;
    }

    /// What the editor asked the list hook for in the last render (test accessor).
    pub fn list_fx_log(&self) -> Vec<crate::list_fx::ListFxReq> {
        self.list_log.clone()
    }

    /// Install the motion layer's inline-reveal hook (`None` for none).
    pub fn set_reveal_fx(&mut self, hook: Option<crate::reveal_fx::RevealFxHook>) {
        self.reveal_hook = hook;
    }

    /// What the editor asked the reveal hook for in the last render (test accessor).
    pub fn reveal_fx_log(&self) -> Vec<crate::reveal_fx::RevealFxReq> {
        self.reveal_log.clone()
    }

    /// What the editor asked the fold hook for in the last render (test accessor).
    pub fn fx_log(&self) -> &[crate::fold_fx::FxLog] {
        &self.fx_log
    }

    /// How many times a fold, cycle, narrow or widen rebuilt the row list.
    pub fn fold_rebuilds(&self) -> u64 {
        self.fold_rebuilds
    }

    /// Rows painted since the last render (test accessor), in row order.
    pub fn drawn_rows(&self) -> Vec<DrawnRow> {
        self.drawn.rows.borrow().values().cloned().collect()
    }

    /// Chip and row-background quads painted last frame (test accessor): `(row, bounds)`.
    pub fn drawn_quads(&self) -> Vec<(usize, Bounds<Pixels>)> {
        self.drawn.quads.borrow().clone()
    }

    /// Carets painted last frame (test accessor).
    pub fn drawn_carets(&self) -> Vec<(usize, Bounds<Pixels>)> {
        self.drawn.carets.borrow().clone()
    }

    /// Move point to a raw offset (clamped to the text; lifted to the heading row that hides it).
    pub fn set_point(&mut self, raw: usize, cx: &mut Context<Self>) {
        let p = self.clamp(raw, cx);
        self.place(p, cx);
    }

    fn clamp(&self, raw: usize, cx: &App) -> usize {
        let mut p = raw.min(self.document(cx).text.len());
        while !self.document(cx).text.is_char_boundary(p) {
            p -= 1;
        }
        // Never before the BOM, never between \r and \n.
        let bom = if self.document(cx).text.starts_with('\u{FEFF}') { '\u{FEFF}'.len_utf8() } else { 0 };
        p = p.max(bom);
        let b = self.document(cx).text.as_bytes();
        if p > bom && b.get(p) == Some(&b'\n') && b[p - 1] == b'\r' {
            p -= 1;
        }
        self.view.visible_point(self.lines(cx), p)
    }

    /// Byte range of the raw line holding the point, without its line ending (the input handler's window).
    pub(crate) fn drawn_caret_line(&self) -> Option<(Point<Pixels>, Pixels, Rc<crate::row::Shaped>)> {
        self.drawn.caret_line.borrow().clone()
    }

    pub(crate) fn caret_row_line(&mut self, cx: &App) -> Option<std::rc::Rc<org_view::DisplayLine>> {
        let rows = self.view.rows();
        if rows.is_empty() {
            return None;
        }
        let row = rows[self.view.row_of_point(self.lines(cx), self.point)];
        Some(self.styler.line(self.document(cx), self.lines(cx), &row, Some(self.point)))
    }

    /// An empty document has no lines: the window is then the empty range at the point (#363).
    pub(crate) fn point_line(&self, cx: &App) -> std::ops::Range<usize> {
        let lines = self.lines(cx);
        match lines.lines.get(lines.line_at(self.point)) {
            Some(l) => l.start..l.end,
            None => self.point..self.point,
        }
    }

    pub(crate) fn bom_len(&self, cx: &App) -> usize {
        if self.document(cx).text.starts_with('\u{FEFF}') { '\u{FEFF}'.len_utf8() } else { 0 }
    }

    /// Set point, remeasure the old and new rows, emit `PointMoved` when the owning heading changes.
    fn place(&mut self, p: usize, cx: &mut Context<Self>) {
        self.drop_link_hover(cx);
        let n = self.view.rows().len();
        let old = self.view.row_of_point(self.lines(cx), self.point);
        let new = self.view.row_of_point(self.lines(cx), p);
        self.recenter_step = 0;
        self.note_reveal_fx(self.point, p, cx);
        self.point = p;
        self.update_lit(cx);
        for r in [old, new] {
            if r < n {
                self.list.remeasure_items(r..r + 1);
            }
        }
        self.close_group(cx);
        self.caret_activity(cx);
        let owner = heading_index_at(&self.document(cx).outline, p);
        if owner != self.owner {
            self.owner = owner;
            cx.emit(EditorEvent::PointMoved { heading: owner });
        }
        cx.notify();
    }

    /// `place` for a user motion: also scrolls the point's row into view.
    pub(crate) fn move_to(&mut self, raw: usize, cx: &mut Context<Self>) {
        let p = self.clamp(raw, cx);
        self.place(p, cx);
        if !self.view.rows().is_empty() {
            self.list.scroll_to_reveal_item(self.view.row_of_point(self.lines(cx), p));
        }
    }

    /// Unfold what hides `raw` (its heading chain and the entry), put point there and scroll its row to
    /// `fraction` of the viewport from the top (near the start: as far as it goes).
    pub fn reveal_point(&mut self, raw: usize, fraction: f32, cx: &mut Context<Self>) {
        self.show_point(raw, fraction, cx);
    }

    /// `reveal_point`'s body: what it unfolds just appears.
    pub(crate) fn show_point(&mut self, raw: usize, fraction: f32, cx: &mut Context<Self>) {
        self.other_command();
        self.goal = None;
        let raw = raw.min(self.document(cx).text.len());
        if let Some(ch) = self.view.reveal(self.document(cx), self.lines(cx), raw) {
            self.list.splice(ch.old.clone(), ch.new_len);
            cx.emit(EditorEvent::ViewChanged);
        }
        let p = self.clamp(raw, cx);
        self.place(p, cx);
        if !self.view.rows().is_empty() {
            let row = self.view.row_of_point(self.lines(cx), p);
            self.pending_scroll = Some((row, fraction));
            self.apply_scroll();
        }
    }

    /// The first row drawn at the top of the list (test accessor).
    /// The rows as the scrollbar sees them.
    pub fn scroll_handle(&self) -> crate::scroll::RowScroll {
        crate::scroll::RowScroll::new(&self.list, self.theme.line_height)
    }

    pub fn scroll_top_row(&self) -> usize {
        self.list.logical_scroll_top().item_ix
    }

    /// Any command but `recenter` ends its middle/top/bottom cycle (the cycles' own repeat state is the view's).
    fn other_command(&mut self) {
        self.view.note_other_command();
        self.recenter_step = 0;
    }

    /// `editor::recenter` (C-l): scroll, never move point, so its row sits in the middle, then at the top, then at
    /// the bottom of the viewport; consecutive presses cycle. O(1): one `scroll_to`.
    pub fn recenter(&mut self, cx: &mut Context<Self>) {
        let h = f32::from(self.list.viewport_bounds().size.height).max(self.pane_h);
        if h <= 0. || self.view.rows().is_empty() {
            return;
        }
        let step = self.recenter_step;
        let row = self.view.row_of_point(self.lines(cx), self.point);
        let rows_in_view = ((h / f32::from(self.theme.line_height)).floor() as usize).max(1);
        let above = match step {
            0 => rows_in_view / 2,
            1 => 0,
            _ => rows_in_view - 1,
        };
        self.list.scroll_to(ListOffset { item_ix: row.saturating_sub(above), offset_in_item: px(0.) });
        self.recenter_step = (step + 1) % 3;
        cx.notify();
    }

    fn apply_scroll(&mut self) {
        let Some((row, fraction)) = self.pending_scroll else { return };
        let h = f32::from(self.list.viewport_bounds().size.height).max(self.pane_h);
        if h <= 0. {
            return;
        }
        let above = (h * fraction / f32::from(self.theme.line_height)).floor() as usize;
        self.list.scroll_to(ListOffset { item_ix: row.saturating_sub(above), offset_in_item: px(0.) });
        self.pending_scroll = None;
    }

    /// The place to come back to: point, view and scroll.
    pub fn view_state(&self, cx: &App) -> ViewState {
        ViewState { version: self.version(cx), point: self.point, view: self.view.clone(), scroll: self.list.logical_scroll_top() }
    }

    /// Puts back a `view_state()`: folds, point and scroll as they were. One older than the text is
    /// rebuilt over it first, as in `new_view`.
    pub fn restore_view_state(&mut self, s: ViewState, cx: &mut Context<Self>) {
        self.goal = None;
        self.pending_scroll = None;
        let b = self.buffer.read(cx);
        self.view = if s.version == b.version() { s.view } else { rebuilt(&s.view, b) };
        self.list.reset(self.view.rows().len());
        let p = self.clamp(s.point, cx);
        self.place(p, cx);
        self.list.scroll_to(s.scroll);
        cx.emit(EditorEvent::ViewChanged);
    }

    /// Raw byte ranges painted with the selection colour behind the text; empty clears.
    pub fn set_marks(&mut self, marks: Vec<std::ops::Range<usize>>, cx: &mut Context<Self>) {
        if marks == self.marks {
            return;
        }
        self.marks = marks;
        cx.notify();
    }

    pub fn marks(&self) -> &[std::ops::Range<usize>] {
        &self.marks
    }

    /// The colour marks are painted with.
    pub fn set_mark_color(&mut self, c: Hsla, cx: &mut Context<Self>) {
        self.mark_color = c;
        cx.notify();
    }

    /// Reveal heading `idx`, put point at its start and scroll its row into view.
    pub fn jump_to_heading(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(h) = self.document(cx).outline.headlines.get(idx) else { return };
        let p = h.line_start;
        self.other_command();
        self.goal = None;
        if let Some(ch) = self.view.reveal(self.document(cx), self.lines(cx), p) {
            self.list.splice(ch.old.clone(), ch.new_len);
            cx.emit(EditorEvent::ViewChanged);
        }
        self.move_to(p, cx);
    }

    fn changed(&mut self, ch: RowsChange, cx: &mut Context<Self>) {
        self.drop_link_hover(cx);
        self.fold_rebuilds += 1;
        self.close_group(cx);
        self.list.splice(ch.old, ch.new_len);
        self.goal = None;
        self.hovered = None;
        self.drop_mark = None;
        let p = self.view.visible_point(self.lines(cx), self.point);
        self.place(p, cx);
        cx.emit(EditorEvent::ViewChanged);
        if !self.view.rows().is_empty() {
            self.list.scroll_to_reveal_item(self.view.row_of_point(self.lines(cx), p));
        }
    }

    /// Remember a Tab on one heading for its gutter chevron (paint only: the rows, the point and the text are
    /// already final). Rows never animate: unfolded text is there at once.
    fn note_fold(&mut self, ch: &RowsChange, cx: &App) {
        if self.fx_hook.is_none() {
            return;
        }
        let shift = ch.row_shift();
        if shift == 0 {
            self.fold_fx = None;
            return;
        }
        self.fx_serial += 1;
        self.fold_fx = Some(crate::fold_fx::PendingFx {
            serial: self.fx_serial,
            chevron: (self.view.row_of_point(self.lines(cx), self.point), shift > 0),
            at: cx.background_executor().now(),
        });
    }

    /// The fold is recent enough for its effects, and row `ix` is on screen (not just in the list's
    /// overdraw): the effect set is bounded by the viewport, never by the file.
    fn fx_fresh(&self, ix: usize, p: &crate::fold_fx::PendingFx, hook: &crate::fold_fx::FoldFxHook, cx: &App) -> bool {
        let age = cx.background_executor().now().saturating_duration_since(p.at);
        if age.as_millis() as u64 > hook.window_ms {
            return false;
        }
        match self.fx_rows {
            Some((top, shown)) => ix >= top && ix < top + shown,
            None => true,
        }
    }

    /// The gutter chevron of the heading that just folded or unfolded, while its effect is current.
    fn chevron_el(&mut self, ix: usize, pad: Pixels, cx: &App) -> Option<AnyElement> {
        use crate::fold_fx::{ChevronReq, FxLog};
        let (hook, p) = (self.fx_hook.clone()?, self.fold_fx.clone()?);
        let (row, opening) = p.chevron;
        if row != ix || !self.fx_fresh(ix, &p, &hook, cx) {
            return None;
        }
        let req = ChevronReq { serial: p.serial, row, opening };
        self.fx_log.push(FxLog::Chevron(req));
        let left = (f32::from(pad) - 38.).max(0.);
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(if ix == 0 { px(VERTICAL_PAD) } else { px(0.) })
                .w(px(16.))
                .h(self.theme.line_height)
                .flex()
                .items_center()
                .justify_center()
                .text_color(self.theme.fg.opacity(0.55))
                .child((hook.chevron)(&req, cx))
                .into_any_element(),
        )
    }

    // Folding and narrowing. The cycles keep the view's repeat state; everything else clears it.

    /// How Tab acts on a heading (the `tab_fold` setting).
    pub fn set_tab_fold(&mut self, t: org_view::TabFold) {
        self.view.set_tab_fold(t);
    }

    fn cycle_local(&mut self, cx: &mut Context<Self>) {
        if self.table_cell(false, cx) {
            return;
        }
        self.recenter_step = 0;
        if let Some(ch) = self.view.cycle_local(self.document(cx), self.lines(cx), self.point) {
            self.changed(ch.clone(), cx);
            self.note_fold(&ch, cx);
        }
    }

    fn cycle_global(&mut self, cx: &mut Context<Self>) {
        if self.table_cell(true, cx) {
            return;
        }
        self.recenter_step = 0;
        let ch = self.view.cycle_global(self.document(cx), self.lines(cx));
        self.changed(ch.clone(), cx);
    }

    fn narrow_subtree(&mut self, cx: &mut Context<Self>) {
        self.recenter_step = 0;
        if let Some(ch) = self.view.narrow_to_subtree(self.document(cx), self.lines(cx), self.point) {
            self.changed(ch.clone(), cx);
            if let Some(t) = self.narrowed_title(cx) {
                cx.emit(EditorEvent::Message(format!("Narrowed to {t}")));
            }
        }
    }

    /// Narrow to heading `idx`'s subtree (revealing it first, point at its start). The sidebar's narrow icon.
    pub fn narrow_to_heading(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.jump_to_heading(idx, cx);
        self.narrow_subtree(cx);
    }

    /// Title of the heading the view is narrowed to (the narrowed range's first heading).
    pub fn narrowed_title(&self, cx: &App) -> Option<String> {
        let idx = self.narrowed_heading(cx)?;
        Some(self.title_of(idx, cx))
    }

    fn title_of(&self, idx: usize, cx: &App) -> String {
        let t = self.document(cx).text[self.document(cx).outline.headlines[idx].title.clone()].trim();
        t.chars().map(|c| if matches!(c, '\u{00A0}' | '\u{202F}' | '\u{2009}' | '\u{2007}') { ' ' } else { c }).collect()
    }

    /// Outline index of the narrowed view's top heading.
    pub fn narrowed_heading(&self, cx: &App) -> Option<usize> {
        let range = self.view.narrowed()?;
        org_core::heading_index_at(&self.document(cx).outline, range.start)
    }

    /// Outline index of the heading drawn on row `row`.
    fn heading_of_row(&self, row: usize, cx: &App) -> Option<usize> {
        let r = self.view.rows().get(row)?;
        match self.lines(cx).lines.get(r.line)?.kind {
            LineKind::Heading(hi) => Some(hi),
            _ => None,
        }
    }

    /// The row the mouse is over (last hover event).
    pub fn hovered_row(&self) -> Option<usize> {
        self.hovered
    }

    /// Whether row `row`'s heading bullet is drawn: on hover, and always on the narrowed view's top heading.
    pub fn bullet_visible(&self, row: usize, cx: &App) -> bool {
        match self.heading_of_row(row, cx) {
            Some(hi) => self.hovered == Some(row) || self.narrowed_heading(cx) == Some(hi) || self.heading_mark(row, cx).is_some(),
            None => false,
        }
    }

    /// A click on row `row`'s heading bullet: widen on the top bullet of a narrowed view, else narrow to it.
    pub fn click_bullet(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(hi) = self.heading_of_row(row, cx) else { return };
        if self.narrowed_heading(cx) == Some(hi) {
            self.widen(cx);
        } else {
            self.narrow_to_heading(hi, cx);
        }
    }

    fn set_hovered(&mut self, row: usize, on: bool, cx: &mut Context<Self>) {
        let next = if on { Some(row) } else if self.hovered == Some(row) { None } else { self.hovered };
        if next != self.hovered {
            self.hovered = next;
            cx.notify();
        }
    }

    /// Draw `mark` for a heading drag, or nothing. It goes by itself when the rows change.
    pub fn set_drop_mark(&mut self, mark: Option<crate::heading_drag::Mark>, cx: &mut Context<Self>) {
        if self.drop_mark != mark {
            self.drop_mark = mark;
            cx.notify();
        }
    }

    /// The mark being drawn.
    pub fn drop_mark(&self) -> Option<crate::heading_drag::Mark> {
        self.drop_mark
    }

    /// Remove the narrowing, if any.
    pub fn widen_view(&mut self, cx: &mut Context<Self>) {
        self.widen(cx);
    }

    fn widen(&mut self, cx: &mut Context<Self>) {
        self.recenter_step = 0;
        if let Some(ch) = self.view.widen(self.document(cx), self.lines(cx)) {
            self.changed(ch.clone(), cx);
            cx.emit(EditorEvent::Message("Widened".to_string()));
        }
    }

    // Motion.

    fn row_line(&self, row: usize, cx: &App) -> org_view::LineInfo {
        self.lines(cx).lines[self.view.rows()[row].line]
    }

    /// Display column of point on its row.
    fn column(&mut self, cx: &App) -> usize {
        let r = self.view.row_of_point(self.lines(cx), self.point);
        let row = self.view.rows()[r];
        self.styler.line(self.document(cx), self.lines(cx), &row, Some(self.point)).display_of(self.point)
    }

    pub(crate) fn vertical(&mut self, rows: isize, cx: &mut Context<Self>) {
        self.other_command();
        if self.view.rows().is_empty() {
            return;
        }
        let goal = match self.goal {
            Some(g) => g,
            None => self.column(cx),
        };
        let cur = self.view.row_of_point(self.lines(cx), self.point);
        let target = (cur as isize + rows).clamp(0, self.view.rows().len() as isize - 1) as usize;
        if target != cur {
            let row = self.view.rows()[target];
            let line = self.styler.line(self.document(cx), self.lines(cx), &row, None);
            let info = self.lines(cx).lines[row.line];
            let raw = line.raw_of(goal.min(line.text.len())).clamp(info.start, info.end);
            self.move_to(raw, cx);
        }
        self.goal = Some(goal);
    }

    pub(crate) fn page_rows(&self) -> isize {
        let h = self.list.viewport_bounds().size.height;
        let lh = self.theme.line_height;
        let n = if h > px(0.) { (h / lh) as isize } else { 20 };
        (n - 2).max(1)
    }

    pub(crate) fn left(&mut self, cx: &mut Context<Self>) {
        self.other_command();
        self.goal = None;
        if self.view.rows().is_empty() {
            return;
        }
        let r = self.view.row_of_point(self.lines(cx), self.point);
        let info = self.row_line(r, cx);
        if self.point > info.start {
            let mut p = self.point - 1;
            while !self.document(cx).text.is_char_boundary(p) {
                p -= 1;
            }
            self.move_to(p, cx);
        } else if r > 0 {
            let end = self.row_line(r - 1, cx).end;
            self.move_to(end, cx);
        }
    }

    pub(crate) fn right(&mut self, cx: &mut Context<Self>) {
        self.other_command();
        self.goal = None;
        if self.view.rows().is_empty() {
            return;
        }
        let r = self.view.row_of_point(self.lines(cx), self.point);
        let info = self.row_line(r, cx);
        if self.point < info.end {
            let mut p = self.point + 1;
            while !self.document(cx).text.is_char_boundary(p) {
                p += 1;
            }
            self.move_to(p, cx);
        } else if r + 1 < self.view.rows().len() {
            let start = self.row_line(r + 1, cx).start;
            self.move_to(start, cx);
        }
    }

    pub(crate) fn line_edge(&mut self, end: bool, cx: &mut Context<Self>) {
        self.other_command();
        self.goal = None;
        if self.view.rows().is_empty() {
            return;
        }
        let info = self.row_line(self.view.row_of_point(self.lines(cx), self.point), cx);
        self.move_to(if end { info.end } else { info.start }, cx);
    }

    pub(crate) fn doc_edge(&mut self, end: bool, cx: &mut Context<Self>) {
        self.other_command();
        self.goal = None;
        let n = self.view.rows().len();
        if n == 0 {
            return;
        }
        let p = if end { self.row_line(n - 1, cx).end } else { self.row_line(0, cx).start };
        self.move_to(p, cx);
    }

    /// Raw offset under display byte `display` of `row`.
    fn raw_at(&mut self, row: usize, display: usize, cx: &App) -> Option<usize> {
        let r = self.view.rows().get(row).copied()?;
        let line = self.styler.line(self.document(cx), self.lines(cx), &r, Some(self.point));
        let info = self.lines(cx).lines[r.line];
        Some(line.raw_of(display.min(line.text.len())).clamp(info.start, info.end))
    }

    /// The mouse moved over the editor: find the link under it among the drawn rows.
    fn mouse_hover(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if e.pressed_button.is_some() || self.drag_anchor.is_some() {
            return self.drop_link_hover(cx);
        }
        // Only a glyph under the mouse counts, never the nearest one.
        let hit = self.drawn.hits.borrow().iter().find(|(_, h)| h.0.contains(&e.position)).and_then(|(ix, h)| {
            let (bounds, lh, lines) = h;
            let display = lines.first()?.index_for_position(e.position - bounds.origin, *lh).ok()?;
            Some((*ix, display, bounds.origin, *lh, lines.clone()))
        });
        let Some((row, display, origin, lh, lines)) = hit else {
            return self.hover_link_at(None, |_| Point::default(), cx);
        };
        let Some(r) = self.view.rows().get(row).copied() else { return };
        let line = self.styler.line(self.document(cx), self.lines(cx), &r, Some(self.point));
        let raw = self.raw_at(row, display, cx);
        let anchor = |start: usize| {
            let at = lines.first().and_then(|l| l.position_for_index(line.display_of(start).min(l.len()), lh)).unwrap_or_default();
            point(origin.x + at.x, origin.y + at.y + lh)
        };
        self.hover_link_at(raw, anchor, cx);
    }

    /// A left press on `row` at display byte `display`.
    fn press(&mut self, row: usize, display: usize, e: &MouseDownEvent, cx: &mut Context<Self>) {
        self.drop_link_hover(cx);
        let Some(raw) = self.raw_at(row, display, cx) else { return };
        if e.modifiers.secondary(cx) && e.click_count < 2 && self.follow_link_at(raw, cx) {
            return;
        }
        self.other_command();
        self.goal = None;
        self.drag_anchor = None;
        if e.click_count >= 2 {
            self.select_word_at(raw, cx);
        } else if e.modifiers.shift {
            let anchor = self.mark.map_or(self.point, |(m, _)| m);
            self.mark = Some((anchor, crate::select::MarkKind::Shift));
            self.drag_anchor = Some(anchor);
            self.move_to(raw, cx);
        } else {
            self.clear_mark(cx);
            self.drag_anchor = Some(raw);
            self.move_to(raw, cx);
        }
    }

    /// The pointer moved over `row` with the left button down after a press.
    fn drag(&mut self, row: usize, display: usize, cx: &mut Context<Self>) {
        let (Some(anchor), Some(raw)) = (self.drag_anchor, self.raw_at(row, display, cx)) else { return };
        self.other_command();
        self.goal = None;
        self.mark = Some((anchor, crate::select::MarkKind::Shift));
        self.move_to(raw, cx);
        cx.notify();
    }

    /// Size multiple of row `ix`: a heading drawn without its stars is scaled by its level, any other row is 1.
    fn row_mult(&self, ix: usize, cx: &App) -> f32 {
        let lines = self.lines(cx);
        match self.view.rows().get(ix).map(|row| lines.lines[row.line].kind) {
            Some(LineKind::Heading(hi)) if self.display.hide_stars && !self.display.show_markup => {
                self.theme.heading(self.document(cx).outline.headlines[hi].level).0
            }
            _ => 1.0,
        }
    }

    fn row_element(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.view.rows().get(ix).copied() else {
            return div().into_any_element();
        };
        let line = self.styler.line(self.document(cx), self.lines(cx), &row, Some(self.point));
        let info = self.lines(cx).lines[row.line];
        let caret = (info.start <= self.point && self.point <= info.end).then(|| line.display_of(self.point));
        let row_face = match info.kind {
            LineKind::BlockBegin(_) | LineKind::BlockBody(_) | LineKind::BlockEnd(_) | LineKind::FixedWidth => {
                Some(Face::Block)
            }
            LineKind::Table => Some(Face::Table),
            _ => None,
        };
        let mult = self.row_mult(ix, cx);
        let this = cx.entity().downgrade();
        let drag_this = this.clone();
        let focus = self.focus.clone();
        let pad = px(side_pad(self.pane_w, self.measure));
        let last = ix + 1 == self.view.rows().len();
        let marks: Vec<std::ops::Range<usize>> = self
            .marks
            .iter()
            .filter(|m| m.start < info.end && m.end > info.start && m.start < m.end)
            .map(|m| {
                let (a, b) = (m.start.max(info.start), m.end.min(info.end));
                line.display_of(a)..line.display_of(b - 1) + 1
            })
            .collect();
        let selected: Vec<std::ops::Range<usize>> = self
            .selection()
            .into_iter()
            .chain(self.find.as_ref().and_then(|f| f.current_range()))
            .filter(|m| m.start < info.end && m.end > info.start)
            .map(|m| {
                let (a, b) = (m.start.max(info.start), m.end.min(info.end));
                line.display_of(a)..line.display_of(b - 1) + 1
            })
            .collect();
        let underlines: Vec<std::ops::Range<usize>> = self
            .marked
            .iter()
            .filter(|m| m.start < info.end && m.end > info.start && m.start < m.end)
            .map(|m| {
                let (a, b) = (m.start.max(info.start), m.end.min(info.end));
                line.display_of(a)..line.display_of(b - 1) + 1
            })
            .collect();
        let reveal = self.reveal_req(ix, row.line, &line, cx);
        let el = RowElement::new(line.clone(), self.theme.clone(), ix, self.drawn.clone(), caret, row_face, mult)
            .on_press(Rc::new(move |display, e, window, cx| {
                focus.focus(window, cx);
                this.update(cx, |ed, cx| ed.press(ix, display, e, cx)).ok();
            }))
            .on_drag(Rc::new(move |display, _, cx| {
                drag_this.update(cx, |ed, cx| ed.drag(ix, display, cx)).ok();
            }))
            .selected(selected)
            .marks(marks, self.mark_color)
            .underlines(underlines)
            .caret_style(self.caret_style, self.caret_live())
            .caret_look(self.look.0, self.look.1, cx.background_executor().now());
        let dim = self.lit.as_ref().is_some_and(|l| info.start < l.start || info.end > l.end);
        let el = if dim { el.alpha(FADE_ALPHA) } else { el };
        let el = match reveal {
            Some((hook, req)) => {
                let spans = req.spans.clone();
                (hook.row)(&req, Box::new(move |a| el.fade(spans, a).into_any_element()), cx)
            }
            None => el.into_any_element(),
        };
        let mut d = div().id(("org-row", ix)).relative().w_full().pl(pad).pr(pad);
        if ix == 0 {
            d = d.pt(px(VERTICAL_PAD));
        }
        if last {
            d = d.pb(px(VERTICAL_PAD));
        }
        let bullet = self.bullet_visible(ix, cx).then(|| self.bullet_el(ix, pad, cx));
        let hover_this = cx.entity().downgrade();
        let is_heading = matches!(info.kind, LineKind::Heading(_));
        let d = if is_heading {
            d.on_hover(move |on, _, cx| {
                hover_this.update(cx, |ed, cx| ed.set_hovered(ix, *on, cx)).ok();
            })
        } else {
            d
        };
        // A heading row is a drop zone for a carried heading. Emit only: the host may update any view.
        let d = if is_heading {
            d.on_drag_move(cx.listener(move |_, e: &DragMoveEvent<HeadingDrag>, _, cx| {
                if e.bounds.contains(&e.event.position) && e.bounds.size.height > px(0.) {
                    let frac = (e.event.position.y - e.bounds.origin.y) / e.bounds.size.height;
                    cx.emit(EditorEvent::HeadingHover { row: ix, frac });
                }
            }))
            .on_drop(cx.listener(move |_, _: &HeadingDrag, _, cx| {
                cx.stop_propagation();
                cx.emit(EditorEvent::HeadingDrop { row: ix });
            }))
        } else {
            d
        };
        let row = d.child(el).children(bullet).children(self.drop_mark.and_then(|m| mark_el(m, ix, pad, cx)));
        let row = match self.chevron_el(ix, pad, cx) {
            Some(c) => row.child(c),
            None => row,
        };
        let cw = f32::from(self.theme.size) * 0.55;
        let row = self.list_wrap(ix, row.into_any_element(), f32::from(pad), cw, &|o| line.display_of(o), cx);
        self.move_wrap(ix, row, cx)
    }

    /// The heading bullet of row `ix`, in the left gutter (the text column does not move). The narrowed view's top
    /// heading draws filled with a halo and widens; any other bullet narrows to its heading.
    fn bullet_el(&self, ix: usize, pad: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let top = self.heading_of_row(ix, cx).is_some_and(|hi| self.narrowed_heading(cx) == Some(hi));
        let mark = self.heading_mark(ix, cx);
        let colour = mark.as_ref().and_then(|m| m.color).unwrap_or(self.theme.heading_colors[0]);
        let styled_dot = mark.as_ref().is_some_and(|m| m.color.is_some());
        let glyph = mark.as_ref().and_then(|m| m.icon);
        let (dot, halo) = (px(8.), px(18.));
        let left = (f32::from(pad) - 22.).max(2.);
        let line_h = self.theme.line_height * self.row_mult(ix, cx);
        let (fg, bg) = (self.theme.fg, self.theme.bg);
        // A press that moves becomes a drag (GPUI then drops the click, so a still click narrows as before).
        let carried = self.heading_of_row(ix, cx).map(|heading| {
            let doc = self.document(cx);
            let title = doc.outline.headlines.get(heading).map(|h| doc.text[h.title.clone()].to_string()).unwrap_or_default();
            (HeadingDrag { buffer: self.buffer.entity_id(), heading, version: self.version(cx) }, SharedString::from(title))
        });
        let this = cx.entity().downgrade();
        let mut hit = div()
            .id(("heading-bullet", ix))
            .debug_selector(move || format!("heading-bullet-{ix}"))
            .absolute()
            .left(px(left))
            .top(if ix == 0 { px(VERTICAL_PAD) } else { px(0.) })
            .w(halo)
            .h(line_h)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |ed, _, _, cx| {
                cx.stop_propagation();
                ed.click_bullet(ix, cx);
            }))
            .child(
                div()
                    .size(if top { halo - px(2.) } else { dot })
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(top, |d| d.bg(colour.opacity(0.25)))
                    .child(match glyph {
                        Some(icon) => div()
                            .debug_selector(move || format!("heading-icon-{ix}"))
                            .flex_none()
                            .child(gpui_kit::component::Icon::new(icon).size(px(14.)).text_color(colour))
                            .into_any_element(),
                        None => div().size(dot).rounded_full().bg(if top || styled_dot { colour } else { colour.opacity(0.55) }).into_any_element(),
                    }),
            );
        // The dot says what a click does: widen on the narrowed view's top heading, narrow anywhere else.
        let tip = if top { "Widen" } else { "Narrow" };
        hit = hit.tooltip(move |_, cx| cx.new(|_| BulletTip { text: tip, fg, bg }).into());
        if let Some((drag, title)) = carried {
            hit = hit.on_drag(drag, move |d, _, _, cx| {
                let (heading, version) = (d.heading, d.version);
                this.update(cx, |_, cx| cx.emit(EditorEvent::HeadingDragStart { heading, version })).ok();
                cx.new(|_| DragGhost { title: title.clone(), fg, bg })
            });
        }
        hit.with_animation(("bullet-fade", ix), Animation::new(std::time::Duration::from_millis(120)), |d, t| d.opacity(t))
            .into_any_element()
    }
}

/// A heading bullet's tooltip: "Narrow", or "Widen" on the narrowed view's top bullet.
struct BulletTip {
    text: &'static str,
    fg: Hsla,
    bg: Hsla,
}

impl Render for BulletTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px_2().py_1().rounded_md().bg(self.bg).text_color(self.fg).border_1().border_color(self.fg.opacity(0.2)).text_size(px(12.)).child(self.text)
    }
}

impl EventEmitter<EditorEvent> for OrgEditor {}
impl EventEmitter<crate::motion::MotionEvent> for OrgEditor {}

impl Render for OrgEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        let this = cx.entity();
        let input = this.clone();
        let focus = self.focus.clone();
        self.drawn.rows.borrow_mut().clear();
        self.fx_log.clear();
        self.list_log.clear();
        self.reveal_log.clear();
        self.move_log.clear();
        let h = f32::from(self.list.viewport_bounds().size.height).max(self.pane_h);
        self.fx_rows = (h > 0.).then(|| (self.list.logical_scroll_top().item_ix, (h / f32::from(self.theme.line_height)).ceil() as usize + 1));
        self.drawn.quads.borrow_mut().clear();
        self.drawn.hits.borrow_mut().clear();
        self.drawn.carets.borrow_mut().clear();
        *self.drawn.caret_line.borrow_mut() = None;
        *self.drawn.caret_shape.borrow_mut() = None;
        *self.drawn.caret_origin.borrow_mut() = None;
        let ms = self.drawn.paint_ms.replace(0.0);
        if ms > 0.0 {
            self.frame_ms = ms;
        }
        self.drawn.glide.borrow_mut().enabled = self.glide_on();
        div()
            .id("org-editor")
            .debug_selector(|| "org-editor".to_string())
            .key_context("OrgEditor")
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|t, e, _, cx| t.mouse_hover(e, cx)))
            .on_hover(cx.listener(|t, on: &bool, _, cx| {
                if !on {
                    t.drop_link_hover(cx);
                }
            }))
            .on_scroll(cx.listener(|t, _, _, cx| t.drop_link_hover(cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|t, _, _, _| t.drag_anchor = None))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|t, _, _, _| t.drag_anchor = None))
            .on_action(cx.listener(|t, _: &CycleLocal, _, cx| t.cycle_local(cx)))
            .on_action(cx.listener(|t, _: &CycleGlobal, _, cx| t.cycle_global(cx)))
            .on_action(cx.listener(|t, _: &NarrowSubtree, _, cx| t.narrow_subtree(cx)))
            .on_action(cx.listener(|t, _: &Widen, _, cx| t.widen(cx)))
            .on_action(cx.listener(|t, _: &Recenter, _, cx| t.recenter(cx)))
            .on_action(cx.listener(|t, _: &Up, _, cx| t.plain_motion(cx, |t, cx| t.vertical(-1, cx))))
            .on_action(cx.listener(|t, _: &Down, _, cx| t.plain_motion(cx, |t, cx| t.vertical(1, cx))))
            .on_action(cx.listener(|t, _: &PageUp, _, cx| t.plain_motion(cx, |t, cx| t.vertical(-t.page_rows(), cx))))
            .on_action(cx.listener(|t, _: &PageDown, _, cx| t.plain_motion(cx, |t, cx| t.vertical(t.page_rows(), cx))))
            .on_action(cx.listener(|t, _: &Left, _, cx| t.plain_motion(cx, |t, cx| t.left(cx))))
            .on_action(cx.listener(|t, _: &Right, _, cx| t.plain_motion(cx, |t, cx| t.right(cx))))
            .on_action(cx.listener(|t, _: &LineStart, _, cx| t.plain_motion(cx, |t, cx| t.line_edge(false, cx))))
            .on_action(cx.listener(|t, _: &LineEnd, _, cx| t.plain_motion(cx, |t, cx| t.line_edge(true, cx))))
            .on_action(cx.listener(|t, _: &DocStart, _, cx| t.plain_motion(cx, |t, cx| t.doc_edge(false, cx))))
            .on_action(cx.listener(|t, _: &DocEnd, _, cx| t.plain_motion(cx, |t, cx| t.doc_edge(true, cx))))
            .on_action(cx.listener(|t, _: &WordLeft, _, cx| t.plain_motion(cx, |t, cx| t.word_left(cx))))
            .on_action(cx.listener(|t, _: &WordRight, _, cx| t.plain_motion(cx, |t, cx| t.word_right(cx))))
            .on_action(cx.listener(|t, _: &SetMark, _, cx| t.set_mark_command(cx)))
            .on_action(cx.listener(|t, _: &ExchangePointAndMark, _, cx| t.exchange_point_and_mark(cx)))
            .on_action(cx.listener(|t, _: &KeyboardQuit, _, cx| t.keyboard_quit(cx)))
            .on_action(cx.listener(|t, _: &SelectAll, _, cx| t.select_all(cx)))
            .on_action(cx.listener(|t, _: &SelectLeft, _, cx| t.shifted_motion(cx, |t, cx| t.left(cx))))
            .on_action(cx.listener(|t, _: &SelectRight, _, cx| t.shifted_motion(cx, |t, cx| t.right(cx))))
            .on_action(cx.listener(|t, _: &SelectUp, _, cx| t.shifted_motion(cx, |t, cx| t.vertical(-1, cx))))
            .on_action(cx.listener(|t, _: &SelectDown, _, cx| t.shifted_motion(cx, |t, cx| t.vertical(1, cx))))
            .on_action(cx.listener(|t, _: &SelectLineStart, _, cx| t.shifted_motion(cx, |t, cx| t.line_edge(false, cx))))
            .on_action(cx.listener(|t, _: &SelectLineEnd, _, cx| t.shifted_motion(cx, |t, cx| t.line_edge(true, cx))))
            .on_action(cx.listener(|t, _: &SelectDocStart, _, cx| t.shifted_motion(cx, |t, cx| t.doc_edge(false, cx))))
            .on_action(cx.listener(|t, _: &SelectDocEnd, _, cx| t.shifted_motion(cx, |t, cx| t.doc_edge(true, cx))))
            .on_action(cx.listener(|t, _: &SelectWordLeft, _, cx| t.shifted_motion(cx, |t, cx| t.word_left(cx))))
            .on_action(cx.listener(|t, _: &SelectWordRight, _, cx| t.shifted_motion(cx, |t, cx| t.word_right(cx))))
            .on_action(cx.listener(|t, _: &ShiftLeft, _, cx| t.shift_horizontal(false, cx)))
            .on_action(cx.listener(|t, _: &ShiftRight, _, cx| t.shift_horizontal(true, cx)))
            .on_action(cx.listener(|t, _: &ShiftControlLeft, _, cx| t.shift_todo(TodoHow::PrevSet, cx, |t, cx| t.word_left(cx))))
            .on_action(cx.listener(|t, _: &Promote, _, cx| t.promote(cx)))
            .on_action(cx.listener(|t, _: &Demote, _, cx| t.demote(cx)))
            .on_action(cx.listener(|t, _: &PromoteSubtree, _, cx| t.promote_subtree(cx)))
            .on_action(cx.listener(|t, _: &DemoteSubtree, _, cx| t.demote_subtree(cx)))
            .on_action(cx.listener(|t, _: &MoveSubtreeUp, _, cx| t.move_subtree_up(cx)))
            .on_action(cx.listener(|t, _: &MoveSubtreeDown, _, cx| t.move_subtree_down(cx)))
            .on_action(cx.listener(|t, _: &InsertHeading, _, cx| t.insert_heading(cx)))
            .on_action(cx.listener(|t, _: &InsertHeadingAlways, _, cx| t.insert_heading_always(cx)))
            .on_action(cx.listener(|t, _: &InsertTodoHeading, _, cx| t.insert_todo_heading(cx)))
            .on_action(cx.listener(|t, _: &Refile, _, cx| t.refile(cx)))
            .on_action(cx.listener(|t, _: &FollowLink, _, cx| t.follow_link(cx)))
            .on_action(cx.listener(|t, _: &CtrlCCtrlC, _, cx| t.ctrl_c_ctrl_c(cx)))
            .on_action(cx.listener(|t, _: &ToggleCheckbox, _, cx| t.toggle_checkbox_cmd(cx)))
            .on_action(cx.listener(|t, _: &CtrlCMinus, _, cx| t.ctrl_c_minus(cx)))
            .on_action(cx.listener(|t, _: &Timestamp, _, cx| t.ask_date(DatePurpose::Insert { active: true }, cx)))
            .on_action(cx.listener(|t, _: &TimestampInactive, _, cx| t.ask_date(DatePurpose::Insert { active: false }, cx)))
            .on_action(cx.listener(|t, _: &Schedule, _, cx| t.ask_date(DatePurpose::Schedule, cx)))
            .on_action(cx.listener(|t, _: &Deadline, _, cx| t.ask_date(DatePurpose::Deadline, cx)))
            .on_action(cx.listener(|t, _: &RemoveSchedule, _, cx| t.remove_schedule(cx)))
            .on_action(cx.listener(|t, _: &RemoveDeadline, _, cx| t.remove_deadline(cx)))
            .on_action(cx.listener(|t, _: &OrgPriority, _, cx| t.ask_priority(cx)))
            .on_action(cx.listener(|t, _: &TableCreate, _, cx| t.table_create(cx)))
            .on_action(cx.listener(|t, _: &ShiftMetaUp, _, cx| t.shift_meta(true, cx)))
            .on_action(cx.listener(|t, _: &ShiftMetaDown, _, cx| t.shift_meta(false, cx)))
            .on_action(cx.listener(|t, _: &TableHlineMove, _, cx| t.table_hline_move(cx)))
            .on_action(cx.listener(|t, _: &ShiftUp, _, cx| t.shift_vertical(true, cx)))
            .on_action(cx.listener(|t, _: &ShiftDown, _, cx| t.shift_vertical(false, cx)))
            .on_action(cx.listener(|t, _: &Todo, _, cx| t.todo_command(cx)))
            .on_action(cx.listener(|_, _: &EditTodoKeywords, _, cx| cx.emit(EditorEvent::EditTodoKeywords)))
            .on_action(cx.listener(|t, _: &ShiftControlRight, _, cx| t.shift_todo(TodoHow::NextSet, cx, |t, cx| t.word_right(cx))))
            .on_action(cx.listener(|t, _: &Undo, _, cx| t.undo(cx)))
            .on_action(cx.listener(|t, _: &Redo, _, cx| t.redo(cx)))
            .on_action(cx.listener(|t, _: &Cut, _, cx| t.cut(cx)))
            .on_action(cx.listener(|t, _: &Copy, _, cx| t.copy(cx)))
            .on_action(cx.listener(|t, _: &Paste, _, cx| t.paste(cx)))
            .on_action(cx.listener(|t, _: &YankPop, _, cx| t.yank_pop(cx)))
            .on_action(cx.listener(|t, _: &KillLine, _, cx| t.kill_line(cx)))
            .on_action(cx.listener(|t, _: &KillWord, _, cx| t.kill_word(cx)))
            .on_action(cx.listener(|t, _: &BackwardKillWord, _, cx| t.backward_kill_word(cx)))
            .on_action(cx.listener(|t, _: &OpenLine, _, cx| t.open_line(cx)))
            .on_action(cx.listener(|t, _: &Newline, _, cx| t.newline(cx)))
            .on_action(cx.listener(|t, _: &DeleteBackward, _, cx| t.delete_backward(cx)))
            .on_action(cx.listener(|t, _: &DeleteForward, _, cx| t.delete_forward(cx)))
            .size_full()
            .bg(self.theme.bg)
            .relative()
            // Reports the pane width; a change re-wraps every row on the next frame.
            .child(
                canvas(
                    move |b, _, cx| {
                        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                        this.update(cx, |e, cx| {
                            e.set_pane_width(w, cx);
                            e.set_pane_height(h, cx);
                        });
                    },
                    move |bounds, _, window, cx| {
                        window.handle_input(&focus, ElementInputHandler::new(bounds, input), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                list(self.list.clone(), cx.processor(|this, ix, _, cx| this.row_element(ix, cx)))
                    .size_full(),
            )
            .vertical_scrollbar(&self.scroll_handle())
    }
}

// Plan 8, Task 5: checkbox, TODO and finished-list motion. Paint only: the text, rows, caret and bytes
// are final when `apply_op` returns; these only decide which drawn rows ask the list hook.
impl OrgEditor {
    /// Remember the motion events of an op just applied (offsets are in the new text). Events naming a
    /// place that is not in the text are dropped; a newer event of one class on one place retargets
    /// the live effect instead of starting a second.
    pub(crate) fn note_list_fx(&mut self, events: &[crate::motion::MotionEvent], cx: &App) {
        use crate::list_fx::{ListFxKind as K, PendingList};
        use crate::motion::MotionEvent as E;
        let Some(window) = self.list_hook.as_ref().map(|h| h.window_ms) else { return };
        let now = cx.background_executor().now();
        let age = |at: std::time::Instant| now.saturating_duration_since(at).as_millis() as u64;
        self.list_fx.retain(|p| age(p.at) < window);
        let mut adds: Vec<(usize, K, usize)> = Vec::new(); // offset, kind, keyword width in bytes
        for ev in events {
            let at = |o: usize| o < self.document(cx).text.len() && self.document(cx).text.is_char_boundary(o);
            match ev {
                E::CheckboxToggled { offset, checked, .. } if at(*offset) => adds.push((*offset, K::Tick { checked: *checked }, 3)),
                E::ListFinished { offset, from_user: true, .. } if at(*offset) => adds.push((*offset, K::Burst, 0)),
                E::TodoChanged { offset, from, to, .. } if at(*offset) => {
                    let kw = from.iter().chain(to.iter()).map(String::len).max().unwrap_or(0);
                    let done = |k: &Option<String>| k.as_deref().is_some_and(|k| self.document(cx).settings.is_done(k));
                    let (was, is) = (done(from), done(to));
                    adds.push((*offset, K::Press, kw));
                    adds.push((*offset, K::Crossfade, kw));
                    if is && !was {
                        adds.push((*offset, K::Sweep { reverse: false }, kw));
                    } else if was && !is {
                        adds.push((*offset, K::Sweep { reverse: true }, kw));
                    }
                    let closed_now = self.closed_line_after(*offset, cx).is_some();
                    if is && !was && closed_now {
                        adds.push((*offset, K::ClosedSlide { show: true }, kw));
                    } else if was && !is && !closed_now {
                        adds.push((*offset, K::ClosedSlide { show: false }, kw));
                    }
                }
                E::TableRealigned { first_row, last_row, .. } if at(*first_row) && at(*last_row) && first_row <= last_row => {
                    adds.push((*first_row, K::Flash { to: *last_row }, 0));
                }
                _ => {}
            }
        }
        let version = self.version(cx);
        for (offset, kind, kw) in adds {
            let live = self.list_fx.iter().position(|p| p.offset == offset && p.kind.class() == kind.class());
            // A retarget keeps its clock (and its element state); anything older starts afresh.
            let (epoch, at) = match live {
                Some(i) => (self.list_fx[i].epoch, self.list_fx[i].at),
                None => {
                    self.list_gen += 1;
                    (self.list_gen, now)
                }
            };
            self.list_fx.retain(|p| !(p.offset == offset && p.kind.class() == kind.class()));
            self.list_fx.push(PendingList { offset, kind, kw, epoch, at, version });
        }
    }

    /// The start of the line right after the heading line at `heading_start`, when it is a `CLOSED:` line.
    fn closed_line_after(&self, heading_start: usize, cx: &App) -> Option<usize> {
        let line = self.lines(cx).line_at(heading_start);
        let next = self.lines(cx).lines.get(line + 1)?;
        self.document(cx).text.get(next.start..next.end)?.trim_start().starts_with("CLOSED:").then_some(next.start)
    }

    /// Whether the pending effect paints on row `ix`: the table flash on every row of its lines, the
    /// others on their one row.
    fn list_hits(&self, p: &crate::list_fx::PendingList, ix: usize, cx: &App) -> bool {
        match p.kind {
            crate::list_fx::ListFxKind::Flash { to } => {
                let lines = self.lines(cx).line_at(p.offset)..=self.lines(cx).line_at(to);
                self.view.rows().get(ix).is_some_and(|r| lines.contains(&r.line))
            }
            _ => self.list_row(p, cx) == Some(ix),
        }
    }

    /// The row a pending effect paints on, when that row exists (is not folded away).
    fn list_row(&self, p: &crate::list_fx::PendingList, cx: &App) -> Option<usize> {
        let anchor = match p.kind {
            crate::list_fx::ListFxKind::ClosedSlide { show: true } => self.closed_line_after(p.offset, cx)?,
            _ => p.offset,
        };
        let ix = self.view.row_of_point(self.lines(cx), anchor);
        (self.view.rows().get(ix)?.line == self.lines(cx).line_at(anchor)).then_some(ix)
    }

    /// Row `ix` wrapped in the list hook's effects that name it, while they are current and the row is on
    /// screen (the effect set is bounded by the viewport). `display_of` maps a raw offset to a display
    /// column of this row; widths are estimated from the font size (paint only).
    fn list_wrap(&mut self, ix: usize, el: AnyElement, pad: f32, cw: f32, display_of: &dyn Fn(usize) -> usize, cx: &App) -> AnyElement {
        use crate::list_fx::{ListFxKind as K, ListFxReq};
        let Some(hook) = self.list_hook.clone() else { return el };
        if self.list_fx.is_empty() {
            return el;
        }
        let now = cx.background_executor().now();
        let version = self.version(cx);
        self.list_fx.retain(|p| p.version == version && (now.saturating_duration_since(p.at).as_millis() as u64) < hook.window_ms);
        if let Some((top, shown)) = self.fx_rows {
            if ix < top || ix >= top + shown {
                return el;
            }
        }
        let lh = f32::from(self.theme.line_height);
        let max_w = crate::editor::wrap_width(self.pane_w, self.measure);
        let mut el = el;
        for p in self.list_fx.clone() {
            if !self.list_hits(&p, ix, cx) {
                continue;
            }
            let (x, w) = match p.kind {
                K::Tick { .. } => (pad + display_of(p.offset) as f32 * cw, 3.0 * cw),
                K::Press | K::Crossfade => {
                    let start = self.document(cx).text[p.offset..].bytes().take_while(|&b| b == b'*').count() + 1;
                    (pad + display_of(p.offset + start) as f32 * cw, p.kw as f32 * cw)
                }
                K::Sweep { .. } => {
                    let start = p.offset + self.document(cx).text[p.offset..].bytes().take_while(|&b| b == b'*').count() + 1;
                    let end = self.lines(cx).lines[self.lines(cx).line_at(p.offset)].end;
                    let (a, b) = (display_of(start), display_of(end));
                    (pad + a as f32 * cw, (b.saturating_sub(a) as f32 * cw).min(max_w))
                }
                K::ClosedSlide { .. } | K::Burst | K::Flash { .. } => (pad, 0.0),
            };
            let req = ListFxReq { key: (p.offset << 12) | (p.epoch as usize & 0xfff), row: ix, offset: p.offset, kind: p.kind, x: x as i32, w: w as i32, line_height: lh as i32 };
            self.list_log.push(req);
            el = (hook.row)(&req, el, cx);
        }
        el
    }
}

// Plan 8, Task 6: inline reveals. Paint only: the display text is final when the point moves; these
// only say which of its bytes ease in by colour alpha.
impl OrgEditor {
    /// The point is about to move from `old` to `new`: remember what that reveals or conceals on
    /// those two rows. Not on file open (no frame yet) or an edit or reload (the version changed).
    fn note_reveal_fx(&mut self, old: usize, new: usize, cx: &App) {
        use crate::reveal_fx::{PendingReveal, RevealFxKind};
        let version = self.version(cx);
        let edited = std::mem::replace(&mut self.reveal_version, version) != version;
        if edited {
            self.reveal_fx.clear();
        }
        if edited || old == new || self.frames == 0 || self.reveal_hook.is_none() {
            return;
        }
        let at = cx.background_executor().now();
        let (a, b) = (self.lines(cx).line_at(old), self.lines(cx).line_at(new));
        let mut found = Vec::new();
        for line in std::iter::once(a).chain((b != a).then_some(b)) {
            let ix = self.view.row_of_point(self.lines(cx), self.lines(cx).lines[line].start);
            let Some(row) = self.view.rows().get(ix).copied().filter(|r| r.line == line) else { continue };
            let Some(ch) = self.styler.reveal_change(self.document(cx), self.lines(cx), &row, old, new) else { continue };
            self.reveal_serial += 1;
            let kind = if ch.entered { RevealFxKind::Enter } else { RevealFxKind::Leave };
            found.push(PendingReveal { line, kind, ranges: ch.ranges, serial: self.reveal_serial, at, version: self.version(cx) });
        }
        // Nothing changed: what is running keeps running. Else one per row, only these two rows.
        if !found.is_empty() {
            self.reveal_fx.retain(|p| (p.line == a || p.line == b) && found.iter().all(|f| f.line != p.line));
            self.reveal_fx.append(&mut found);
        }
    }

    /// The effect to wrap row `ix` (file line `line`, drawn as `shown`) in, when one is current and
    /// the row is on screen.
    fn reveal_req(&mut self, ix: usize, line: usize, shown: &org_view::DisplayLine, cx: &App) -> Option<(crate::reveal_fx::RevealFxHook, crate::reveal_fx::RevealFxReq)> {
        let hook = self.reveal_hook.clone()?;
        if self.reveal_fx.is_empty() {
            return None;
        }
        let now = cx.background_executor().now();
        let version = self.version(cx);
        self.reveal_fx.retain(|p| p.version == version && (now.saturating_duration_since(p.at).as_millis() as u64) < hook.window_ms);
        if self.fx_rows.is_some_and(|(top, n)| ix < top || ix >= top + n) {
            return None;
        }
        let p = self.reveal_fx.iter().find(|p| p.line == line)?;
        let info = self.lines(cx).lines[line];
        let spans: Vec<_> = p
            .ranges
            .iter()
            .map(|r| shown.display_of(r.start.max(info.start))..shown.display_of(r.end.min(info.end)))
            .filter(|s| s.start < s.end)
            .collect();
        let req = crate::reveal_fx::RevealFxReq { key: p.serial, row: ix, kind: p.kind, spans };
        self.reveal_log.push(req.clone());
        Some((hook, req))
    }
}

// Plan 8, Task 8: a moved heading. Paint only: the text, rows, caret and bytes are final when the
// move returns.
impl OrgEditor {
    /// A move or refile has just been applied: tell the workspace, and remember it for the rows drawn
    /// next. `from` is the old line start and row, `None` for an arrival from another file; `to` is the
    /// heading's line start now.
    pub(crate) fn heading_moved(&mut self, from: Option<(usize, usize)>, to: usize, cx: &mut Context<Self>) {
        if let Some(file) = self.path(cx).cloned() {
            cx.emit(crate::motion::MotionEvent::HeadingMoved { file, from: from.map_or(to, |f| f.0), to });
        }
        if self.move_hook.is_some() {
            self.move_serial += 1;
            self.move_fx = Some(crate::move_fx::PendingMove {
                serial: self.move_serial,
                head: to,
                from_row: from.map(|f| f.1),
                version: self.version(cx),
                at: cx.background_executor().now(),
            });
        }
    }

    /// Row `ix` wrapped in the move hook when it belongs to the moved subtree and is on screen.
    fn move_wrap(&mut self, ix: usize, el: AnyElement, cx: &App) -> AnyElement {
        use crate::move_fx::{MoveFxKind, MoveFxReq};
        let (Some(hook), Some(p)) = (self.move_hook.clone(), self.move_fx.clone()) else { return el };
        let age = cx.background_executor().now().saturating_duration_since(p.at).as_millis() as u64;
        if p.version != self.version(cx) || age >= hook.window_ms {
            self.move_fx = None;
            return el;
        }
        let on_screen = |r: usize| self.fx_rows.is_none_or(|(top, n)| r >= top && r < top + n);
        let first = self.view.row_of_point(self.lines(cx), p.head);
        if !on_screen(ix) || ix < first {
            return el;
        }
        let Some(h) = org_core::heading_index_at(&self.document(cx).outline, p.head).map(|i| &self.document(cx).outline.headlines[i]) else { return el };
        let last_line = self.lines(cx).line_at(h.subtree_end.saturating_sub(1));
        let head_line = self.lines(cx).line_at(p.head);
        let rows = self.view.rows();
        if rows.get(first).is_none_or(|r| r.line != head_line) || rows.get(ix).is_none_or(|r| r.line > last_line) {
            return el;
        }
        let lh = f32::from(self.theme.line_height);
        let (kind, dy) = match p.from_row {
            Some(f) if on_screen(f) => {
                let max = self.fx_rows.map_or(f32::MAX, |(_, n)| n as f32 * lh);
                (MoveFxKind::Slide, ((f as f32 - first as f32) * lh).clamp(-max, max) as i32)
            }
            Some(f) if f > first => (MoveFxKind::DropIn, hook.drop_px),
            _ => (MoveFxKind::DropIn, -hook.drop_px),
        };
        let req = MoveFxReq { serial: p.serial, row: ix, kind, dy, accent: self.theme.heading_colors[0] };
        self.move_log.push(req);
        (hook.row)(&req, el, cx)
    }
}
