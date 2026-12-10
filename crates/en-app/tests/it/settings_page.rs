use en_app::settings::Settings;
use en_app::settings_page::{fields, key_rows, value_text, Section};
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

#[test]
fn fields_cover_the_design() {
    let f = fields();
    let mut counts = [0usize; 6];
    let mut order = vec![];
    for x in f {
        let i = match x.section {
            Section::Appearance => 0,
            Section::Keys => 1,
            Section::Files => 2,
            Section::Behaviour => 3,
            Section::Sidebar => 4,
            Section::Startup => 5,
        };
        counts[i] += 1;
        order.push(i);
    }
    assert_eq!(counts, [17, 3, 9, 6, 2, 1]);
    assert!(order.windows(2).all(|w| w[0] <= w[1]), "sections in page order");
    let mut keys: Vec<_> = f.iter().map(|x| x.key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), f.len());
}

#[test]
fn value_text_per_kind() {
    let s = Settings::default();
    assert_eq!(value_text(&s, "theme").as_deref(), Some("System"));
    assert_eq!(value_text(&s, "text_size").as_deref(), Some("16"));
    assert_eq!(value_text(&s, "show_markup").as_deref(), Some("Off"));
    assert_eq!(value_text(&s, "preset").as_deref(), Some("Emacs"));
    assert_eq!(value_text(&s, "default_fold").as_deref(), Some("Overview"));
    assert_eq!(value_text(&s, "tab_fold").as_deref(), Some("Toggle one level"));
    assert_eq!(value_text(&s, "autosave").as_deref(), Some("On"));
    assert_eq!(value_text(&s, "cursor_style").as_deref(), Some("Bar"));
    assert_eq!(value_text(&s, "cursor_blink").as_deref(), Some("Off"));
    assert_eq!(value_text(&s, "cursor_smooth").as_deref(), Some("Off"));
    assert_eq!(value_text(&s, "font_text").as_deref(), Some("Theme default"));
    assert_eq!(value_text(&s, "nope"), None);
}

#[test]
fn key_rows_use_the_preset() {
    let find = |rows: &[(String, String, &'static str)], n: &str| rows.iter().find(|r| r.0 == n).cloned();
    let e = key_rows(Preset::Emacs);
    assert_eq!(find(&e, "narrow-to-subtree").unwrap().1, "C-x n s");
    let m = key_rows(Preset::MacOs);
    assert_eq!(find(&m, "execute-extended-command").unwrap().1, "\u{21e7}\u{2318}P");
    assert!(find(&e, "previous-line").is_none());
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext, settings: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), b"* A\nbody\n");
    put(&data.path().join("settings.json"), settings.as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    Fx { win, ws, _root: root, data }
}

impl Fx {
    fn set(&self, cx: &mut TestAppContext, k: &str, v: &str) -> Result<(), String> {
        cx.update_window(self.win, |_, window, cx| self.ws.update(cx, |w, cx| w.set_setting(k, v, window, cx))).unwrap()
    }
    fn file(&self) -> String {
        std::fs::read_to_string(self.data.path().join("settings.json")).unwrap()
    }
}

#[gpui_kit::test]
fn set_setting_applies_live_and_saves(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    fx.set(cx, "show_markup", "true").unwrap();
    assert!(fx.ws.read_with(cx, |w, _| w.show_markup()));
    let v: serde_json::Value = serde_json::from_str(&fx.file()).unwrap();
    assert_eq!(v["show_markup"], true);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).as_deref(), Some("Saved settings"));
    fx.set(cx, "preset", "windows").unwrap();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.preset()), Preset::Windows);
    let before = fx.file();
    assert!(fx.set(cx, "text_size", "40").is_err());
    assert_eq!(fx.set(cx, "nope", "1").unwrap_err(), "no setting nope");
    assert_eq!(fx.set(cx, "show_markup", "maybe").unwrap_err(), "bad value for show_markup: maybe");
    assert_eq!(fx.file(), before);
}

fn drawn(cx: &mut TestAppContext, win: AnyWindowHandle, sel: &'static str) -> bool {
    let mut vcx = gpui_kit::VisualTestContext::from_window(win, cx);
    vcx.run_until_parked();
    vcx.debug_bounds(sel).is_some()
}

fn open_settings(fx: &Fx, cx: &mut TestAppContext, section: Option<Section>) {
    cx.update_window(fx.win, |_, window, cx| fx.ws.update(cx, |w, cx| w.open_settings(section, window, cx))).unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn cursor_settings_apply_and_validate(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    fx.set(cx, "cursor_style", "block").unwrap();
    fx.set(cx, "cursor_blink", "smooth").unwrap();
    fx.set(cx, "cursor_smooth", "true").unwrap();
    let v: serde_json::Value = serde_json::from_str(&fx.file()).unwrap();
    assert_eq!((v["cursor_style"].as_str(), v["cursor_blink"].as_str(), v["cursor_smooth"].as_bool()), (Some("block"), Some("smooth"), Some(true)));
    let before = fx.file();
    assert_eq!(fx.set(cx, "cursor_style", "zigzag").unwrap_err(), "bad value for cursor_style: zigzag");
    assert!(fx.set(cx, "cursor_blink", "flash").is_err());
    assert!(fx.set(cx, "cursor_smooth", "maybe").is_err());
    assert_eq!(fx.file(), before);
}

#[gpui_kit::test]
fn page_rows_render(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    open_settings(&fx, cx, None);
    for f in fields() {
        let sel: &'static str = Box::leak(format!("settings-row-{}", f.key).into_boxed_str());
        let expect = !(f.key == "theme_dark" || f.key == "theme_light");
        assert_eq!(drawn(cx, fx.win, sel), expect, "{sel}");
    }
    fx.set(cx, "theme", "system").unwrap();
    assert!(drawn(cx, fx.win, "settings-row-theme_dark"));
    assert!(drawn(cx, fx.win, "settings-row-theme_light"));
}

#[gpui_kit::test]
fn describe_bindings_opens_keys(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    cx.update_window(fx.win, |_, window, cx| fx.ws.update(cx, |w, cx| w.run_command("app::describe_bindings", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, cx| w.settings_active(cx)));
    let page = fx.ws.read_with(cx, |w, cx| w.settings_page(cx)).expect("page");
    assert_eq!(page.read_with(cx, |p, _| p.scroll_target()), Some(Section::Keys));
}

#[gpui_kit::test]
fn a_switch_click_saves(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    open_settings(&fx, cx, None);
    assert!(!fx.ws.read_with(cx, |w, _| w.show_markup()));
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let b = vcx.debug_bounds("settings-switch-show_markup").expect("switch drawn");
    vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
    vcx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.show_markup()));
    let v: serde_json::Value = serde_json::from_str(&fx.file()).unwrap();
    assert_eq!(v["show_markup"], true);
}

fn small_window(fx: &Fx, cx: &mut TestAppContext) -> gpui_kit::VisualTestContext {
    let vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(500.)));
    vcx.run_until_parked();
    vcx
}

fn numbers(fx: &Fx, cx: &mut TestAppContext) -> (f32, f32) {
    let page = fx.ws.read_with(cx, |w, cx| w.settings_page(cx)).expect("page");
    page.read_with(cx, |p, _| p.scroll_numbers())
}

#[gpui_kit::test]
fn page_taller_than_window_scrolls_with_the_wheel(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    open_settings(&fx, cx, None);
    let mut vcx = small_window(&fx, cx);
    let b = vcx.debug_bounds("settings-row-theme").expect("row drawn");
    let (off, max) = numbers(&fx, &mut vcx);
    assert_eq!(off, 0.0);
    assert!(max > 100.0, "page overflows the window, max scroll {max}");
    vcx.simulate_event(gpui_kit::ScrollEvent {
        position: b.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-200.))),
        ..Default::default()
    });
    vcx.run_until_parked();
    let (off, _) = numbers(&fx, &mut vcx);
    assert!(off > 100.0, "wheel moved the page, offset {off}");
}

#[gpui_kit::test]
fn open_settings_files_puts_files_at_the_top(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    let mut vcx = small_window(&fx, cx);
    open_settings(&fx, &mut vcx, Some(Section::Files));
    vcx.run_until_parked();
    let (off, max) = numbers(&fx, &mut vcx);
    assert!(off > 0.0 && max > 0.0, "scrolled to Files: {off} of {max}");
    let b = vcx.debug_bounds("settings-row-autosave").expect("autosave drawn");
    let win = vcx.debug_bounds("settings-page").expect("page bounds");
    assert!(b.top() >= win.top() && b.bottom() <= win.bottom(), "autosave visible {b:?} in {win:?}");
}

#[gpui_kit::test]
fn page_keys_scroll_and_the_last_field_is_reachable(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    let mut vcx = small_window(&fx, cx);
    open_settings(&fx, &mut vcx, None);
    // Focus the page (a click on it, as a user would).
    let page = fx.ws.read_with(&vcx, |w, cx| w.settings_page(cx)).expect("page");
    vcx.update(|window, cx| page.read(cx).focus.clone().focus(window, cx));
    vcx.run_until_parked();
    vcx.simulate_keystrokes("pagedown");
    vcx.run_until_parked();
    let (off, max) = numbers(&fx, &mut vcx);
    assert!(off > 200.0 && off < max, "pagedown moved the page, offset {off} of {max}");
    vcx.simulate_keystrokes("pageup");
    vcx.run_until_parked();
    assert_eq!(numbers(&fx, &mut vcx).0, 0.0);
    for _ in 0..40 {
        vcx.simulate_keystrokes("pagedown");
    }
    vcx.run_until_parked();
    let (off, max) = numbers(&fx, &mut vcx);
    assert_eq!(off, max, "scrolled to the end");
}

#[gpui_kit::test]
fn font_settings_override_the_theme_and_clear_back_to_it(cx: &mut TestAppContext) {
    let fx = open(cx, r#"{"theme":"doom-one"}"#);
    let theme = fx.ws.read_with(cx, |w, _| w.palette());
    fx.set(cx, "font_text", "  Noto Serif ").unwrap();
    fx.set(cx, "font_mono", "Fira Code").unwrap();
    fx.set(cx, "font_ui", "Inter").unwrap();
    let p = fx.ws.read_with(cx, |w, _| w.palette());
    assert_eq!((p.text_font, p.mono_font, p.ui_font), ("Noto Serif", "Fira Code", "Inter"));
    assert_eq!(p.ui_mono_font, theme.ui_mono_font, "times keep the theme's monospace");
    let kit = cx.update(|cx| gpui_kit::component::Theme::global(cx).font_family.to_string());
    assert_eq!(kit, "Inter", "the kit's widgets are chrome: they follow the interface font");
    let v: serde_json::Value = serde_json::from_str(&fx.file()).unwrap();
    assert_eq!(v["font_text"], "Noto Serif");
    // A theme change keeps the chosen fonts.
    fx.set(cx, "theme", "doom-one-light").unwrap();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.palette().text_font), "Noto Serif");
    fx.set(cx, "font_text", "").unwrap();
    let p = fx.ws.read_with(cx, |w, _| w.palette());
    assert_eq!(p.text_font, theme.text_font, "empty is the theme's font again");
    assert_eq!(p.mono_font, "Fira Code");
}
