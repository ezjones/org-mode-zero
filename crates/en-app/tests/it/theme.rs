use en_app::{fonts, theme};
use gpui_kit::{px, rgb, Hsla, TestAppContext};
use org_view::Face;

fn col(v: u32) -> Hsla {
    rgb(v).into()
}

#[test]
fn faces_map_per_table() {
    let t = en_app::doom::theme("doom-one").unwrap();
    let p = theme::palette_of(t);
    let ed = theme::editor_theme(&p, px(16.), &Default::default());
    assert_eq!((ed.faces)(Face::Heading(2)).0, col(0xc678dd));
    let code = (ed.faces)(Face::Code);
    assert_eq!((code.0, code.1, code.3), (col(0xda8548), Some(col(0x23272e)), true));
    assert_eq!((ed.faces)(Face::Timestamp).0, col(0xecbe7b));
    assert_eq!((ed.faces)(Face::Link).0, col(0x51afef));
    assert_eq!((ed.faces)(Face::Heading(9)).0, col(0x51afef));
    assert_eq!(f32::from(ed.line_height), 26.0);
}

#[gpui_kit::test]
fn font_files_are_bundled(cx: &mut TestAppContext) {
    let files = fonts::font_files();
    assert_eq!(files.len(), 24);
    for (name, bytes) in &files {
        assert!(!bytes.is_empty(), "{name} is empty");
    }
    // The test platform's text system lists no families, so check that every face loads instead.
    cx.update(|cx| {
        for (name, bytes) in &files {
            assert!(cx.text_system().add_fonts(vec![(*bytes).into()]).is_ok(), "{name} failed to register");
        }
        fonts::register(cx);
    });
}

#[test]
fn heading_weights_come_from_the_theme() {
    use gpui_kit::*;
    let p = theme::palette_of(en_app::doom::theme("doom-one").unwrap());
    assert_eq!(p.heading_weights, [FontWeight::BOLD, FontWeight::SEMIBOLD]);
    assert_eq!((p.text_font, p.mono_font), (fonts::GEIST.text, fonts::GEIST.mono));
}

#[gpui_kit::test]
fn kit_chrome_is_set_in_the_ui_family_after_init_and_switch(cx: &mut TestAppContext) {
    use gpui_kit::component::Theme;
    cx.update(|cx| {
        en_app::init(cx);
        // Menus, inputs, buttons and tips are chrome: the UI family in every theme, never the document's.
        assert_eq!(Theme::global(cx).font_family.as_ref(), fonts::GEIST.ui);
        assert_eq!(Theme::global(cx).mono_font_family.as_ref(), fonts::GEIST.ui_mono);
        for id in ["doom-one", "doom-one-light", "doom-molokai"] {
            let t = en_app::doom::theme(id).unwrap();
            theme::install(cx, t, &Default::default());
            assert_eq!(Theme::global(cx).font_family.as_ref(), t.fonts.ui, "{id}");
            assert_eq!(Theme::global(cx).mono_font_family.as_ref(), t.fonts.ui_mono, "{id}");
        }
    });
}

#[test]
fn open_file_label_keeps_ellipsis() {
    let label = en_ext::command("app::open_file").unwrap().menu.as_ref().unwrap().label;
    assert_eq!(label, "Open File\u{2026}");
}

/// #431: the kit fields the swapped widgets read come from the palette, not the kit's defaults.
#[gpui_kit::test]
fn kit_widget_fields_come_from_the_palette(cx: &mut TestAppContext) {
    use gpui_kit::component::Theme;
    use gpui_kit::Background;
    cx.update(|cx| {
        en_app::init(cx);
        for id in ["doom-one", "doom-one-light"] {
            let t = en_app::doom::theme(id).unwrap();
            let p = theme::palette_of(t);
            theme::install(cx, t, &Default::default());
            let kit = Theme::global(cx);
            assert_eq!((kit.input, kit.primary_foreground), (p.border, p.bg), "{id}: checkbox");
            assert_eq!((kit.button_foreground, kit.button_hover), (p.fg, p.selection), "{id}: button");
            assert_eq!((kit.tab_foreground, kit.tab_active_foreground), (p.muted, p.fg), "{id}: tabs");
            assert_eq!(kit.tokens.secondary_hover.background, Background::from(p.selection), "{id}: hover");
            assert_eq!(kit.tokens.popover.background, Background::from(p.bg_alt), "{id}: tooltip");
            assert_eq!(kit.popover_foreground, p.fg, "{id}: tooltip text");
            // Scrollbars are drawn whenever there is more than fits, in the palette's muted ink.
            assert_eq!(kit.scrollbar_mode, gpui_kit::component::scroll::ScrollbarMode::Always, "{id}");
            assert_eq!(kit.scrollbar_thumb, p.muted.opacity(0.32), "{id}: thumb");
        }
    });
}
