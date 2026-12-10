//! Palettes from the doom themes, the editor theme, and installing them into gpui-kit's theme.
use crate::doom::{self, blend, DoomTheme};
use crate::settings::Settings;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use org_view::Face;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Chip text colour and chip background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chip {
    pub fg: Hsla,
    pub bg: Hsla,
}

/// Every Org face colour and chip background of the mapping table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrgColors {
    pub comments: Hsla,
    pub ellipsis: Hsla,
    pub todo: Chip,
    pub done: Chip,
    pub priority: Chip,
    pub tag: Chip,
    pub date: Hsla,
    pub doc_comments: Hsla,
    pub title: Hsla,
    pub drawer: Hsla,
    pub block_bg: Hsla,
    pub table: Hsla,
    pub code: Hsla,
    pub verbatim: Hsla,
    pub link: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub id: &'static str,
    pub dark: bool,
    pub bg: Hsla,
    pub bg_alt: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub border: Hsla,
    pub accent: Hsla,
    /// Search match colours for orderless components 0-3: blue, magenta, green, yellow.
    pub match_colors: [Hsla; 4],
    pub selection: Hsla,
    /// Agenda card fill (the mockups' card): white in a light theme, below the page in a dark one.
    pub card: Hsla,
    /// Agenda card border, a hairline of ink over the page.
    pub card_border: Hsla,
    /// A sunken well under cards (week columns, weekend days): a breath of ink over the page.
    pub well: Hsla,
    /// Switcher and progress tracks behind a selected segment or a filled bar.
    pub track: Hsla,
    pub headings: [Hsla; 8],
    pub text_font: &'static str,
    pub mono_font: &'static str,
    /// UI families of the agenda, toolbar and quick capture (Geist, Geist Mono).
    pub ui_font: &'static str,
    pub ui_mono_font: &'static str,
    /// Heading weights: index 0 for levels 1-3, index 1 for levels 4 and deeper.
    pub heading_weights: [FontWeight; 2],
    pub org: OrgColors,
    /// Item colour swatches: red, orange, yellow, green, teal, blue, purple (violet), pink (magenta), gray (fg_alt).
    pub swatches: [Hsla; 9],
}

fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

fn chip(fg: u32, bg: u32) -> Chip {
    Chip { fg: hex(fg), bg: hex(blend(fg, bg, 0.2)) }
}

pub fn palette_of(t: &DoomTheme) -> Palette {
    let (pal, sem, o) = (&t.pal, &t.sem, &t.org);
    Palette {
        id: t.id,
        dark: t.dark,
        bg: hex(pal.bg),
        bg_alt: hex(pal.bg_alt),
        fg: hex(pal.fg),
        muted: hex(sem.doc_comments),
        border: hex(sem.vertical_bar),
        accent: hex(sem.highlight),
        match_colors: [hex(pal.blue), hex(pal.magenta), hex(pal.green), hex(pal.yellow)],
        selection: hex(sem.region),
        card: hex(if t.dark { blend(0x000000, pal.bg, 0.22) } else { 0xffffff }),
        card_border: hex(blend(pal.fg, pal.bg, if t.dark { 0.06 } else { 0.11 })),
        track: hex(blend(pal.fg, pal.bg, 0.07)),
        well: hex(blend(pal.fg, pal.bg, 0.04)),
        swatches: [pal.red, pal.orange, pal.yellow, pal.green, pal.teal, pal.blue, pal.violet, pal.magenta, pal.fg_alt].map(hex),
        headings: o.levels.map(hex),
        text_font: t.fonts.text,
        mono_font: t.fonts.mono,
        ui_font: t.fonts.ui,
        ui_mono_font: t.fonts.ui_mono,
        heading_weights: t.heading_weights.map(|w| FontWeight(w as f32)),
        org: OrgColors {
            comments: hex(sem.comments),
            ellipsis: hex(o.ellipsis),
            todo: chip(o.todo, pal.bg),
            done: chip(o.done, pal.bg),
            priority: chip(pal.red, pal.bg),
            tag: chip(o.tag, pal.bg),
            date: hex(o.date),
            doc_comments: hex(sem.doc_comments),
            title: hex(o.title),
            drawer: hex(o.drawer),
            block_bg: hex(o.block_bg),
            table: hex(pal.violet),
            code: hex(o.code),
            verbatim: hex(o.verbatim),
            link: hex(o.link),
        },
    }
}

fn faces_of(p: &Palette, face: Face) -> (Hsla, Option<Hsla>, FontWeight, bool) {
    let n = FontWeight::NORMAL;
    let b = FontWeight::BOLD;
    let o = &p.org;
    match face {
        Face::Stars | Face::Comment => (o.comments, None, n, false),
        Face::BlockDelim => (o.comments, Some(o.block_bg), n, true),
        Face::Ellipsis => (o.ellipsis, None, n, false),
        Face::KeywordKey | Face::PropertyKey => (o.doc_comments, None, n, true),
        Face::PropertyValue => (o.doc_comments, None, n, true),
        Face::KeywordValue => (p.fg, None, n, true),
        Face::DrawerName => (o.drawer, None, n, true),
        Face::Heading(l) => {
            let w = p.heading_weights[usize::from(l > 3)];
            (p.headings[(l.max(1) - 1) % 8], None, w, false)
        }
        Face::Title => (o.title, None, b, false),
        Face::Todo => (o.todo.fg, Some(o.todo.bg), b, false),
        Face::Done => (o.done.fg, Some(o.done.bg), b, false),
        Face::Priority => (o.priority.fg, Some(o.priority.bg), b, false),
        Face::Tag => (o.tag.fg, Some(o.tag.bg), n, false),
        Face::Planning | Face::Timestamp => (o.date, None, n, false),
        Face::Block => (p.fg, Some(o.block_bg), n, true),
        Face::Table => (o.table, Some(o.block_bg), n, true),
        Face::Code => (o.code, Some(o.block_bg), n, true),
        Face::Verbatim => (o.verbatim, Some(o.block_bg), n, true),
        Face::Link => (o.link, None, n, false),
        Face::Bold => (p.fg, None, b, false),
        Face::Italic | Face::Underline | Face::Strike | Face::Plain => (p.fg, None, n, false),
    }
}

/// A colour of `todo_faces`: `#rrggbb` or an X11 name (case-insensitive); anything else is `None`.
pub fn parse_colour(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        return (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(h, 16).ok()).flatten();
    }
    Some(match s.to_ascii_lowercase().as_str() {
        "red" => 0xff0000,
        "yellow" => 0xffff00,
        "magenta" => 0xff00ff,
        "gray" | "grey" => 0xbebebe,
        "dark gray" | "dark grey" | "darkgray" | "darkgrey" => 0xa9a9a9,
        "green" => 0x00ff00,
        "blue" => 0x0000ff,
        "cyan" => 0x00ffff,
        "orange" => 0xffa500,
        "white" => 0xffffff,
        "black" => 0x000000,
        _ => return None,
    })
}

/// The keyword colours of the `todo_faces` setting; an entry with an unknown colour is left out.
pub fn keyword_colors(faces: &BTreeMap<String, String>) -> Rc<BTreeMap<String, Hsla>> {
    Rc::new(faces.iter().filter_map(|(k, v)| Some((k.clone(), hex(parse_colour(v)?)))).collect())
}

/// The sidebar chip of a keyword: its `todo_faces` colour on a 20% blend into the background, else the theme's
/// todo or done chip.
pub fn keyword_chip(p: &Palette, keyword: &str, done: bool, colors: &BTreeMap<String, Hsla>) -> Chip {
    match colors.get(keyword) {
        Some(c) => Chip { fg: *c, bg: en_editor::blend_hsla(*c, p.bg, 0.2) },
        None if done => p.org.done,
        None => p.org.todo,
    }
}

pub fn editor_theme(p: &Palette, size: Pixels, todo_faces: &BTreeMap<String, String>) -> en_editor::EditorTheme {
    let pal = *p;
    en_editor::EditorTheme {
        text_font: p.text_font.into(),
        mono_font: p.mono_font.into(),
        size,
        line_height: px((f32::from(size) * 1.625).round()),
        fg: p.fg,
        bg: p.bg,
        heading_colors: p.headings,
        selection: p.selection,
        heading_weights: p.heading_weights,
        faces: std::rc::Rc::new(move |f| faces_of(&pal, f)),
        keyword_colors: keyword_colors(todo_faces),
    }
}

/// Whether the OS asks for a dark appearance.
pub fn os_dark_of(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// The theme these settings give: `"system"` picks `theme_dark` / `theme_light` by `os_dark`; an unknown id falls
/// back to doom-molokai (dark slot) or doom-one-light (light slot).
pub fn resolve(s: &Settings, os_dark: bool) -> &'static DoomTheme {
    let (slot, fallback) = if s.theme == "system" {
        if os_dark { (&s.theme_dark, "doom-molokai") } else { (&s.theme_light, "doom-one-light") }
    } else {
        (&s.theme, if os_dark { "doom-molokai" } else { "doom-one-light" })
    };
    doom::theme(slot).or_else(|| doom::theme(fallback)).expect("built-in theme")
}

/// The palette in force for these settings, asking the OS for its appearance.
pub fn current(cx: &App, s: &Settings) -> Palette {
    with_fonts(palette_of(resolve(s, os_dark_of(cx.window_appearance()))), s)
}

/// `p` with the families the settings choose; an empty setting keeps the theme's. A family that isn't installed
/// falls back like any missing font.
pub fn with_fonts(mut p: Palette, s: &Settings) -> Palette {
    let pick = |chosen: &str, theme: &'static str| match chosen.trim() {
        "" => theme,
        name => crate::fonts::intern(name),
    };
    p.text_font = pick(&s.font_text, p.text_font);
    p.mono_font = pick(&s.font_mono, p.mono_font);
    p.ui_font = pick(&s.font_ui, p.ui_font);
    p
}

/// Sets gpui-kit's theme mode and colours from the theme.
pub fn install(cx: &mut App, t: &DoomTheme, s: &Settings) {
    let p = with_fonts(palette_of(t), s);
    Theme::change(if p.dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |t| {
        let c = &mut t.colors;
        c.background = p.bg;
        c.foreground = p.fg;
        c.border = p.border;
        c.muted = p.org.block_bg;
        c.muted_foreground = p.muted;
        c.accent = p.selection;
        c.accent_foreground = p.fg;
        c.primary = p.accent;
        c.title_bar = p.bg_alt;
        c.title_bar_border = p.border;
        // Fields the kit widgets read (#431): checkbox, buttons, segmented tabs, tooltip, progress.
        c.input = p.border;
        c.primary_foreground = p.bg;
        c.popover = p.bg_alt;
        c.popover_foreground = p.fg;
        c.secondary = p.bg_alt;
        c.secondary_hover = p.selection;
        c.secondary_active = p.selection;
        c.secondary_foreground = p.fg;
        c.button = p.bg_alt;
        c.button_foreground = p.fg;
        c.button_hover = p.selection;
        c.button_active = p.selection;
        c.tab_bar = p.bg_alt;
        c.tab_bar_segmented = p.track;
        c.tab_foreground = p.muted;
        c.tab_active = p.card;
        c.tab_active_foreground = p.fg;
        c.progress_bar = p.accent;
        // Scrollbars: no track, a quiet thumb, drawn whenever there is more than fits.
        c.scrollbar = gpui_kit::transparent_black();
        c.scrollbar_thumb = p.muted.opacity(0.32);
        c.scrollbar_thumb_hover = p.muted.opacity(0.6);
        t.scrollbar_mode = gpui_kit::component::scroll::ScrollbarMode::Always;
        // The chrome (menus, inputs, buttons, tips) is set in the UI family; the document keeps the text family.
        t.font_family = p.ui_font.into();
        t.mono_font_family = p.ui_mono_font.into();
    });
}
