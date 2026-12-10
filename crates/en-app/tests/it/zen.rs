use en_app::workspace::{Args, Workspace};
use en_app::zen::{dim_ranges, exit_fullscreen, fade_label, FADE_ALPHA, HINT_MS, HINT_TEXT};
use gpui_kit::{point, AnyWindowHandle, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::path::Path;
use std::time::Duration;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn open(cx: &mut TestAppContext, text: &str) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("t.org"), text.as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data.path().to_path_buf()),
        files: vec![Path::new("t.org").to_path_buf()],
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    (win, ws, root, data)
}

const CHROME: [&str; 4] = ["sidebar", "tab-bar", "status-line", "properties-panel"];

fn shown(vcx: &mut VisualTestContext, sel: &'static str) -> bool {
    vcx.run_until_parked();
    vcx.debug_bounds(sel).is_some()
}

fn focus(vcx: &mut VisualTestContext, ws: &Entity<Workspace>) {
    ws.update_in(vcx, |w, window, cx| w.focus_workspace(window, cx));
}

fn fullscreen(vcx: &mut VisualTestContext) -> bool {
    vcx.update(|window, _| window.is_fullscreen())
}

fn settle(vcx: &mut VisualTestContext) {
    vcx.executor().advance_clock(Duration::from_millis(HINT_MS + 400));
    vcx.run_until_parked();
}

#[test]
fn exit_fullscreen_only_if_zen_entered_it() {
    assert!(exit_fullscreen(true));
    assert!(!exit_fullscreen(false), "a window the user made full screen stays so");
}

#[test]
fn the_toggle_names_its_state() {
    assert_eq!((fade_label(true), fade_label(false)), ("Fade on", "Fade off"));
}

#[test]
fn constants_match_the_spec() {
    assert_eq!(HINT_MS, 2200);
    assert_eq!(HINT_TEXT, "Zen \u{2014} Esc or F11 to leave");
    assert_eq!(FADE_ALPHA, 0.35);
}

#[test]
fn dim_ranges_are_the_complement_of_the_lit_paragraph() {
    let t = "aa\n\nbb\ncc\n\ndd";
    assert_eq!(dim_ranges(t, 4), vec![0..4, 9..t.len()]);
    assert_eq!(dim_ranges(t, 0), vec![2..t.len()]);
    assert!(dim_ranges("\n\n", 0).is_empty(), "no paragraph, nothing dimmed");
    assert!(dim_ranges("", 0).is_empty());
}

#[test]
fn fade_setting_defaults_off_and_keys_are_bound() {
    assert!(!en_app::settings::Settings::default().fade);
    let b = en_ext::default_bindings();
    assert!(b.iter().any(|b| b.keys == "f11" && b.command == "app::toggle_zen"));
    assert!(b.iter().any(|b| b.keys == "escape" && b.command == "app::leave_zen" && b.context == "Workspace"));
    assert!(en_ext::commands().iter().any(|c| c.id == "app::toggle_zen"));
    assert!(en_ext::conflicts(&b).is_empty());
}

#[gpui_kit::test]
fn zen_hides_chrome_and_escape_restores(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, "* A\nbody\n* B\nmore\n");
    let mut vcx = VisualTestContext::from_window(win, cx);
    ws.update(&mut vcx, |w, cx| w.toggle_properties(cx));
    let ed = ws.read_with(&vcx, |w, _| w.editor().cloned()).expect("editor");
    ed.update(&mut vcx, |e, cx| e.narrow_to_heading(0, cx));
    for sel in CHROME {
        assert!(shown(&mut vcx, sel), "{sel} shown before zen");
    }
    assert!(!fullscreen(&mut vcx));
    focus(&mut vcx, &ws);
    vcx.simulate_keystrokes("f11");
    vcx.run_until_parked();
    assert!(ws.read_with(&vcx, |w, _| w.zen()));
    assert!(fullscreen(&mut vcx), "zen goes full screen");
    for sel in CHROME {
        assert!(!shown(&mut vcx, sel), "{sel} hidden in zen");
    }
    assert!(shown(&mut vcx, "zen-hint"), "the hint shows on entering");
    assert!(shown(&mut vcx, "org-editor"), "the editor stays");
    assert!(shown(&mut vcx, "heading-bullet-0"), "the narrowed top bullet stays in zen");
    assert!(!shown(&mut vcx, "narrow-bar"));
    settle(&mut vcx);
    assert!(!ws.read_with(&vcx, |w, _| w.zen_hint()), "the hint faded after HINT_MS");
    assert!(!shown(&mut vcx, "zen-hint"));
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert!(!ws.read_with(&vcx, |w, _| w.zen()));
    assert!(!fullscreen(&mut vcx), "leaving restores the window");
    for sel in CHROME {
        assert!(shown(&mut vcx, sel), "{sel} back after zen");
    }
}

#[gpui_kit::test]
fn zen_restores_fullscreen_only_if_it_set_it(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, "* A\nbody\n");
    let mut vcx = VisualTestContext::from_window(win, cx);
    vcx.update(|window, _| window.toggle_fullscreen());
    assert!(fullscreen(&mut vcx));
    ws.update_in(&mut vcx, |w, window, cx| w.toggle_zen(window, cx));
    assert!(!ws.read_with(&vcx, |w, _| w.zen_owns_fullscreen()), "the window was already full screen");
    assert!(fullscreen(&mut vcx));
    ws.update_in(&mut vcx, |w, window, cx| w.toggle_zen(window, cx));
    assert!(!ws.read_with(&vcx, |w, _| w.zen()));
    assert!(fullscreen(&mut vcx), "a window the user made full screen stays so");
    // And the other way: zen sets it, leaving unsets it.
    vcx.update(|window, _| window.toggle_fullscreen());
    ws.update_in(&mut vcx, |w, window, cx| w.toggle_zen(window, cx));
    assert!(ws.read_with(&vcx, |w, _| w.zen_owns_fullscreen()));
    ws.update_in(&mut vcx, |w, window, cx| w.toggle_zen(window, cx));
    assert!(!fullscreen(&mut vcx));
    assert!(!ws.read_with(&vcx, |w, _| w.zen_owns_fullscreen()));
}

fn alphas(vcx: &mut VisualTestContext, ed: &Entity<en_editor::OrgEditor>) -> Vec<(String, f32)> {
    vcx.run_until_parked();
    ed.read_with(vcx, |e, _| e.drawn_rows().into_iter().map(|r| (r.text, r.alpha)).collect())
}

#[gpui_kit::test]
fn fade_dims_rows_outside_the_caret_paragraph(cx: &mut TestAppContext) {
    let text = "aa\n\nbb\ncc\n\ndd\n";
    let (win, ws, _r, d) = open(cx, text);
    let mut vcx = VisualTestContext::from_window(win, cx);
    let ed = ws.read_with(&vcx, |w, _| w.editor().cloned()).expect("editor");
    ed.update(&mut vcx, |e, cx| e.set_point(4, cx));
    let alpha_of = |a: &[(String, f32)], t: &str| a.iter().find(|r| r.0 == t).unwrap_or_else(|| panic!("{t} not drawn: {a:?}")).1;
    // Fade on but not in zen: nothing dims.
    ws.update(&mut vcx, |w, cx| w.toggle_fade(cx));
    assert!(ws.read_with(&vcx, |w, _| w.fade()));
    let a = alphas(&mut vcx, &ed);
    assert!(a.iter().all(|r| r.1 == 1.0), "{a:?}");
    // The setting was saved.
    let saved = std::fs::read_to_string(d.path().join("settings.json")).unwrap();
    assert!(saved.contains("\"fade\": true"), "{saved}");
    ws.update_in(&mut vcx, |w, window, cx| w.toggle_zen(window, cx));
    let a = alphas(&mut vcx, &ed);
    assert_eq!((alpha_of(&a, "aa"), alpha_of(&a, "dd")), (FADE_ALPHA, FADE_ALPHA), "{a:?}");
    assert_eq!((alpha_of(&a, "bb"), alpha_of(&a, "cc")), (1.0, 1.0), "{a:?}");
    // The caret moves to another paragraph: the dim follows it.
    ed.update(&mut vcx, |e, cx| e.set_point(0, cx));
    let a = alphas(&mut vcx, &ed);
    assert_eq!((alpha_of(&a, "aa"), alpha_of(&a, "bb"), alpha_of(&a, "dd")), (1.0, FADE_ALPHA, FADE_ALPHA), "{a:?}");
    // Fade off in zen: nothing dims.
    ws.update(&mut vcx, |w, cx| w.toggle_fade(cx));
    let a = alphas(&mut vcx, &ed);
    assert!(a.iter().all(|r| r.1 == 1.0), "{a:?}");
}

#[gpui_kit::test]
fn corner_toggle_names_its_state_and_flips_the_fade(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, "aa\n\nbb\n");
    let mut vcx = VisualTestContext::from_window(win, cx);
    assert!(!shown(&mut vcx, "fade-toggle"), "no toggle outside zen");
    ws.update_in(&mut vcx, |w, window, cx| w.toggle_zen(window, cx));
    assert!(shown(&mut vcx, "fade-toggle"));
    assert_eq!(ws.read_with(&vcx, |w, _| w.fade_toggle_label()), "Fade off");
    let c = vcx.debug_bounds("fade-toggle").unwrap().center();
    vcx.simulate_mouse_down(c, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_up(point(c.x, c.y), MouseButton::Left, Modifiers::none());
    vcx.run_until_parked();
    assert!(ws.read_with(&vcx, |w, _| w.fade()));
    assert_eq!(ws.read_with(&vcx, |w, _| w.fade_toggle_label()), "Fade on");
}

#[test]
fn alt_enter_is_zen_in_every_preset_and_ctrl_i_is_windows_properties() {
    for p in [en_ext::Preset::Emacs, en_ext::Preset::Windows, en_ext::Preset::MacOs] {
        let b = en_ext::bindings(p);
        assert!(
            b.iter().any(|b| b.keys == "alt-enter" && b.command == "app::toggle_zen" && b.context == "Workspace"),
            "{p:?}: alt-enter is zen"
        );
        assert!(b.iter().any(|b| b.command == "app::toggle_zen" && b.keys != "alt-enter"), "{p:?}: the old zen key stays");
        assert!(en_ext::conflicts(&b).is_empty() && en_ext::shadowed(&b).is_empty() && en_ext::prefix_clashes(&b).is_empty());
    }
    let w = en_ext::bindings(en_ext::Preset::Windows);
    assert!(w.iter().any(|b| b.keys == "ctrl-i" && b.command == "app::toggle_properties"));
    assert!(!w.iter().any(|b| b.keys == "alt-enter" && b.command == "app::toggle_properties"));
}

#[gpui_kit::test]
fn alt_enter_toggles_zen_and_fullscreen_in_each_preset(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, "* A\nbody\n");
    let mut vcx = VisualTestContext::from_window(win, cx);
    for p in [en_ext::Preset::Emacs, en_ext::Preset::Windows, en_ext::Preset::MacOs] {
        ws.update(&mut vcx, |w, cx| w.set_preset(p, cx));
        focus(&mut vcx, &ws);
        vcx.simulate_keystrokes("alt-enter");
        vcx.run_until_parked();
        assert!(ws.read_with(&vcx, |w, _| w.zen()), "{p:?}: alt-enter enters zen");
        assert!(fullscreen(&mut vcx), "{p:?}: and full screen");
        vcx.simulate_keystrokes("alt-enter");
        vcx.run_until_parked();
        assert!(!ws.read_with(&vcx, |w, _| w.zen()), "{p:?}: alt-enter leaves zen");
        assert!(!fullscreen(&mut vcx), "{p:?}: and full screen");
    }
}

#[gpui_kit::test]
fn ctrl_i_toggles_properties_in_windows(cx: &mut TestAppContext) {
    let (win, ws, _r, _d) = open(cx, "* A\nbody\n");
    let mut vcx = VisualTestContext::from_window(win, cx);
    ws.update(&mut vcx, |w, cx| w.set_preset(en_ext::Preset::Windows, cx));
    focus(&mut vcx, &ws);
    let before = shown(&mut vcx, "properties-panel");
    vcx.simulate_keystrokes("ctrl-i");
    assert_eq!(shown(&mut vcx, "properties-panel"), !before);
    vcx.simulate_keystrokes("ctrl-i");
    assert_eq!(shown(&mut vcx, "properties-panel"), before);
}
