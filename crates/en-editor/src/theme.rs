use gpui_kit::*;
use org_view::Face;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Colour, chip background, weight and mono flag of a face.
pub type Faces = Rc<dyn Fn(Face) -> (Hsla, Option<Hsla>, FontWeight, bool)>;

#[derive(Clone)]
pub struct EditorTheme {
    pub text_font: SharedString,
    pub mono_font: SharedString,
    pub size: Pixels,
    pub line_height: Pixels,
    pub fg: Hsla,
    pub bg: Hsla,
    pub faces: Faces,
    /// Heading colours for levels 1-8; Org cycles them after 8.
    pub heading_colors: [Hsla; 8],
    /// Heading weights: index 0 for levels 1-3, index 1 for levels 4 and deeper.
    pub heading_weights: [FontWeight; 2],
    /// Background of the selected text (doom `region`).
    pub selection: Hsla,
    /// Per-keyword colour of a TODO or DONE chip (Org's `org-todo-keyword-faces`); the chip draws bold, on a
    /// background blended 20% of the colour into `bg`. A keyword not in the map keeps the `Todo`/`Done` face.
    pub keyword_colors: Rc<BTreeMap<String, Hsla>>,
}

/// `fg` mixed into `bg` by `t`, per 8-bit channel (the same rounding as doom's chip backgrounds).
pub fn blend_hsla(fg: Hsla, bg: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (fg.into(), bg.into());
    let ch = |x: f32, y: f32| ((x * 255.0 * t + y * 255.0 * (1.0 - t)) + 0.5).floor().clamp(0.0, 255.0) / 255.0;
    Rgba { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: 1.0 }.into()
}

impl EditorTheme {
    /// Colour, chip background, weight and mono flag of `span` on a line with display text `text`: the span's
    /// face, except that a TODO or DONE keyword with an entry in `keyword_colors` is bold in that colour.
    pub fn span_style(&self, text: &str, span: &org_view::Span) -> (Hsla, Option<Hsla>, FontWeight, bool) {
        if matches!(span.face, Face::Todo | Face::Done) {
            // The chip's display text carries a pad at each end (org-view's `chip`); the keyword is what is between.
            if let Some(c) = text.get(span.range.clone()).and_then(|k| self.keyword_colors.get(k.trim_matches(' '))) {
                return (*c, Some(blend_hsla(*c, self.bg, 0.2)), FontWeight::BOLD, false);
            }
        }
        (self.faces)(span.face)
    }

    /// Size multiple, colour and weight of a heading row at `level`.
    pub fn heading(&self, level: usize) -> (f32, Hsla, FontWeight) {
        let mult = match level {
            0 | 1 => 1.6,
            2 => 1.35,
            3 => 1.2,
            4 => 1.1,
            _ => 1.0,
        };
        let weight = self.heading_weights[usize::from(level > 3)];
        (mult, self.heading_colors[(level.max(1) - 1) % 8], weight)
    }
}
