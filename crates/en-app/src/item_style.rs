//! Icons and colours a file or folder can carry, and how they resolve against a theme.
use crate::theme::Palette;
use gpui_kit::assets::IconName;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconDef {
    pub id: &'static str,
    pub icon: IconName,
    pub label: &'static str,
}

/// The picker's icons (Lucide), in picker order.
pub const ICONS: &[IconDef] = &[
    IconDef { id: "scroll", icon: IconName::Scroll, label: "Scroll" },
    IconDef { id: "feather", icon: IconName::Feather, label: "Feather" },
    IconDef { id: "search", icon: IconName::Search, label: "Search" },
    IconDef { id: "book-open", icon: IconName::BookOpen, label: "Book open" },
    IconDef { id: "bookmark", icon: IconName::Bookmark, label: "Bookmark" },
    IconDef { id: "calendar", icon: IconName::Calendar, label: "Calendar" },
    IconDef { id: "clock", icon: IconName::Clock, label: "Clock" },
    IconDef { id: "star", icon: IconName::Star, label: "Star" },
    IconDef { id: "heart", icon: IconName::Heart, label: "Heart" },
    IconDef { id: "flag", icon: IconName::Flag, label: "Flag" },
    IconDef { id: "tag", icon: IconName::Tag, label: "Tag" },
    IconDef { id: "inbox", icon: IconName::Inbox, label: "Inbox" },
    IconDef { id: "archive", icon: IconName::Archive, label: "Archive" },
    IconDef { id: "briefcase", icon: IconName::Briefcase, label: "Briefcase" },
    IconDef { id: "folder", icon: IconName::Folder, label: "Folder" },
    IconDef { id: "file-text", icon: IconName::FileText, label: "File text" },
    IconDef { id: "pen", icon: IconName::Pen, label: "Pen" },
    IconDef { id: "lightbulb", icon: IconName::Lightbulb, label: "Lightbulb" },
    IconDef { id: "brain", icon: IconName::Brain, label: "Brain" },
    IconDef { id: "target", icon: IconName::Target, label: "Target" },
    IconDef { id: "rocket", icon: IconName::Rocket, label: "Rocket" },
    IconDef { id: "trophy", icon: IconName::Trophy, label: "Trophy" },
    IconDef { id: "music", icon: IconName::Music, label: "Music" },
    IconDef { id: "camera", icon: IconName::Camera, label: "Camera" },
    IconDef { id: "image", icon: IconName::Image, label: "Image" },
    IconDef { id: "map", icon: IconName::Map, label: "Map" },
    IconDef { id: "globe", icon: IconName::Globe, label: "Globe" },
    IconDef { id: "house", icon: IconName::House, label: "House" },
    IconDef { id: "users", icon: IconName::Users, label: "Users" },
    IconDef { id: "mail", icon: IconName::Mail, label: "Mail" },
    IconDef { id: "message-circle", icon: IconName::MessageCircle, label: "Message circle" },
    IconDef { id: "code", icon: IconName::Code, label: "Code" },
    IconDef { id: "square-terminal", icon: IconName::SquareTerminal, label: "Square terminal" },
    IconDef { id: "flask-conical", icon: IconName::FlaskConical, label: "Flask conical" },
    IconDef { id: "graduation-cap", icon: IconName::GraduationCap, label: "Graduation cap" },
    IconDef { id: "leaf", icon: IconName::Leaf, label: "Leaf" },
    IconDef { id: "sun", icon: IconName::Sun, label: "Sun" },
    IconDef { id: "moon", icon: IconName::Moon, label: "Moon" },
    IconDef { id: "coffee", icon: IconName::Coffee, label: "Coffee" },
    IconDef { id: "list-todo", icon: IconName::ListTodo, label: "List todo" },
];


pub fn icon_by_id(id: &str) -> Option<&'static IconDef> {
    let id = id.trim();
    ICONS.iter().find(|d| d.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Gray,
}

pub const SWATCHES: [Swatch; 9] = [
    Swatch::Red,
    Swatch::Orange,
    Swatch::Yellow,
    Swatch::Green,
    Swatch::Teal,
    Swatch::Blue,
    Swatch::Purple,
    Swatch::Pink,
    Swatch::Gray,
];

impl Swatch {
    pub fn name(self) -> &'static str {
        match self {
            Swatch::Red => "red",
            Swatch::Orange => "orange",
            Swatch::Yellow => "yellow",
            Swatch::Green => "green",
            Swatch::Teal => "teal",
            Swatch::Blue => "blue",
            Swatch::Purple => "purple",
            Swatch::Pink => "pink",
            Swatch::Gray => "gray",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemColor {
    Swatch(Swatch),
    Hex(u32),
}

/// A swatch name (any case) or `#rrggbb`; anything else is `None`.
pub fn parse_color(s: &str) -> Option<ItemColor> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
            return u32::from_str_radix(h, 16).ok().map(ItemColor::Hex);
        }
        return None;
    }
    SWATCHES.iter().find(|w| w.name().eq_ignore_ascii_case(s)).map(|w| ItemColor::Swatch(*w))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemStyle {
    pub icon: Option<&'static IconDef>,
    pub color: Option<ItemColor>,
}

/// `None` when neither half is known; an unknown half falls back to the default look.
pub fn style_of(icon: Option<&str>, color: Option<&str>) -> Option<ItemStyle> {
    let icon = icon.and_then(icon_by_id);
    let color = color.and_then(parse_color);
    (icon.is_some() || color.is_some()).then_some(ItemStyle { icon, color })
}

pub fn resolve_color(c: ItemColor, p: &Palette) -> Hsla {
    match c {
        ItemColor::Swatch(s) => {
            let i = SWATCHES.iter().position(|w| *w == s).unwrap_or(0);
            p.swatches[i]
        }
        ItemColor::Hex(v) => rgb(v).into(),
    }
}

/// The row's glyph: the icon, else a folder or file mark.
pub fn row_glyph(style: &ItemStyle, folder: bool) -> IconName {
    match style.icon {
        Some(d) => d.icon,
        None if folder => IconName::Folder,
        None => IconName::FileText,
    }
}

/// The resolver the editors use for heading bullets; the palette is read at call time, so a theme switch applies.
pub fn heading_marks(palette: Rc<Cell<Palette>>) -> en_editor::HeadingMarks {
    Rc::new(move |icon, color| {
        let s = style_of(icon, color)?;
        let p = palette.get();
        Some(en_editor::HeadingMark { icon: s.icon.map(|d| d.icon), color: s.color.map(|c| resolve_color(c, &p)) })
    })
}
