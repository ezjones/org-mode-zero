use crate::theme::EditorTheme;
use gpui_kit::*;
use org_view::{DisplayLine, Face, Span};
use std::ops::Range;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A row as drawn last frame (test accessor).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnRow {
    pub text: String,
    pub origin: Point<Pixels>,
    /// Ink alpha: 1.0, or the fade's alpha on a row outside the caret's paragraph.
    pub alpha: f32,
    /// Display ranges drawn with an underline (IME marked text; test accessor).
    pub underlines: Vec<Range<usize>>,
}

/// Rows painted since the editor last rendered, keyed by row index.
pub type DrawnSink = Rc<RefCell<BTreeMap<usize, DrawnRow>>>;

/// Quads painted since the editor last rendered: `(row, bounds)`.
pub type QuadSink = Rc<RefCell<Vec<(usize, Bounds<Pixels>)>>>;

/// The test sinks a row paints into.
#[derive(Debug, Clone, Default)]
pub struct Sinks {
    pub rows: DrawnSink,
    pub quads: QuadSink,
    pub carets: QuadSink,
    /// The caret row's shaped lines, for the IME: `(origin, line height, lines)`.
    pub caret_line: Rc<RefCell<Option<(Point<Pixels>, Pixels, Rc<Shaped>)>>>,
    /// The shape the caret was drawn with last frame (test accessor).
    pub caret_shape: Rc<RefCell<Option<crate::caret::CaretStyle>>>,
    /// The origin the caret was painted at last frame, after the glide (test accessor).
    pub caret_origin: Rc<RefCell<Option<Point<Pixels>>>>,
    /// The caret's glide state.
    pub glide: Rc<RefCell<crate::caret::Glide>>,
    /// Each painted row's `(bounds, line height, shaped lines)`, for the link hover.
    pub hits: Rc<RefCell<BTreeMap<usize, Hit>>>,
    /// Milliseconds the rows spent painting since the editor last rendered (the frame cost).
    pub paint_ms: Rc<std::cell::Cell<f32>>,
}

/// Where a painted row is and how its text was shaped.
pub type Hit = (Bounds<Pixels>, Pixels, Rc<Shaped>);

/// One row of the list: the display text, shaped wrapped to the available width.
pub struct RowElement {
    line: Rc<DisplayLine>,
    theme: EditorTheme,
    index: usize,
    sinks: Sinks,
    /// Display byte of the caret, when point is on this row.
    caret: Option<usize>,
    /// Face whose chip colour fills the whole row (block and table rows, which are also mono).
    row_face: Option<Face>,
    on_press: Option<PressFn>,
    on_drag: Option<DragFn>,
    /// Display ranges of the selection, painted in `theme.selection`.
    selected: Vec<Range<usize>>,
    alpha: f32,
    /// Display ranges whose ink is at this further alpha (an inline reveal easing in).
    fade: (Vec<Range<usize>>, f32),
    /// Display ranges painted behind the text, and their colour.
    marks: Vec<Range<usize>>,
    mark_color: Hsla,
    /// Display ranges drawn underlined (IME marked text).
    underlines: Vec<Range<usize>>,
    caret_style: crate::caret::CaretStyle,
    /// False while the window is inactive: the caret is drawn hollow.
    active: bool,
    /// Caret opacity, width factor and the clock for the glide.
    look: (f32, f32, std::time::Instant),
}

/// Called with the display byte under a left press on the row, and the press event.
pub type PressFn = Rc<dyn Fn(usize, &MouseDownEvent, &mut Window, &mut App)>;

/// Called with the display byte under the pointer while the left button is down over the row.
pub type DragFn = Rc<dyn Fn(usize, &mut Window, &mut App)>;

impl RowElement {
    pub fn new(
        line: Rc<DisplayLine>,
        theme: EditorTheme,
        index: usize,
        sinks: Sinks,
        caret: Option<usize>,
        row_face: Option<Face>,
        mult: f32,
    ) -> Self {
        // gpui shapes a line at one size: scale the whole row (chips, caret and presses follow).
        let mut theme = theme;
        theme.size = theme.size * mult;
        theme.line_height = theme.line_height * mult;
        RowElement { line, theme, index, sinks, caret, row_face, on_press: None, on_drag: None, selected: Vec::new(), alpha: 1.0, fade: (Vec::new(), 1.0), marks: Vec::new(), mark_color: gpui_kit::transparent_black(), underlines: Vec::new(), caret_style: Default::default(), active: true, look: (1.0, 1.0, std::time::Instant::now()) }
    }

    /// Draw the caret as `style` (hollow unless `active`).
    pub fn caret_style(mut self, style: crate::caret::CaretStyle, active: bool) -> Self {
        self.caret_style = style;
        self.active = active;
        self
    }

    /// Caret opacity, width factor (blink modes) and the time for the glide.
    pub fn caret_look(mut self, alpha: f32, scale: f32, now: std::time::Instant) -> Self {
        self.look = (alpha, scale, now);
        self
    }

    /// Draw the row's ink at `alpha` (the zen fade).
    pub fn alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }

    /// Draw the ink of `spans` (display ranges on char boundaries) at `alpha` times its own.
    pub fn fade(mut self, spans: Vec<Range<usize>>, alpha: f32) -> Self {
        self.fade = (spans, alpha);
        self
    }

    /// The row's text runs, faded spans applied.
    fn text_runs(&self, alpha: f32) -> Vec<TextRun> {
        let out = runs(&self.line, &self.theme, self.row_face.is_some(), alpha);
        fade_runs(out, &self.fade.0, self.fade.1)
    }

    /// Paint `marks` (display ranges) in `color` behind the text.
    pub fn marks(mut self, marks: Vec<Range<usize>>, color: Hsla) -> Self {
        self.marks = marks;
        self.mark_color = color;
        self
    }

    /// Underline `underlines` (display ranges).
    pub fn underlines(mut self, underlines: Vec<Range<usize>>) -> Self {
        self.underlines = underlines;
        self
    }

    pub fn on_press(mut self, f: PressFn) -> Self {
        self.on_press = Some(f);
        self
    }

    pub fn on_drag(mut self, f: DragFn) -> Self {
        self.on_drag = Some(f);
        self
    }

    /// Paint `ranges` (display ranges) in the theme's selection colour behind the text.
    pub fn selected(mut self, ranges: Vec<Range<usize>>) -> Self {
        self.selected = ranges;
        self
    }
}

/// One `TextRun` per span (gaps get the plain face); `mono` forces the mono font everywhere.
pub fn runs(line: &DisplayLine, theme: &EditorTheme, mono: bool, alpha: f32) -> Vec<TextRun> {
    let text = &line.text;
    let mk = |len: usize, style: (Hsla, Option<Hsla>, FontWeight, bool)| {
        let (mut color, _, weight, is_mono) = style;
        color.a *= alpha;
        let name = if mono || is_mono { &theme.mono_font } else { &theme.text_font };
        let mut f = font(name.clone());
        f.weight = weight;
        TextRun { len, font: f, color, background_color: None, underline: None, strikethrough: None }
    };
    let mut out: Vec<TextRun> = Vec::new();
    let mut at = 0;
    let mut spans: Vec<&Span> = line.spans.iter().collect();
    spans.sort_by_key(|s| s.range.start);
    for sp in spans {
        let (a, b) = (sp.range.start.max(at), sp.range.end.min(text.len()));
        if a >= b || !text.is_char_boundary(a) || !text.is_char_boundary(b) {
            continue;
        }
        if a > at {
            out.push(mk(a - at, (theme.faces)(Face::Plain)));
        }
        out.push(mk(b - a, theme.span_style(text, sp)));
        at = b;
    }
    if at < text.len() {
        out.push(mk(text.len() - at, (theme.faces)(Face::Plain)));
    }
    out
}

/// Splits `runs` at the edges of `spans` and multiplies the colour alpha inside them.
fn fade_runs(runs: Vec<TextRun>, spans: &[Range<usize>], alpha: f32) -> Vec<TextRun> {
    if alpha >= 1.0 || spans.is_empty() {
        return runs;
    }
    let mut out = Vec::new();
    let mut at = 0;
    for run in runs {
        let end = at + run.len;
        let mut cuts: Vec<usize> = spans.iter().flat_map(|s| [s.start, s.end]).filter(|&c| c > at && c < end).collect();
        cuts.extend([at, end]);
        cuts.sort_unstable();
        cuts.dedup();
        for w in cuts.windows(2) {
            let mut piece = run.clone();
            piece.len = w[1] - w[0];
            if spans.iter().any(|s| s.contains(&w[0])) {
                piece.color.a *= alpha;
            }
            out.push(piece);
        }
        at = end;
    }
    out
}

/// What a chip's pill is trimmed by at the top and at the bottom, as a share of the line height.
const CHIP_TRIM: f32 = 0.13;

/// Chip quads for a span over `lines`, one per visual line it covers.
fn chip_bounds(lines: &Shaped, range: &Range<usize>, origin: Point<Pixels>, width: Pixels, lh: Pixels) -> Vec<Bounds<Pixels>> {
    let mut out = Vec::new();
    let (mut base, mut y0) = (0, origin.y);
    for l in lines {
        let end = base + l.len();
        let (a, b) = (range.start.max(base), range.end.min(end));
        if a < b || (a == b && range.is_empty() && a >= base && a <= end) {
            if let (Some(p), Some(q)) = (l.position_for_index(a - base, lh), l.position_for_index(b - base, lh)) {
                if p.y == q.y {
                    out.push(Bounds::new(point(origin.x + p.x, y0 + p.y), size(q.x - p.x, lh)));
                } else {
                    out.push(Bounds::new(point(origin.x + p.x, y0 + p.y), size(width - p.x, lh)));
                    let mut y = p.y + lh;
                    while y < q.y {
                        out.push(Bounds::new(point(origin.x, y0 + y), size(width, lh)));
                        y += lh;
                    }
                    out.push(Bounds::new(point(origin.x, y0 + q.y), size(q.x, lh)));
                }
            }
        }
        y0 += l.size(lh).height;
        base = end + 1;
    }
    out
}

pub type Shaped = Vec<WrappedLine>;

fn shape(
    text: &SharedString,
    theme: &EditorTheme,
    runs: &[TextRun],
    width: Option<Pixels>,
    window: &Window,
) -> Shaped {
    window
        .text_system()
        .shape_text(text.clone(), theme.size, runs, width, None)
        .map(|l| l.into_iter().collect())
        .unwrap_or_default()
}

fn height_of(lines: &Shaped, line_height: Pixels) -> Pixels {
    let h: Pixels = lines.iter().map(|l| l.size(line_height).height).sum();
    h.max(line_height)
}

/// The advance of a space in the text font (the width of the caret past the end of a line).
fn space_advance(theme: &EditorTheme, window: &Window) -> Pixels {
    let ts = window.text_system();
    let id = ts.resolve_font(&font(theme.text_font.clone()));
    ts.advance(id, theme.size, ' ').map_or(theme.size * 0.6, |s| s.width)
}

impl RowElement {
    /// Redraws the character at display bytes `c..next` in the background colour, over the block caret.
    fn paint_inverted(&self, c: usize, next: Option<usize>, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(n) = next else { return };
        let Some(ch) = self.line.text.get(c..n).filter(|t| !t.trim().is_empty()) else { return };
        let mut run = self
            .text_runs(1.0)
            .into_iter()
            .scan(0usize, |at, r| {
                let s = *at;
                *at += r.len;
                Some((s, r))
            })
            .find(|(s, r)| *s <= c && c < s + r.len)
            .map(|(_, r)| r)
            .unwrap_or_else(|| TextRun {
                len: n - c,
                font: font(self.theme.text_font.clone()),
                color: self.theme.bg,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        run.len = n - c;
        run.color = self.theme.bg;
        let text: SharedString = ch.to_string().into();
        let shaped = window.text_system().shape_line(text, self.theme.size, &[run], None);
        let _ = shaped.paint(at, self.theme.line_height, TextAlign::Left, None, window, cx);
    }
}

impl IntoElement for RowElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for RowElement {
    type RequestLayoutState = ();
    type PrepaintState = Shaped;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let text: SharedString = self.line.text.clone().into();
        let theme = self.theme.clone();
        let runs = self.text_runs(self.alpha);
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let lines = shape(&text, &theme, &runs, width, window);
            size(width.unwrap_or_default(), height_of(&lines, theme.line_height))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Shaped {
        let text: SharedString = self.line.text.clone().into();
        let runs = self.text_runs(self.alpha);
        shape(&text, &self.theme, &runs, Some(bounds.size.width), window)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        lines: &mut Shaped,
        window: &mut Window,
        cx: &mut App,
    ) {
        let t0 = std::time::Instant::now();
        let lh = self.theme.line_height;
        let idx = self.index;
        let mut quads = Vec::new();
        if let Some(face) = self.row_face {
            if let Some(bg) = (self.theme.faces)(face).1 {
                window.paint_quad(fill(bounds, bg));
                quads.push((idx, bounds));
            }
        }
        for m in &self.selected {
            for b in chip_bounds(lines, m, bounds.origin, bounds.size.width, lh) {
                window.paint_quad(fill(b, self.theme.selection));
                quads.push((idx, b));
            }
        }
        for m in &self.marks {
            for b in chip_bounds(lines, m, bounds.origin, bounds.size.width, lh) {
                window.paint_quad(fill(b, self.mark_color));
                quads.push((idx, b));
            }
        }
        // A chip is a pill around its text (the padding is real layout space, see org-view's `chip`),
        // trimmed at the top and the bottom.
        let trim = lh * CHIP_TRIM;
        for sp in self.line.spans.iter().filter(|s| s.chip) {
            let Some(bg) = self.theme.span_style(&self.line.text, sp).1 else { continue };
            let mut segs = chip_bounds(lines, &sp.range, bounds.origin, bounds.size.width, lh);
            // A wrap can leave a pad alone at a line's end or start: then the pill is drawn around the
            // chip's own text only, so no empty pill is left behind.
            let padded = self.line.text.get(sp.range.clone()).is_some_and(|t| t.len() > 2 && t.starts_with(' ') && t.ends_with(' '));
            if segs.len() > 1 && padded {
                let inner = sp.range.start + 1..sp.range.end - 1;
                segs = chip_bounds(lines, &inner, bounds.origin, bounds.size.width, lh);
                // The text's first byte sits on a wrap boundary when its pad was left on the line above: the
                // layout then reports it at that line's end. Where its second character is tells the two apart.
                let second = inner.start + self.line.text[inner.clone()].chars().next().map_or(0, char::len_utf8);
                let at = chip_bounds(lines, &(second..second), bounds.origin, bounds.size.width, lh);
                if let (true, Some(at)) = (segs.len() > 1, at.first()) {
                    if segs[0].origin.y != at.origin.y {
                        segs.remove(0);
                    }
                }
            }
            for b in segs {
                let pill = Bounds::new(point(b.origin.x, b.origin.y + trim), size(b.size.width, b.size.height - trim * 2.));
                window.paint_quad(quad(pill, px(5.), bg, 0., gpui_kit::transparent_black(), BorderStyle::default()));
                quads.push((idx, pill));
            }
        }
        for u in &self.underlines {
            for b in chip_bounds(lines, u, bounds.origin, bounds.size.width, lh) {
                let line = Bounds::new(point(b.origin.x, b.origin.y + lh - px(1.)), size(b.size.width, px(1.)));
                window.paint_quad(fill(line, self.theme.fg));
            }
        }
        let mut origin = bounds.origin;
        for l in lines.iter() {
            let _ = l.paint(origin, lh, TextAlign::Left, Some(bounds), window, cx);
            origin.y += l.size(lh).height;
        }
        let mut carets = Vec::new();
        if let (Some(c), Some(l)) = (self.caret, lines.first()) {
            if let Some(p) = l.position_for_index(c.min(l.len()), lh) {
                let focused = self.active;
                let shape = crate::caret::caret_shape(self.caret_style, focused);
                let (x, y) = (bounds.origin.x + p.x, bounds.origin.y + p.y);
                let text = &self.line.text;
                let next = text[c.min(text.len())..].chars().next().map(|ch| c + ch.len_utf8());
                let advance = next
                    .and_then(|n| l.position_for_index(n, lh))
                    .filter(|q| q.y == p.y && q.x > p.x)
                    .map_or_else(|| space_advance(&self.theme, window), |q| q.x - p.x);
                let b = crate::caret::caret_rect(shape, x, y, advance, lh);
                let (alpha, scale, now) = self.look;
                let o = self.sinks.glide.borrow_mut().at((f32::from(b.origin.x), f32::from(b.origin.y)), now);
                let mut shown = b;
                shown.origin = point(px(o.0), px(o.1));
                if scale < 1.0 && shape != crate::caret::CaretStyle::Hollow {
                    let w = (b.size.width * scale).max(px(1.));
                    shown.origin.x += (b.size.width - w) / 2.;
                    shown.size.width = w;
                }
                let ink = self.theme.fg.opacity(alpha);
                if alpha > 0.0 {
                    match shape {
                        crate::caret::CaretStyle::Hollow => window.paint_quad(quad(
                            shown,
                            px(0.),
                            gpui_kit::transparent_black(),
                            px(1.),
                            ink,
                            BorderStyle::default(),
                        )),
                        _ => window.paint_quad(fill(shown, ink)),
                    }
                    if shape == crate::caret::CaretStyle::Block && alpha > 0.5 {
                        self.paint_inverted(c, next, shown.origin, window, cx);
                    }
                }
                *self.sinks.caret_shape.borrow_mut() = Some(shape);
                *self.sinks.caret_origin.borrow_mut() = Some(shown.origin);
                carets.push((idx, b));
            }
        }
        let lines: Rc<Shaped> = Rc::new(std::mem::take(lines));
        if self.caret.is_some() {
            *self.sinks.caret_line.borrow_mut() = Some((bounds.origin, lh, lines.clone()));
        }
        self.sinks.hits.borrow_mut().insert(idx, (bounds, lh, lines.clone()));
        let index_at = {
            let lines = lines.clone();
            move |position: Point<Pixels>, origin: Point<Pixels>| {
                lines.first().map_or(0, |l| match l.closest_index_for_position(position - origin, lh) {
                    Ok(i) | Err(i) => i,
                })
            }
        };
        if let Some(f) = self.on_press.clone() {
            let origin = bounds.origin;
            let ix = index_at.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && bounds.contains(&e.position) {
                    f(ix(e.position, origin), e, window, cx);
                }
            });
        }
        if let Some(f) = self.on_drag.clone() {
            let origin = bounds.origin;
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && e.pressed_button == Some(MouseButton::Left) && bounds.contains(&e.position) {
                    f(index_at(e.position, origin), window, cx);
                }
            });
        }
        let mut q = self.sinks.quads.borrow_mut();
        q.retain(|e| e.0 != idx);
        q.extend(quads);
        let mut c = self.sinks.carets.borrow_mut();
        c.retain(|e| e.0 != idx);
        c.extend(carets);
        self.sinks.rows.borrow_mut().insert(
            idx,
            DrawnRow { text: self.line.text.clone(), origin: bounds.origin, alpha: self.alpha, underlines: self.underlines.clone() },
        );
        self.sinks.paint_ms.set(self.sinks.paint_ms.get() + t0.elapsed().as_secs_f32() * 1000.0);
    }
}
