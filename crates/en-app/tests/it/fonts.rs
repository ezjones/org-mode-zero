//! Records which characters the bundled faces carry (cmap), so a misdrawn glyph can be told from a missing one.
use en_app::fonts::font_files;

const CHARS: &[(char, &str)] = &[
    ('\u{2013}', "en dash"),
    ('\u{2014}', "em dash"),
    ('\u{2018}', "left single quote"),
    ('\u{2019}', "right single quote"),
    ('\u{201C}', "left double quote"),
    ('\u{201D}', "right double quote"),
    ('\u{2026}', "ellipsis"),
    ('\u{00A0}', "no-break space"),
    ('\u{202F}', "narrow no-break space"),
    ('\u{2009}', "thin space"),
    ('\u{2007}', "figure space"),
];

#[test]
fn cmap_coverage_of_the_bundled_faces() {
    for (file, bytes) in font_files() {
        let face = ttf_parser::Face::parse(bytes, 0).unwrap();
        let missing: Vec<String> = CHARS
            .iter()
            .filter(|(c, _)| face.glyph_index(*c).is_none())
            .map(|(c, n)| format!("U+{:04X} {n}", *c as u32))
            .collect();
        println!("{file}: missing {missing:?}");
        // Punctuation the sidebar and editor show must be drawn by the face itself.
        for (c, n) in &CHARS[..7] {
            assert!(face.glyph_index(*c).is_some(), "{file} lacks U+{:04X} {n}", *c as u32);
        }
        // Space-likes (U+00A0 and below in CHARS) are recorded in the log above; display_label covers the gaps.
    }
}
