use en_app::menu_bar::{AltTap, MenuRow};
use en_app::workspace::{Args, Workspace};
use en_ext::{Menu, Preset};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
}

/// A workspace; with `file`, `a.org` (the given text, SHOW ALL) is open and the editor focused.
fn open(cx: &mut TestAppContext, file: Option<&str>) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), file.unwrap_or("* A\n").as_bytes());
    put(&data.path().join("settings.json"), br#"{"default_fold":"showall"}"#);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    let fx = Fx { win, ws, _root: root, data };
    if file.is_some() {
        cx.update_window(win, |_, window, cx| {
            fx.ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx));
        })
        .unwrap();
        cx.run_until_parked();
        fx.focus_editor(cx);
    } else {
        cx.update_window(win, |_, window, cx| fx.ws.update(cx, |w, cx| w.focus_workspace(window, cx))).unwrap();
        cx.run_until_parked();
    }
    fx
}

impl Fx {
    fn focus_editor(&self, cx: &mut TestAppContext) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn run(&self, cx: &mut TestAppContext, id: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }

    fn rows(&self, cx: &mut TestAppContext, m: Menu) -> Vec<MenuRow> {
        let ws = self.ws.clone();
        cx.update(|cx| ws.read(cx).menu_rows(m, cx))
    }

    fn row(&self, cx: &mut TestAppContext, m: Menu, label: &str) -> MenuRow {
        self.rows(cx, m).into_iter().find(|r| r.label == label).unwrap_or_else(|| panic!("no row {label}"))
    }

    fn opened(&self, cx: &TestAppContext) -> Option<Menu> {
        self.ws.read_with(cx, |w, _| w.opened_menu())
    }

    fn set_preset(&self, cx: &mut TestAppContext, p: Preset) {
        self.ws.update(cx, |w, cx| w.set_preset(p, cx));
        cx.run_until_parked();
    }
}

#[test]
fn alt_tap_state_machine() {
    let mut t = AltTap::default();
    assert!(!t.modifiers(true, false), "press is not a tap yet");
    assert!(t.modifiers(false, false), "a lone Alt released is a tap");

    let mut t = AltTap::default();
    t.modifiers(true, false);
    t.key();
    assert!(!t.modifiers(false, false), "a key between: Alt was a modifier");

    let mut t = AltTap::default();
    t.modifiers(true, true);
    assert!(!t.modifiers(false, false), "Ctrl held too: not a tap");

    let mut t = AltTap::default();
    assert!(!t.modifiers(false, false), "a release with no press is nothing");
}

#[gpui_kit::test]
fn menu_rows_follow_preset(cx: &mut TestAppContext) {
    let fx = open(cx, None);
    let labels: Vec<String> = fx.rows(cx, Menu::File).into_iter().map(|r| r.label).collect();
    let want: Vec<String> = en_ext::menu_items(Menu::File).iter().map(|c| c.menu.as_ref().unwrap().label.to_string()).collect();
    assert_eq!(labels, want);
    assert_eq!(fx.row(cx, Menu::File, "Open File…").key, None);
    assert_eq!(fx.row(cx, Menu::File, "Save").key.as_deref(), Some("M-s"));
    assert_eq!(fx.row(cx, Menu::File, "Settings").key, None);
    assert_eq!(fx.row(cx, Menu::File, "Quit").key.as_deref(), Some("C-x C-c"));
    assert_eq!(fx.row(cx, Menu::File, "Settings").command, "app::settings");
    fx.set_preset(cx, Preset::Windows);
    assert_eq!(fx.row(cx, Menu::File, "Settings").key.as_deref(), Some("Ctrl+,"));
    assert_eq!(fx.row(cx, Menu::File, "Open File…").key.as_deref(), Some("Ctrl+O"));
}

#[gpui_kit::test]
fn toggle_sidebar_hides_and_saves(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("sidebar").is_some());
    assert!(fx.ws.read_with(&vcx, |w, _| w.sidebar_visible()));
    fx.ws.update_in(&mut vcx, |w, window, cx| w.run_command("app::toggle_sidebar", window, cx)).unwrap();
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("sidebar").is_none(), "sidebar not drawn");
    assert!(!fx.ws.read_with(&vcx, |w, _| w.sidebar_visible()));
    let saved = |d: &Path| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(d.join("settings.json")).unwrap()).unwrap() };
    assert_eq!(saved(fx.data.path())["sidebar_visible"], false);
    fx.ws.update_in(&mut vcx, |w, window, cx| w.run_command("app::toggle_sidebar", window, cx)).unwrap();
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("sidebar").is_some());
    assert_eq!(saved(fx.data.path())["sidebar_visible"], true);
}

#[gpui_kit::test]
fn menu_state_flags(cx: &mut TestAppContext) {
    let fx = open(cx, None);
    assert!(!fx.row(cx, Menu::File, "Close Tab").enabled, "no tab open");
    assert!(!fx.row(cx, Menu::Go, "Back").enabled);
    assert!(!fx.row(cx, Menu::Edit, "Undo").enabled, "needs a tab");
    assert!(fx.row(cx, Menu::File, "Quit").enabled);
    let md = fx.ws.read_with(cx, |w, _| w.show_markup());
    assert_eq!(fx.row(cx, Menu::View, "Show Markup").checked, md);
    assert!(fx.row(cx, Menu::View, "Sidebar").checked);
    assert!(!fx.row(cx, Menu::View, "Zen").checked);
    fx.run(cx, "app::toggle_markup");
    assert_eq!(fx.row(cx, Menu::View, "Show Markup").checked, !md);
    fx.run(cx, "app::toggle_sidebar");
    assert!(!fx.row(cx, Menu::View, "Sidebar").checked);
    fx.run(cx, "app::toggle_properties");
    assert!(fx.row(cx, Menu::View, "Properties Panel").checked);

    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    assert!(fx.row(cx, Menu::File, "Close Tab").enabled, "a tab is open");
}

#[gpui_kit::test]
fn f10_opens_file_menu(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    assert_eq!(fx.opened(cx), None);
    fx.keys(cx, "f10");
    assert_eq!(fx.opened(cx), Some(Menu::File));
    fx.keys(cx, "escape");
    assert_eq!(fx.opened(cx), None);
}

#[gpui_kit::test]
fn alt_letter_only_in_windows(cx: &mut TestAppContext) {
    let doc: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let text = format!("#+STARTUP: showall\n{doc}");
    let fx = open(cx, Some(&text));
    fx.set_preset(cx, Preset::Windows);
    fx.focus_editor(cx);
    fx.keys(cx, "alt-v");
    assert_eq!(fx.opened(cx), Some(Menu::View));
    fx.keys(cx, "escape");
    assert_eq!(fx.opened(cx), None);

    fx.set_preset(cx, Preset::Emacs);
    fx.focus_editor(cx);
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    let end = text.len() - 1;
    ed.update(cx, |e, cx| e.set_point(end, cx));
    cx.run_until_parked();
    fx.keys(cx, "alt-v");
    assert_eq!(fx.opened(cx), None);
    assert!(ed.read_with(cx, |e, _| e.point()) < end, "alt-v scrolls up in Emacs");
}

/// Clicks the centre of the element with debug id `sel`.
fn click(vcx: &mut VisualTestContext, sel: &str) {
    let sel: &'static str = Box::leak(sel.to_string().into_boxed_str());
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), Default::default());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn menu_click_runs_command(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_some(), "the bar is drawn");
    let md = fx.ws.read_with(&vcx, |w, _| w.show_markup());
    click(&mut vcx, "menu-View");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.opened_menu()), Some(Menu::View));
    click(&mut vcx, "menu-item-Show Markup");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.show_markup()), !md, "Show Markup flipped");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.opened_menu()), None, "the menu closed");

    click(&mut vcx, "menu-View");
    // The Theme submenu is the last row of the View popup.
    let pop = vcx.debug_bounds("menu-popup").expect("popup drawn");
    vcx.simulate_click(gpui_kit::point(pop.center().x, pop.bottom() - gpui_kit::px(16.)), Default::default());
    vcx.run_until_parked();
    click(&mut vcx, "menu-item-Doom Nord");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.theme_id()), "doom-nord");
}

#[gpui_kit::test]
fn edit_items_enabled_with_a_tab(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    for l in ["Undo", "Redo", "Cut", "Copy", "Paste", "Select All", "Find", "Find in Files"] {
        assert!(fx.row(cx, Menu::Edit, l).enabled, "{l}");
    }
    assert!(fx.row(cx, Menu::File, "Save").enabled);
    assert_eq!(fx.row(cx, Menu::Edit, "Cut").command, "editor::cut");
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let text = fx.ws.read_with(&vcx, |w, cx| w.editor().unwrap().read(cx).document(cx).text.to_string());
    click(&mut vcx, "menu-Edit");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.opened_menu()), Some(Menu::Edit));
    click(&mut vcx, "menu-item-Cut");
    assert_eq!(fx.ws.read_with(&vcx, |w, cx| w.editor().unwrap().read(cx).document(cx).text.to_string()), text);
}

#[gpui_kit::test]
fn f10_in_zen_shows_the_bar(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    fx.run(cx, "app::toggle_zen");
    vcx.run_until_parked();
    assert!(fx.ws.read_with(&vcx, |w, _| w.zen()));
    assert!(vcx.debug_bounds("menu-bar").is_none(), "zen hides the bar");
    fx.keys(cx, "f10");
    assert_eq!(fx.opened(cx), Some(Menu::File));
    assert!(vcx.debug_bounds("menu-bar").is_some(), "the strip is drawn");
    fx.keys(cx, "escape");
    assert_eq!(fx.opened(cx), None);
    assert!(vcx.debug_bounds("menu-bar").is_none(), "strip gone");
    assert!(fx.ws.read_with(&vcx, |w, _| w.zen()), "still in zen");
}

#[gpui_kit::test]
fn one_top_bar_holds_menus_and_title(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let top = vcx.debug_bounds("top-bar").expect("the one top bar is drawn");
    let title = vcx.debug_bounds("window-title").expect("the title sits in the bar");
    assert!(title.top() >= top.top() && title.bottom() <= top.bottom(), "title inside the bar");
    for label in ["File", "Edit", "View", "Go", "Help"] {
        let sel: &'static str = Box::leak(format!("menu-{label}").into_boxed_str());
        let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
        assert!(b.left() >= top.left() && b.right() <= top.right(), "{sel} inside the bar horizontally");
        assert!(b.top() >= top.top() && b.bottom() <= top.bottom(), "{sel} inside the bar vertically");
        assert!(b.right() <= title.left() || b.left() >= title.right(), "{sel} does not overlap the title");
    }
    let file = vcx.debug_bounds("menu-File").unwrap();
    assert!(file.left() < title.left(), "menus sit left of the title");
    // No second row: the sidebar starts right under the one bar.
    let side = vcx.debug_bounds("sidebar").expect("sidebar drawn");
    assert!(side.top() >= top.bottom() && side.top() - top.bottom() <= gpui_kit::px(2.), "nothing between the bar and the content");
}

#[gpui_kit::test]
fn popup_opens_below_its_title_in_the_bar(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    click(&mut vcx, "menu-View");
    let top = vcx.debug_bounds("top-bar").expect("bar");
    let btn = vcx.debug_bounds("menu-View").expect("button");
    let pop = vcx.debug_bounds("menu-popup").expect("popup");
    assert!(pop.top() >= btn.bottom(), "popup is below its title: {:?} {:?}", pop, btn);
    assert!(pop.top() >= top.bottom() - gpui_kit::px(1.), "popup hangs below the bar");
    assert!((pop.left() - btn.left()).abs() < gpui_kit::px(16.), "popup under its own title");
}

#[gpui_kit::test]
fn zen_has_no_top_bar_but_f10_strip(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    fx.run(cx, "app::toggle_zen");
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("top-bar").is_none(), "zen has no bar");
    fx.keys(cx, "f10");
    assert!(vcx.debug_bounds("top-bar").is_none(), "the strip is not the top bar");
    assert!(vcx.debug_bounds("menu-File").is_some(), "menus overlay in zen");
}

fn saved(fx: &Fx) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(fx.data.path().join("settings.json")).unwrap()).unwrap()
}

#[test]
fn menu_bar_mode_is_in_the_registry() {
    let c = en_ext::command("app::toggle_menu_bar").expect("command in the table");
    assert_eq!(c.name, "menu-bar-mode");
    assert!(c.in_mx);
}

#[gpui_kit::test]
fn toggle_menu_bar_hides_titles_keeps_title_bar_and_saves(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_some(), "shown by default");
    fx.run(cx, "app::toggle_menu_bar");
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_none(), "menu titles hidden");
    assert!(vcx.debug_bounds("top-bar").is_some(), "the title bar stays");
    assert!(vcx.debug_bounds("window-title").is_some(), "with its title");
    assert_eq!(saved(&fx)["show_menu_bar"], false);
    fx.run(cx, "app::toggle_menu_bar");
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_some(), "shown again");
    assert_eq!(saved(&fx)["show_menu_bar"], true);
}

#[gpui_kit::test]
fn show_menu_bar_is_a_setting_and_persists(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    assert!(en_app::settings_page::field("show_menu_bar").is_some(), "on the Settings page");
    fx.ws.update_in(&mut vcx, |w, window, cx| w.set_setting("show_menu_bar", "false", window, cx)).unwrap();
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_none());
    assert_eq!(saved(&fx)["show_menu_bar"], false);
    // A fresh workspace over the same data folder starts hidden.
    let root2 = tempfile::tempdir().unwrap();
    let args = Args { root: Some(root2.path().to_path_buf()), data_dir: Some(fx.data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win2, _ws2) = vcx
        .update(|_, cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let mut v2 = VisualTestContext::from_window(win2, cx);
    v2.run_until_parked();
    assert!(v2.debug_bounds("menu-bar").is_none(), "persisted hidden");
    assert!(v2.debug_bounds("top-bar").is_some());
}

#[gpui_kit::test]
fn f10_while_hidden_shows_bar_until_closed(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    fx.run(cx, "app::toggle_menu_bar");
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_none());
    fx.keys(cx, "f10");
    assert_eq!(fx.opened(cx), Some(Menu::File));
    assert!(vcx.debug_bounds("menu-bar").is_some(), "shown while the menu is open");
    assert!(vcx.debug_bounds("menu-popup").is_some());
    fx.keys(cx, "escape");
    assert_eq!(fx.opened(cx), None);
    assert!(vcx.debug_bounds("menu-bar").is_none(), "hidden again on close");
    assert_eq!(saved(&fx)["show_menu_bar"], false, "setting untouched");
}

#[gpui_kit::test]
fn alt_letter_while_hidden_opens_menu_in_windows(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    fx.set_preset(cx, Preset::Windows);
    fx.focus_editor(cx);
    fx.run(cx, "app::toggle_menu_bar");
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("menu-bar").is_none());
    fx.keys(cx, "alt-v");
    assert_eq!(fx.opened(cx), Some(Menu::View));
    assert!(vcx.debug_bounds("menu-bar").is_some());
    fx.keys(cx, "escape");
    assert!(vcx.debug_bounds("menu-bar").is_none(), "hidden again");
}

#[gpui_kit::test]
fn lone_alt_while_hidden_opens_menu_in_windows(cx: &mut TestAppContext) {
    let fx = open(cx, Some("* A\n"));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    fx.set_preset(cx, Preset::Windows);
    fx.run(cx, "app::toggle_menu_bar");
    vcx.run_until_parked();
    let alt = gpui_kit::Modifiers { alt: true, ..Default::default() };
    vcx.simulate_modifiers_change(alt);
    vcx.simulate_modifiers_change(gpui_kit::Modifiers::default());
    vcx.run_until_parked();
    assert_eq!(fx.opened(cx), Some(Menu::File));
    assert!(vcx.debug_bounds("menu-bar").is_some());
}

#[gpui_kit::test]
fn menus_show_keys(cx: &mut TestAppContext) {
    let fx = open(cx, None);
    let c = fx.row(cx, Menu::File, "Capture\u{2026}");
    assert_eq!((c.command, c.key.as_deref(), c.enabled), ("app::capture", Some("C-c c"), true));
    let labels: Vec<String> = fx.rows(cx, Menu::File).into_iter().map(|r| r.label).collect();
    let i = labels.iter().position(|l| l == "Open Folder\u{2026}").unwrap();
    assert_eq!(labels[i + 1], "Capture\u{2026}");
    assert_eq!(fx.row(cx, Menu::Go, "Agenda").key.as_deref(), Some("C-c a"));
    assert_eq!(fx.row(cx, Menu::Go, "All TODOs").key, None);
    assert_eq!(fx.row(cx, Menu::Go, "All TODOs").command, "app::todo_list");
    fx.set_preset(cx, Preset::Windows);
    assert_eq!(fx.row(cx, Menu::File, "Capture\u{2026}").key.as_deref(), Some("Ctrl+Shift+C"));
    assert_eq!(fx.row(cx, Menu::Go, "Agenda").key.as_deref(), Some("Ctrl+Shift+A"));
    fx.set_preset(cx, Preset::MacOs);
    assert_eq!(fx.row(cx, Menu::Go, "Agenda").key.as_deref(), Some("\u{2303}\u{2318}A"));
}

#[gpui_kit::test]
fn plan7_commands_are_routed(cx: &mut TestAppContext) {
    let fx = open(cx, None);
    for id in ["app::agenda", "app::agenda_week", "app::todo_list", "app::tags_view", "app::capture", "app::capture_select"] {
        fx.run(cx, id);
    }
    for id in en_ext::commands().iter().map(|c| c.id).filter(|i| i.starts_with("agenda::") || i.starts_with("capture::")) {
        cx.update(|cx| {
            cx.build_action(id, None).unwrap_or_else(|e| panic!("{id}: {e}"));
        });
    }
}
