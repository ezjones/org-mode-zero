use en_app::doom::*;

fn get(id: &str) -> &'static DoomTheme {
    theme(id).unwrap()
}

#[test]
fn themes_in_order() {
    let ids: Vec<_> = themes().iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        [
            "doom-molokai",
            "doom-one",
            "doom-one-light",
            "doom-vibrant",
            "doom-nord",
            "doom-gruvbox",
            "doom-dracula",
            "doom-solarized-dark",
            "doom-solarized-light",
            "doom-tokyo-night"
        ]
    );
    let light: Vec<_> = themes().iter().filter(|t| !t.dark).map(|t| t.id).collect();
    assert_eq!(light, ["doom-one-light", "doom-solarized-light"]);
}

#[test]
fn spot_values() {
    assert_eq!(get("doom-molokai").pal.bg, 0x1c1e1f);
    assert_eq!(get("doom-molokai").org.levels[0], 0xfb2874);
    assert_eq!(get("doom-gruvbox").pal.bg, 0x282828);
    assert_eq!(get("doom-gruvbox").pal.bg_alt, 0x1d2021);
    assert_eq!(get("doom-solarized-dark").pal.fg, 0x839496);
    assert_eq!(get("doom-tokyo-night").sem.highlight, 0xb4f9f8);
    assert_eq!(get("doom-dracula").org.levels[2], 0xd4b9fb);
}

#[test]
fn derived_colours_follow_formula() {
    assert_eq!(lighten(0x51afef, 0.25), 0x7dc3f3);
    assert_eq!(darken(0x268bd2, 0.2), 0x1e6fa8);
    assert_eq!(blend(0xb58900, 0xfdf6e3, 0.04), 0xfaf2da);
    assert_eq!(darken(0x928374, 0.15), 0x7c6f63);
    let one = get("doom-one");
    assert_eq!(one.org.levels[3], lighten(one.pal.blue, 0.25));
}

#[test]
fn body_and_heading_contrast() {
    for t in themes() {
        assert!(contrast(t.pal.fg, t.pal.bg) >= 4.5, "{} fg", t.id);
        for i in 0..3 {
            assert!(contrast(t.org.levels[i], t.pal.bg) >= 2.5, "{} level {}", t.id, i + 1);
        }
    }
}

#[test]
fn derived_table_values_equal_formula() {
    for t in themes() {
        if matches!(t.id, "doom-gruvbox" | "doom-dracula" | "doom-solarized-dark") {
            continue;
        }
        let (b, m) = (t.pal.blue, t.pal.magenta);
        let want = [lighten(b, 0.25), lighten(m, 0.25), lighten(b, 0.5), lighten(m, 0.5), lighten(b, 0.8)];
        assert_eq!(&t.org.levels[3..8], &want, "{}", t.id);
    }
}

#[test]
fn chip_backgrounds_blend() {
    let t = get("doom-molokai");
    let p = en_app::theme::palette_of(t);
    assert_eq!(p.org.todo.bg, gpui_kit::Hsla::from(gpui_kit::rgb(blend(0xe2c770, 0x1c1e1f, 0.2))));
}
