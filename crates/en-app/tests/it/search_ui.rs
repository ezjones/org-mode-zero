use en_app::search_ui::{SearchSource, footer, step, upper_third_offset};
use en_ext::Preset;

#[test]
fn step_wraps() {
    assert_eq!(step(2, 3, 1), 0);
    assert_eq!(step(0, 3, -1), 2);
    assert_eq!(step(0, 0, 1), 0);
    assert_eq!(step(1, 3, 1), 2);
}

#[test]
fn sources_cycle() {
    assert_eq!(SearchSource::Tabs.next(), SearchSource::Text);
    assert_eq!(SearchSource::Text.prev(), SearchSource::Tabs);
    assert_eq!(SearchSource::Text.label(), "Text");
    assert_eq!(SearchSource::ALL.len(), 4);
}

#[test]
fn upper_third_is_clamped() {
    assert_eq!(upper_third_offset(900., 100., 600., 3000.), 600.);
    assert_eq!(upper_third_offset(150., 100., 600., 3000.), 0.);
    assert_eq!(upper_third_offset(2950., 100., 600., 3000.), 2400.);
}

#[test]
fn footer_per_preset() {
    let e = footer(Preset::Emacs);
    assert!(e.contains("C-n / C-p"), "{e}");
    assert!(e.contains("ESC"), "{e}");
    let w = footer(Preset::Windows);
    assert!(w.contains("Esc"), "{w}");
    assert!(!w.contains("Ctrl+N"), "{w}");
}
