//! The iA Writer and Geist faces, compiled in. A face that fails to register degrades; it never panics at start.
use gpui_kit::*;

/// A theme's text and monospace families.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontSet {
    /// Proportional family (headings, prose, lists).
    pub text: &'static str,
    /// Monospace family (blocks, tables, code, drawers).
    pub mono: &'static str,
    /// UI family (agenda, toolbar, quick capture): Geist in every theme.
    pub ui: &'static str,
    /// UI monospace family (times, grid labels): Geist Mono in every theme.
    pub ui_mono: &'static str,
}

/// iA Writer Quattro S and Mono S.
pub const IA: FontSet = FontSet { text: "iA Writer Quattro S", mono: "iA Writer Mono S", ui: "Geist", ui_mono: "Geist Mono" };
/// Geist and Geist Mono.
pub const GEIST: FontSet = FontSet { text: "Geist", mono: "Geist Mono", ui: "Geist", ui_mono: "Geist Mono" };

/// The 24 bundled TTFs (iA Writer: 4 styles of each family; Geist: 8 of each), by file name.
pub fn font_files() -> Vec<(&'static str, &'static [u8])> {
    vec![
        ("iAWriterQuattroS-Regular.ttf", include_bytes!("../fonts/iAWriterQuattroS-Regular.ttf")),
        ("iAWriterQuattroS-Italic.ttf", include_bytes!("../fonts/iAWriterQuattroS-Italic.ttf")),
        ("iAWriterQuattroS-Bold.ttf", include_bytes!("../fonts/iAWriterQuattroS-Bold.ttf")),
        ("iAWriterQuattroS-BoldItalic.ttf", include_bytes!("../fonts/iAWriterQuattroS-BoldItalic.ttf")),
        ("iAWriterMonoS-Regular.ttf", include_bytes!("../fonts/iAWriterMonoS-Regular.ttf")),
        ("iAWriterMonoS-Italic.ttf", include_bytes!("../fonts/iAWriterMonoS-Italic.ttf")),
        ("iAWriterMonoS-Bold.ttf", include_bytes!("../fonts/iAWriterMonoS-Bold.ttf")),
        ("iAWriterMonoS-BoldItalic.ttf", include_bytes!("../fonts/iAWriterMonoS-BoldItalic.ttf")),
        ("Geist-Regular.ttf", include_bytes!("../fonts/Geist-Regular.ttf")),
        ("Geist-Italic.ttf", include_bytes!("../fonts/Geist-Italic.ttf")),
        ("Geist-Medium.ttf", include_bytes!("../fonts/Geist-Medium.ttf")),
        ("Geist-MediumItalic.ttf", include_bytes!("../fonts/Geist-MediumItalic.ttf")),
        ("Geist-SemiBold.ttf", include_bytes!("../fonts/Geist-SemiBold.ttf")),
        ("Geist-SemiBoldItalic.ttf", include_bytes!("../fonts/Geist-SemiBoldItalic.ttf")),
        ("Geist-Bold.ttf", include_bytes!("../fonts/Geist-Bold.ttf")),
        ("Geist-BoldItalic.ttf", include_bytes!("../fonts/Geist-BoldItalic.ttf")),
        ("GeistMono-Regular.ttf", include_bytes!("../fonts/GeistMono-Regular.ttf")),
        ("GeistMono-Italic.ttf", include_bytes!("../fonts/GeistMono-Italic.ttf")),
        ("GeistMono-Medium.ttf", include_bytes!("../fonts/GeistMono-Medium.ttf")),
        ("GeistMono-MediumItalic.ttf", include_bytes!("../fonts/GeistMono-MediumItalic.ttf")),
        ("GeistMono-SemiBold.ttf", include_bytes!("../fonts/GeistMono-SemiBold.ttf")),
        ("GeistMono-SemiBoldItalic.ttf", include_bytes!("../fonts/GeistMono-SemiBoldItalic.ttf")),
        ("GeistMono-Bold.ttf", include_bytes!("../fonts/GeistMono-Bold.ttf")),
        ("GeistMono-BoldItalic.ttf", include_bytes!("../fonts/GeistMono-BoldItalic.ttf")),
    ]
}

/// A user-chosen family name with a `'static` lifetime, so a palette can hold it. Each distinct name is leaked once.
pub fn intern(name: &str) -> &'static str {
    use std::sync::Mutex;
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = names.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.push(n);
    n
}

/// The families the font pickers offer: the bundled ones first, then every other installed family, sorted.
pub fn families(cx: &App) -> Vec<String> {
    let mut out: Vec<String> = [IA.text, IA.mono, GEIST.text, GEIST.mono].iter().map(|s| s.to_string()).collect();
    let mut rest: Vec<String> = cx.text_system().all_font_names().into_iter().filter(|n| !out.contains(n) && !n.starts_with('.')).collect();
    rest.sort_by_key(|n| n.to_lowercase());
    rest.dedup();
    out.extend(rest);
    out
}

/// Registers every face; logs failures and carries on.
pub fn register(cx: &mut App) {
    for (name, bytes) in font_files() {
        if let Err(e) = cx.text_system().add_fonts(vec![bytes.into()]) {
            eprintln!("orgsidian: font {name} failed to register: {e}");
        }
    }
    let names = cx.text_system().all_font_names();
    for fam in [IA.text, IA.mono, GEIST.text, GEIST.mono] {
        if !names.iter().any(|n| n == fam) {
            eprintln!("orgsidian: font family {fam:?} not available");
        }
    }
}
