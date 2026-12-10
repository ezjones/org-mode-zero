use en_app::app_data::AppData;
use en_app::settings;
use en_app::{doom, theme};
use org_core::Startup;
use std::path::Path;

fn data(dir: &Path) -> AppData {
    AppData::new(dir.to_path_buf(), &[]).expect("tempdir is not protected")
}

#[test]
fn defaults_when_missing() {
    let t = tempfile::tempdir().unwrap();
    let s = settings::load(&data(t.path()));
    assert_eq!(s.root, dirs::home_dir().unwrap().join("org"));
    assert_eq!(s.theme, "system");
    assert_eq!(s.default_fold, Startup::Overview);
    assert_eq!(s.tab_fold, org_view::TabFold::Toggle);
    assert_eq!(s.sidebar_w, 260.0);
    assert!(!s.panel_open);
    assert!(s.sidebar_open.is_empty());
    assert!(s.extra.is_empty());
}

#[test]
fn unknown_keys_survive_a_save() {
    let t = tempfile::tempdir().unwrap();
    let d = data(t.path());
    std::fs::write(t.path().join("settings.json"), r#"{"future":{"a":[1,2]},"sidebar_w":300.0}"#).unwrap(); // gate: allowed
    let mut s = settings::load(&d);
    assert_eq!(s.sidebar_w, 300.0);
    assert!(s.extra.contains_key("future"));
    s.theme = "doom-nord".into();
    s.default_fold = Startup::ShowLevels(3);
    settings::save(&d, &s).unwrap();
    let back = settings::load(&d);
    assert_eq!(back.theme, "doom-nord");
    assert_eq!(back.default_fold, Startup::ShowLevels(3));
    let raw: serde_json::Value = serde_json::from_str(&d.read("settings.json").unwrap()).unwrap();
    assert_eq!(raw["future"], serde_json::json!({"a":[1,2]}));
    assert_eq!(raw["default_fold"], "show3levels");
}

#[test]
fn unreadable_file_is_kept() {
    let t = tempfile::tempdir().unwrap();
    let d = data(t.path());
    let p = t.path().join("settings.json");
    std::fs::write(&p, "{not json").unwrap(); // gate: allowed
    let s = settings::load(&d);
    assert_eq!(s.theme, "system");
    assert_eq!(s.sidebar_w, 260.0);
    assert!(settings::save(&d, &s).is_err());
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "{not json");
}

#[test]
fn app_data_refuses_protected() {
    assert!(AppData::new(format!("{}/org/x", std::env::var("HOME").unwrap()).into(), &[]).is_err());
    let root = tempfile::tempdir().unwrap();
    assert!(AppData::new(root.path().join("sub"), &[root.path()]).is_err());
    assert!(AppData::new(root.path().to_path_buf(), &[root.path()]).is_err());
    let other = tempfile::tempdir().unwrap();
    assert!(AppData::new(other.path().to_path_buf(), &[root.path()]).is_ok());
}

#[test]
fn write_is_atomic_name_only() {
    let outer = tempfile::tempdir().unwrap();
    let t = outer.path().join("data");
    std::fs::create_dir_all(&t).unwrap(); // gate: allowed
    let d = data(&t);
    for bad in ["../x", "a/b", "..", "", "a\\b", "."] {
        assert!(d.write(bad, "x").is_err(), "{bad:?}");
    }
    assert!(!outer.path().join("x").exists());
    d.write("ok.json", "one").unwrap();
    d.write("ok.json", "two").unwrap();
    assert_eq!(d.read("ok.json").as_deref(), Some("two"));
    let names: Vec<_> = std::fs::read_dir(&t).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from("ok.json")], "no temp file left behind");
}

#[test]
fn measure_px_defaults_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let d = data(dir.path());
    let mut s = en_app::settings::load(&d);
    assert_eq!(s.measure_px, 667.0);
    s.measure_px = 720.0;
    en_app::settings::save(&d, &s).unwrap();
    assert_eq!(en_app::settings::load(&d).measure_px, 720.0);
}

#[test]
fn autosave_defaults_on_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let d = data(dir.path());
    let mut s = en_app::settings::load(&d);
    assert!(s.autosave);
    s.autosave = false;
    en_app::settings::save(&d, &s).unwrap();
    assert!(!en_app::settings::load(&d).autosave);
}

fn load_str(json: &str) -> (tempfile::TempDir, AppData, settings::Settings) {
    let t = tempfile::tempdir().unwrap();
    let d = data(t.path());
    std::fs::write(t.path().join("settings.json"), json).unwrap(); // gate: allowed
    let s = settings::load(&d);
    (t, d, s)
}

#[test]
fn old_scheme_migrates() {
    for (j, want) in [
        (r#"{"scheme":"dark","root":"/x"}"#, "doom-molokai"),
        (r#"{"scheme":"light"}"#, "doom-one-light"),
        (r#"{"scheme":"system"}"#, "system"),
        (r#"{"scheme":"dark","theme":"doom-nord"}"#, "doom-nord"),
    ] {
        let (_t, _d, s) = load_str(j);
        assert_eq!(s.theme, want, "{j}");
    }
}

#[test]
fn unknown_ids_fall_back_and_save() {
    let (t, d, s) = load_str(r#"{"theme":"doom-nope","theme_dark":"x"}"#);
    assert_eq!(theme::resolve(&s, true).id, "doom-molokai");
    settings::save(&d, &s).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(t.path().join("settings.json")).unwrap()).unwrap();
    assert_eq!(raw["theme"], "doom-nope");
}

#[test]
fn resolve_follows_system() {
    let mut s = settings::Settings::default();
    s.theme = "system".into();
    s.theme_dark = "doom-nord".into();
    s.theme_light = "doom-solarized-light".into();
    assert_eq!(theme::resolve(&s, true).id, "doom-nord");
    assert_eq!(theme::resolve(&s, false).id, "doom-solarized-light");
    s.theme = "doom-gruvbox".into();
    assert_eq!(theme::resolve(&s, false).id, "doom-gruvbox");
}

#[test]
fn text_size_is_clamped() {
    assert_eq!(load_str(r#"{"text_size": 99}"#).2.text_size, 28.0);
    assert_eq!(load_str(r#"{"text_size": -1}"#).2.text_size, 12.0);
    assert_eq!(load_str(r#"{}"#).2.text_size, 16.0);
}

#[test]
fn license_is_bundled() {
    assert!(doom::LICENSE.contains("Copyright (c) 2016-2026 Henrik Lissner."));
    assert!(doom::LICENSE.contains("MIT"));
}

#[test]
fn cursor_settings_default_round_trip_and_invalid() {
    use en_editor::{CaretBlink, CaretStyle};
    let dir = tempfile::tempdir().unwrap();
    let d = data(dir.path());
    let mut s = settings::load(&d);
    assert_eq!(s.cursor_style, CaretStyle::Bar);
    assert_eq!(s.cursor_blink, CaretBlink::Off);
    assert!(!s.cursor_smooth);
    s.cursor_style = CaretStyle::Underline;
    s.cursor_blink = CaretBlink::Phase;
    s.cursor_smooth = true;
    settings::save(&d, &s).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&d.read("settings.json").unwrap()).unwrap();
    assert_eq!(raw["cursor_style"], "underline");
    assert_eq!(raw["cursor_blink"], "phase");
    assert_eq!(raw["cursor_smooth"], true);
    let back = settings::load(&d);
    assert_eq!((back.cursor_style, back.cursor_blink, back.cursor_smooth), (CaretStyle::Underline, CaretBlink::Phase, true));
    // An invalid value reads as the default and does not discard the rest of the file.
    let (_t, _d, s) = load_str(r#"{"cursor_style":"zigzag","cursor_blink":7,"text_size":20}"#);
    assert_eq!((s.cursor_style, s.cursor_blink), (CaretStyle::Bar, CaretBlink::Off));
    assert_eq!(s.text_size, 20.0);
}

#[test]
fn tab_fold_round_trips() {
    let t = tempfile::tempdir().unwrap();
    let d = data(t.path());
    let mut s = settings::load(&d);
    s.tab_fold = org_view::TabFold::Org;
    settings::save(&d, &s).unwrap();
    assert_eq!(settings::load(&d).tab_fold, org_view::TabFold::Org);
    let raw: serde_json::Value = serde_json::from_str(&d.read("settings.json").unwrap()).unwrap();
    assert_eq!(raw["tab_fold"], "org");
    std::fs::write(t.path().join("settings.json"), r#"{"tab_fold":"nonsense"}"#).unwrap(); // gate: allowed
    assert_eq!(settings::load(&d).tab_fold, org_view::TabFold::Toggle);
}

#[test]
fn setting_roundtrips_and_unknown_falls_back_to_system() {
    use en_app::motion::MotionSetting;
    let t = tempfile::tempdir().unwrap();
    let d = data(t.path());
    assert_eq!(settings::load(&d).motion_setting(), MotionSetting::System);
    for (id, want) in [("full", MotionSetting::Full), ("reduced", MotionSetting::Reduced), ("off", MotionSetting::Off), ("system", MotionSetting::System)] {
        let mut s = settings::load(&d);
        s.motion = id.to_string();
        settings::save(&d, &s).unwrap();
        let text = std::fs::read_to_string(t.path().join("settings.json")).unwrap();
        assert!(text.contains(&format!("\"motion\": \"{id}\"")), "{text}");
        assert_eq!(settings::load(&d).motion_setting(), want);
    }
    std::fs::write(t.path().join("settings.json"), r#"{"motion":"wobbly","sidebar_w":300.0}"#).unwrap(); // gate: allowed
    let mut s = settings::load(&d);
    assert_eq!(s.motion_setting(), MotionSetting::System);
    s.sidebar_w = 310.0;
    settings::save(&d, &s).unwrap();
    let text = std::fs::read_to_string(t.path().join("settings.json")).unwrap();
    assert!(text.contains("\"motion\": \"wobbly\""), "unknown text kept: {text}");
}
