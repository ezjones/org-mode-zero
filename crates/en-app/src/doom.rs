//! Ten doom themes as const data, plus the colour helpers.
//!
//! The values of the `doom-` entries in this file are from doom-themes
//! (https://github.com/doomemacs/themes), MIT; the licence is in
//! `crates/en-app/licenses/doom-themes-MIT.txt`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pal {
    pub bg: u32,
    pub bg_alt: u32,
    pub fg: u32,
    pub fg_alt: u32,
    pub base: [u32; 9],
    pub red: u32,
    pub orange: u32,
    pub green: u32,
    pub teal: u32,
    pub yellow: u32,
    pub blue: u32,
    pub dark_blue: u32,
    pub magenta: u32,
    pub violet: u32,
    pub cyan: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sem {
    pub highlight: u32,
    pub comments: u32,
    pub doc_comments: u32,
    pub builtin: u32,
    pub region: u32,
    pub vertical_bar: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgFaces {
    pub levels: [u32; 8],
    pub todo: u32,
    pub done: u32,
    pub tag: u32,
    pub date: u32,
    pub block_bg: u32,
    pub code: u32,
    pub verbatim: u32,
    pub link: u32,
    pub drawer: u32,
    pub title: u32,
    pub ellipsis: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoomTheme {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    pub pal: Pal,
    pub sem: Sem,
    pub org: OrgFaces,
    pub fonts: crate::fonts::FontSet,
    /// Weights of headings: index 0 for levels 1-3, index 1 for levels 4 and deeper.
    pub heading_weights: [u16; 2],
}

fn channels(c: u32) -> [f64; 3] {
    [((c >> 16) & 0xff) as f64, ((c >> 8) & 0xff) as f64, (c & 0xff) as f64]
}

/// Per channel `round(a*t + b*(1-t))`, halves rounded up.
pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let t = (t as f64 * 1e6).round() / 1e6;
    let (x, y) = (channels(a), channels(b));
    let mut out = 0u32;
    for i in 0..3 {
        let v = ((x[i] * t + y[i] * (1.0 - t)) + 0.5).floor().clamp(0.0, 255.0) as u32;
        out = (out << 8) | v;
    }
    out
}

pub fn lighten(c: u32, t: f32) -> u32 {
    blend(c, 0xffffff, 1.0 - t)
}

pub fn darken(c: u32, t: f32) -> u32 {
    blend(c, 0x000000, 1.0 - t)
}

fn luminance(c: u32) -> f64 {
    let f = |v: f64| {
        let v = v / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = channels(c);
    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

/// WCAG 2 contrast ratio.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    ((x.max(y) + 0.05) / (x.min(y) + 0.05)) as f32
}

/// The doom-themes licence notice, shipped beside the exe and in the binary.
pub const LICENSE: &str = include_str!("../licenses/doom-themes-MIT.txt");

impl DoomTheme {
    /// `Doom One Light`: how the theme is named to the user.
    pub fn display_name(&self) -> String {
        let mut out = String::new();
        if self.id.starts_with("doom-") {
            out.push_str("Doom");
        }
        for w in self.name.split(' ') {
            if !out.is_empty() {
                out.push(' ');
            }
            let mut c = w.chars();
            if let Some(f) = c.next() {
                out.extend(f.to_uppercase());
                out.push_str(c.as_str());
            }
        }
        out
    }
}

pub fn themes() -> &'static [DoomTheme] {
    &THEMES
}

pub fn theme(id: &str) -> Option<&'static DoomTheme> {
    THEMES.iter().find(|t| t.id == id)
}

static THEMES: [DoomTheme; 10] = [
    DoomTheme {
        id: "doom-molokai",
        name: "molokai",
        dark: true,
        pal: Pal { bg: 0x1c1e1f, bg_alt: 0x222323, fg: 0xd6d6d4, fg_alt: 0x556172, base: [0x1b2229, 0x151617, 0x1d1f20, 0x2d2e2e, 0x4e4e4e, 0x555556, 0x767679, 0xcfc0c5, 0xffffff], red: 0xe74c3c, orange: 0xfd971f, green: 0xb6e63e, teal: 0xb6e63e, yellow: 0xe2c770, blue: 0x268bd2, dark_blue: 0x727280, magenta: 0xfb2874, violet: 0x9c91e4, cyan: 0x66d9ef },
        sem: Sem { highlight: 0xfd971f, comments: 0x555556, doc_comments: 0x808080, builtin: 0xfd971f, region: 0x4e4e4e, vertical_bar: 0x333435 },
        org: OrgFaces { levels: [0xfb2874, 0xfd971f, 0x9c91e4, 0x5ca8dd, 0xfc5e97, 0x93c5e9, 0xfd94ba, 0xd4e8f6], todo: 0xe2c770, done: 0x555556, tag: 0xe2c770, date: 0xe2c770, block_bg: 0x2d2e2e, code: 0xfd971f, verbatim: 0xb6e63e, link: 0xfd971f, drawer: 0x555556, title: 0xfd971f, ellipsis: 0xfd971f },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-one",
        name: "one",
        dark: true,
        pal: Pal { bg: 0x282c34, bg_alt: 0x21242b, fg: 0xbbc2cf, fg_alt: 0x5b6268, base: [0x1b2229, 0x1c1f24, 0x202328, 0x23272e, 0x3f444a, 0x5b6268, 0x73797e, 0x9ca0a4, 0xdfdfdf], red: 0xff6c6b, orange: 0xda8548, green: 0x98be65, teal: 0x4db5bd, yellow: 0xecbe7b, blue: 0x51afef, dark_blue: 0x2257a0, magenta: 0xc678dd, violet: 0xa9a1e1, cyan: 0x46d9ff },
        sem: Sem { highlight: 0x51afef, comments: 0x5b6268, doc_comments: 0x84898e, builtin: 0xc678dd, region: 0x42454b, vertical_bar: 0x191c20 },
        org: OrgFaces { levels: [0x51afef, 0xc678dd, 0xa9a1e1, 0x7dc3f3, 0xd49ae6, 0xa8d7f7, 0xe3bcee, 0xdceffc], todo: 0x98be65, done: 0x5b6268, tag: 0x84898e, date: 0xecbe7b, block_bg: 0x23272e, code: 0xda8548, verbatim: 0x98be65, link: 0x51afef, drawer: 0x5b6268, title: 0xc678dd, ellipsis: 0x5b6268 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-one-light",
        name: "one light",
        dark: false,
        pal: Pal { bg: 0xfafafa, bg_alt: 0xf0f0f0, fg: 0x383a42, fg_alt: 0xc6c7c7, base: [0xf0f0f0, 0xe7e7e7, 0xdfdfdf, 0xc6c7c7, 0x9ca0a4, 0x383a42, 0x202328, 0x1c1f24, 0x1b2229], red: 0xe45649, orange: 0xda8548, green: 0x50a14f, teal: 0x4db5bd, yellow: 0x986801, blue: 0x4078f2, dark_blue: 0xa0bcf8, magenta: 0xa626a4, violet: 0xb751b6, cyan: 0x0184bc },
        sem: Sem { highlight: 0x4078f2, comments: 0x9ca0a4, doc_comments: 0x85888b, builtin: 0xa626a4, region: 0xd8d8d8, vertical_bar: 0xc9c9c9 },
        org: OrgFaces { levels: [0xe45649, 0xda8548, 0xb751b6, 0x709af5, 0xbc5cbb, 0xa0bcf9, 0xd393d2, 0xd9e4fc], todo: 0x50a14f, done: 0x383a42, tag: 0x85888b, date: 0x986801, block_bg: 0xe7e7e7, code: 0xda8548, verbatim: 0x50a14f, link: 0x4078f2, drawer: 0x9ca0a4, title: 0xa626a4, ellipsis: 0xe45649 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-vibrant",
        name: "vibrant",
        dark: true,
        pal: Pal { bg: 0x242730, bg_alt: 0x2a2e38, fg: 0xbbc2cf, fg_alt: 0x5d656b, base: [0x1c1f24, 0x1c1f24, 0x21272d, 0x23272e, 0x484854, 0x62686e, 0x757b80, 0x9ca0a4, 0xdfdfdf], red: 0xff665c, orange: 0xe69055, green: 0x7bc275, teal: 0x4db5bd, yellow: 0xfcce7b, blue: 0x51afef, dark_blue: 0x1f5582, magenta: 0xc57bdb, violet: 0xa991f1, cyan: 0x5cefff },
        sem: Sem { highlight: 0x51afef, comments: 0x62686e, doc_comments: 0x7f7f87, builtin: 0xc57bdb, region: 0x3d4451, vertical_bar: 0x1c1f24 },
        org: OrgFaces { levels: [0x51afef, 0xc57bdb, 0xa991f1, 0x7dc3f3, 0xd49ce4, 0xa8d7f7, 0xe2bded, 0xdceffc], todo: 0x7bc275, done: 0x62686e, tag: 0x7f7f87, date: 0xfcce7b, block_bg: 0x202329, code: 0xe69055, verbatim: 0x7bc275, link: 0x51afef, drawer: 0x62686e, title: 0xc57bdb, ellipsis: 0x62686e },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-nord",
        name: "nord",
        dark: true,
        pal: Pal { bg: 0x2e3440, bg_alt: 0x272c36, fg: 0xeceff4, fg_alt: 0xe5e9f0, base: [0x191c25, 0x242832, 0x2c333f, 0x373e4c, 0x434c5e, 0x4c566a, 0x9099ab, 0xd8dee9, 0xf0f4fc], red: 0xbf616a, orange: 0xd08770, green: 0xa3be8c, teal: 0x8fbcbb, yellow: 0xebcb8b, blue: 0x81a1c1, dark_blue: 0x5e81ac, magenta: 0xb48ead, violet: 0x5d80ae, cyan: 0x88c0d0 },
        sem: Sem { highlight: 0x81a1c1, comments: 0x707888, doc_comments: 0x79808f, builtin: 0x81a1c1, region: 0x434c5e, vertical_bar: 0x1d2028 },
        org: OrgFaces { levels: [0x81a1c1, 0xb48ead, 0x5d80ae, 0xa1b9d1, 0xc7aac2, 0xc0d0e0, 0xdac7d6, 0xe6ecf3], todo: 0xa3be8c, done: 0x4c566a, tag: 0x79808f, date: 0xebcb8b, block_bg: 0x373e4c, code: 0xd08770, verbatim: 0xa3be8c, link: 0x81a1c1, drawer: 0x707888, title: 0x81a1c1, ellipsis: 0x707888 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-gruvbox",
        name: "gruvbox",
        dark: true,
        pal: Pal { bg: 0x282828, bg_alt: 0x1d2021, fg: 0xebdbb2, fg_alt: 0xd5c4a1, base: [0x0d1011, 0x1d2021, 0x282828, 0x3c3836, 0x665c54, 0x7c6f64, 0x928374, 0xd5c4a1, 0xfbf1c7], red: 0xfb4934, orange: 0xfe8019, green: 0xb8bb26, teal: 0x8ec07c, yellow: 0xfabd2f, blue: 0x83a598, dark_blue: 0x458588, magenta: 0xb16286, violet: 0xd3869b, cyan: 0x8ec07c },
        sem: Sem { highlight: 0xfabd2f, comments: 0x928374, doc_comments: 0xe0d3b9, builtin: 0xfe8019, region: 0x504945, vertical_bar: 0x504945 },
        org: OrgFaces { levels: [0xd3869b, 0x8ec07c, 0xb8bb26, 0xdc9eaf, 0x8eb68f, 0xe5b6c3, 0xb4ceb5, 0xedcfd7], todo: 0xb8bb26, done: 0x7c6f64, tag: 0x7c6f63, date: 0xb8bb26, block_bg: 0x3c3836, code: 0xfe8019, verbatim: 0xfabd2f, link: 0xfabd2f, drawer: 0xbbd9b0, title: 0xfb4934, ellipsis: 0x928374 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-dracula",
        name: "dracula",
        dark: true,
        pal: Pal { bg: 0x282a36, bg_alt: 0x1e2029, fg: 0xf8f8f2, fg_alt: 0xe2e2dc, base: [0x1e2029, 0x282a36, 0x373844, 0x44475a, 0x565761, 0x6272a4, 0xb6b6b2, 0xccccc7, 0xf8f8f2], red: 0xff5555, orange: 0xffb86c, green: 0x50fa7b, teal: 0x0189cc, yellow: 0xf1fa8c, blue: 0x61bfff, dark_blue: 0x0189cc, magenta: 0xff79c6, violet: 0xbd93f9, cyan: 0x8be9fd },
        sem: Sem { highlight: 0xbd93f9, comments: 0x6272a4, doc_comments: 0x8995bb, builtin: 0xffb86c, region: 0x44475a, vertical_bar: 0x242631 },
        org: OrgFaces { levels: [0xff79c6, 0xbd93f9, 0xd4b9fb, 0xffa8da, 0xe5d4fd, 0xffc9e8, 0xf5effe, 0xffebf6], todo: 0x50fa7b, done: 0x6272a4, tag: 0x8995bb, date: 0xf1fa8c, block_bg: 0x44475a, code: 0xffb86c, verbatim: 0x50fa7b, link: 0xbd93f9, drawer: 0x6272a4, title: 0xffb86c, ellipsis: 0x6272a4 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-solarized-dark",
        name: "solarized dark",
        dark: true,
        pal: Pal { bg: 0x002b36, bg_alt: 0x00212b, fg: 0x839496, fg_alt: 0x657b83, base: [0x073642, 0x03282f, 0x00212c, 0x13383c, 0x56697a, 0x405a61, 0x96a7a9, 0x788484, 0x626c6c], red: 0xdc322f, orange: 0xcb4b16, green: 0x859900, teal: 0x35a69c, yellow: 0xb58900, blue: 0x268bd2, dark_blue: 0x3f88ad, magenta: 0xd33682, violet: 0x6c71c4, cyan: 0x2aa198 },
        sem: Sem { highlight: 0x268bd2, comments: 0x405a61, doc_comments: 0x35a69c, builtin: 0x268bd2, region: 0x073642, vertical_bar: 0x021418 },
        org: OrgFaces { levels: [0x268bd2, 0x859900, 0x35a69c, 0x1e6fa8, 0x6a7a00, 0x2a857d, 0x17537e, 0x505c00], todo: 0x859900, done: 0x405a61, tag: 0x35a69c, date: 0xb58900, block_bg: 0x073642, code: 0xcb4b16, verbatim: 0x859900, link: 0x268bd2, drawer: 0x405a61, title: 0x268bd2, ellipsis: 0x405a61 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-solarized-light",
        name: "solarized light",
        dark: false,
        pal: Pal { bg: 0xfdf6e3, bg_alt: 0xeee8d5, fg: 0x556b72, fg_alt: 0x7b8787, base: [0xfffbf0, 0xfcf8ed, 0xfcf7e8, 0xf2e6ce, 0xe1dbcd, 0xd6d6d6, 0x96a7a9, 0x788484, 0x626c6c], red: 0xdc322f, orange: 0xcb4b16, green: 0x859900, teal: 0x35a69c, yellow: 0xb58900, blue: 0x268bd2, dark_blue: 0x3f88ad, magenta: 0xd33682, violet: 0x6c71c4, cyan: 0x2aa198 },
        sem: Sem { highlight: 0x268bd2, comments: 0x96a7a9, doc_comments: 0x35a69c, builtin: 0xd33682, region: 0xd6d1c0, vertical_bar: 0xe1dbcd },
        org: OrgFaces { levels: [0x268bd2, 0xd33682, 0x6c71c4, 0x5ca8dd, 0xde68a1, 0x93c5e9, 0xe99bc1, 0xd4e8f6], todo: 0x859900, done: 0xd6d6d6, tag: 0x35a69c, date: 0xb58900, block_bg: 0xfaf2da, code: 0xcb4b16, verbatim: 0x859900, link: 0x268bd2, drawer: 0x96a7a9, title: 0xd33682, ellipsis: 0x96a7a9 },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
    DoomTheme {
        id: "doom-tokyo-night",
        name: "tokyo night",
        dark: true,
        pal: Pal { bg: 0x1a1b26, bg_alt: 0x13141c, fg: 0xa9b1d6, fg_alt: 0xc0caf5, base: [0x414868, 0x51587a, 0x61698b, 0x71799d, 0x8189af, 0x9099c0, 0xa0aad2, 0xb0bae3, 0xc0caf5], red: 0xf7768e, orange: 0xff9e64, green: 0x73daca, teal: 0x2ac3de, yellow: 0xe0af68, blue: 0x7aa2f7, dark_blue: 0x565f89, magenta: 0xbb9af7, violet: 0x9aa5ce, cyan: 0xb4f9f8 },
        sem: Sem { highlight: 0xb4f9f8, comments: 0x51587a, doc_comments: 0x7d829b, builtin: 0xf7768e, region: 0x414868, vertical_bar: 0x252631 },
        org: OrgFaces { levels: [0x7aa2f7, 0xbb9af7, 0x9aa5ce, 0x9bb9f9, 0xccb3f9, 0xbdd1fb, 0xddcdfb, 0xe4ecfd], todo: 0x73daca, done: 0x9099c0, tag: 0x7d829b, date: 0xe0af68, block_bg: 0x222531, code: 0xff9e64, verbatim: 0x73daca, link: 0xb4f9f8, drawer: 0x51587a, title: 0xf7768e, ellipsis: 0x51587a },
        fonts: crate::fonts::GEIST,
        heading_weights: [700, 600],
    },
];
