use en_ext::{
    bindings, check_keys, command, command_by_name, commands, conflicts, default_bindings, format_keys, hints, key_label,
    menu_items, meta_command, prefix_clashes, shadowed, Binding, Menu, Preset, When,
};

fn row(keys: &'static str, command: &'static str, context: &'static str) -> Binding {
    Binding { keys, command, context }
}

#[test]
fn conflicts_detects_duplicates() {
    let b = [row("tab", "a::x", "OrgEditor"), row("tab", "a::y", "OrgEditor"), row("tab", "a::z", "Workspace")];
    assert_eq!(conflicts(&b), vec![("a::x", "a::y")]);
}

#[test]
fn every_binding_names_a_command() {
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(!b.is_empty(), "{p:?} has rows");
        for b in b {
            assert!(
                b.command == "zed::NoAction" || command(b.command).is_some(),
                "{} has no command",
                b.command
            );
            assert!(
                [
                    "Workspace",
                    "OrgEditor",
                    "SidebarFilter > Input",
                    "Minibuffer > Input",
                    "SearchOverlay > Input",
                    "FindBar > Input",
                    "TodoSelect",
                    "SettingsPage",
                    "Agenda",
                    "CapturePanel",
                    "ExportPreview",
                    "QuickCapture > Input",
                ]
                    .contains(&b.context),
                "context {}",
                b.context
            );
        }
    }
    assert_eq!(default_bindings(), bindings(Preset::Emacs));
}

#[test]
fn preset_ids_round_trip() {
    for p in Preset::ALL {
        assert_eq!(Preset::from_id(p.id()), Some(p));
        assert_eq!(p.tag(), format!("preset_{}", p.id()));
    }
    assert_eq!(Preset::from_id("nope"), None);
    assert_eq!(Preset::default(), Preset::Emacs);
    assert_eq!(Preset::MacOs.label(), "macOS");
}

#[test]
fn no_conflicts_in_any_preset() {
    for p in Preset::ALL {
        assert!(conflicts(&bindings(p)).is_empty(), "{p:?}");
    }
}

#[test]
fn no_shadowing_in_any_preset() {
    for p in Preset::ALL {
        assert!(shadowed(&bindings(p)).is_empty(), "{p:?}: {:?}", shadowed(&bindings(p)));
    }
    let b = [row("ctrl-p", "editor::up", "OrgEditor"), row("ctrl-p", "search::files", "Workspace")];
    assert_eq!(shadowed(&b), [("ctrl-p", "editor::up", "search::files")]);
}

#[test]
fn no_prefix_clash_in_any_preset() {
    for p in Preset::ALL {
        assert!(prefix_clashes(&bindings(p)).is_empty(), "{p:?}: {:?}", prefix_clashes(&bindings(p)));
    }
    let ws = [row("escape", "app::x", "Workspace"), row("escape x", "app::y", "Workspace")];
    assert_eq!(prefix_clashes(&ws), [("escape", "escape x")]);
    let same_ctx_other = [row("escape", "app::x", "OrgEditor"), row("escape x", "app::y", "Minibuffer > Input")];
    assert!(prefix_clashes(&same_ctx_other).is_empty());
    let org = [row("escape", "app::x", "OrgEditor"), row("escape x", "app::y", "OrgEditor")];
    assert_eq!(prefix_clashes(&org), [("escape", "escape x")]);
}

#[test]
fn every_binding_parses() {
    for p in Preset::ALL {
        for b in bindings(p) {
            assert_eq!(check_keys(b.keys), Ok(()), "{p:?} {}", b.keys);
        }
    }
    assert!(check_keys("ctrl-").is_err());
    assert!(check_keys("hyper-x").is_err());
    assert!(check_keys("ctrl-x  f").is_err());
}

#[test]
fn names_are_unique_and_kebab() {
    let mut seen = std::collections::BTreeSet::new();
    for c in commands() {
        assert!(!c.name.is_empty() && c.name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{}", c.name);
        assert!(seen.insert(c.name), "duplicate name {}", c.name);
        assert!(!c.description.is_empty(), "{} has a description", c.id);
    }
    assert_eq!(command_by_name("narrow-to-subtree").map(|c| c.id), Some("editor::narrow_subtree"));
    assert_eq!(command_by_name("app-leave-zen").map(|c| (c.id, c.in_mx)), Some(("app::leave_zen", false)));
}

#[test]
fn format_keys_per_preset() {
    let e = |k| format_keys(Preset::Emacs, k);
    assert_eq!(e("ctrl-x ctrl-f"), "C-x C-f");
    assert_eq!(e("alt-x"), "M-x");
    assert_eq!(e("ctrl-\\"), "C-\\");
    assert_eq!(e("alt-<"), "M-<");
    assert_eq!(e("f11"), "<f11>");
    assert_eq!(e("alt-left"), "M-<left>");
    assert_eq!(e("pageup"), "<prior>");
    let w = |k| format_keys(Preset::Windows, k);
    assert_eq!(w("ctrl-shift-p"), "Ctrl+Shift+P");
    assert_eq!(w("ctrl-x n s"), "Ctrl+X N S");
    assert_eq!(w("alt-left"), "Alt+Left");
    assert_eq!(w("ctrl-,"), "Ctrl+,");
    let m = |k| format_keys(Preset::MacOs, k);
    assert_eq!(m("cmd-shift-p"), "⇧⌘P");
    assert_eq!(m("ctrl-cmd-f"), "⌃⌘F");
    assert_eq!(m("cmd-,"), "⌘,");
}

#[test]
fn key_label_uses_first_row() {
    assert_eq!(key_label(Preset::Emacs, "mb::execute_command").as_deref(), Some("M-x"));
    assert_eq!(key_label(Preset::Windows, "mb::execute_command").as_deref(), Some("Ctrl+Shift+P"));
    assert_eq!(key_label(Preset::Emacs, "editor::up").as_deref(), Some("<up>"));
    assert_eq!(key_label(Preset::Windows, "mb::find_file"), None);
    assert_eq!(key_label(Preset::Emacs, "app::undo"), None);
    assert_eq!(command("app::undo"), None);
}

#[test]
fn meta_command_is_emacs_only() {
    assert_eq!(meta_command(Preset::Emacs, "x"), Some("mb::execute_command"));
    assert_eq!(meta_command(Preset::Emacs, "r"), Some("search::headings"));
    assert_eq!(meta_command(Preset::Windows, "x"), None);
}

#[test]
fn windows_drops_emacs_motions() {
    let only = [("ctrl-f", "editor::find"), ("ctrl-a", "editor::select_all"), ("ctrl-v", "editor::paste")];
    let gone = ["ctrl-p", "ctrl-n", "ctrl-b", "ctrl-e", "alt-v", "alt-<", "alt->"];
    for p in [Preset::Windows, Preset::MacOs] {
        for b in bindings(p).into_iter().filter(|b| b.context == "OrgEditor") {
            assert!(!gone.contains(&b.keys), "{p:?} {}", b.keys);
            if let Some((_, cmd)) = only.iter().find(|(k, _)| *k == b.keys) {
                assert_eq!(b.command, *cmd, "{p:?} {}", b.keys);
            }
        }
    }
}

#[test]
fn menus_follow_the_design() {
    let labels = |m| menu_items(m).iter().map(|c| c.menu.as_ref().unwrap().label).collect::<Vec<_>>();
    assert_eq!(labels(Menu::File), ["Open File…", "Open Folder…", "Capture…", "New from Template…", "Save", "Reload File", "Refresh Folder", "Close Tab", "Move File…", "Reader / Export Preview…", "Export as Markdown…", "Export as HTML…", "Export as PDF…", "Export as Word…", "Export as EPUB…", "Settings", "Reduce Motion", "Quit"]);
    assert_eq!(
        labels(Menu::Edit),
        [
            "Undo", "Redo", "Cut", "Copy", "Paste", "Select All", "Find", "Find in Files", "New Heading", "Move Subtree Up",
            "Move Subtree Down", "Promote Subtree", "Demote Subtree", "Refile…", "Tick / Realign", "Insert Timestamp…",
            "Schedule…", "Deadline…", "Set Tags…", "Set Property…", "Delete Property…", "Archive Subtree",
            "Clock In", "Clock Out"
        ]
    );
    let edit = menu_items(Menu::Edit);
    assert!(edit.iter().take(7).all(|c| c.enabled == When::HasTab));
    assert_eq!(edit[7].enabled, When::Always);
    let sep = |m, l: &str| menu_items(m).iter().find(|c| c.menu.as_ref().unwrap().label == l).unwrap().menu.as_ref().unwrap().separator_before;
    for (m, l) in [(Menu::File, "Save"), (Menu::File, "Settings"), (Menu::File, "Quit"), (Menu::Edit, "Cut"), (Menu::Edit, "Find")] {
        assert!(sep(m, l), "separator before {l}");
    }
    for (m, l) in [(Menu::File, "Close Tab"), (Menu::Edit, "Find in Files"), (Menu::Edit, "Redo"), (Menu::Edit, "Copy")] {
        assert!(!sep(m, l), "no separator before {l}");
    }
    assert_eq!(labels(Menu::View), ["Sidebar", "Recenter", "Properties Panel", "Writing Stats", "Show Markup", "Zen", "Split Below", "Split Right", "Close Pane", "Only This Pane", "Next Pane", "Outline Pane", "Agenda Pane"]);
    assert_eq!(labels(Menu::Go), ["Back", "Forward", "Follow Link", "Go to Heading", "Agenda", "All TODOs", "Go to File", "Switch Tab", "Execute Command"]);
    assert_eq!(labels(Menu::Help), ["Keyboard Shortcuts", "Sample Documents", "About"]);
}

#[test]
fn emacs_keeps_plan2_keys() {
    // Main's plan 2 rows, minus `ctrl-x ctrl-f` -> app::open_file (now mb::find_file); clear_filter moved context.
    let plan2 = [
        row("tab", "editor::cycle_local", "OrgEditor"),
        row("shift-tab", "editor::cycle_global", "OrgEditor"),
        row("ctrl-x n s", "editor::narrow_subtree", "OrgEditor"),
        row("ctrl-x n w", "editor::widen", "OrgEditor"),
        row("up", "editor::up", "OrgEditor"),
        row("ctrl-p", "editor::up", "OrgEditor"),
        row("down", "editor::down", "OrgEditor"),
        row("ctrl-n", "editor::down", "OrgEditor"),
        row("left", "editor::left", "OrgEditor"),
        row("ctrl-b", "editor::left", "OrgEditor"),
        row("right", "editor::right", "OrgEditor"),
        row("ctrl-f", "editor::right", "OrgEditor"),
        row("home", "editor::line_start", "OrgEditor"),
        row("ctrl-a", "editor::line_start", "OrgEditor"),
        row("end", "editor::line_end", "OrgEditor"),
        row("ctrl-e", "editor::line_end", "OrgEditor"),
        row("pageup", "editor::page_up", "OrgEditor"),
        row("alt-v", "editor::page_up", "OrgEditor"),
        row("pagedown", "editor::page_down", "OrgEditor"),
        row("ctrl-v", "editor::page_down", "OrgEditor"),
        row("ctrl-home", "editor::doc_start", "OrgEditor"),
        row("alt-<", "editor::doc_start", "OrgEditor"),
        row("ctrl-end", "editor::doc_end", "OrgEditor"),
        row("alt->", "editor::doc_end", "OrgEditor"),
        row("ctrl-c p", "app::toggle_properties", "Workspace"),
        row("ctrl-c m", "app::toggle_markup", "Workspace"),
        row("ctrl-tab", "app::next_tab", "Workspace"),
        row("ctrl-shift-tab", "app::prev_tab", "Workspace"),
        row("alt-[", "app::back", "Workspace"),
        row("alt-]", "app::forward", "Workspace"),
        row("f11", "app::toggle_zen", "Workspace"),
        row("escape", "app::leave_zen", "Workspace"),
        row("ctrl-shift-o", "app::open_folder", "Workspace"),
        row("escape", "app::clear_filter", "SidebarFilter > Input"),
    ];
    let now = bindings(Preset::Emacs);
    for r in &plan2 {
        assert!(now.contains(r), "missing {r:?}");
    }
    assert!(!now.contains(&row("ctrl-x ctrl-f", "app::open_file", "Workspace")));
}

#[test]
fn prefix_clashes_ignores_no_action_rows() {
    let b = [row("ctrl-x", "zed::NoAction", "Minibuffer > Input"), row("ctrl-x b", "app::x", "Minibuffer > Input")];
    assert!(prefix_clashes(&b).is_empty());
    let real = [row("ctrl-x", "app::y", "Minibuffer > Input"), row("ctrl-x b", "app::x", "Minibuffer > Input")];
    assert_eq!(prefix_clashes(&real), [("ctrl-x", "ctrl-x b")]);
}

#[test]
fn alt_s_is_save() {
    assert_eq!(meta_command(Preset::Emacs, "s"), Some("app::save"));
}

#[test]
fn edit_menu_labels_per_preset() {
    let ids = ["editor::undo", "editor::cut", "editor::copy", "editor::paste", "editor::select_all", "app::save"];
    let want: [(Preset, [&str; 6]); 3] = [
        (Preset::Emacs, ["C-/", "C-w", "M-w", "C-y", "C-x h", "M-s"]),
        (Preset::Windows, ["Ctrl+Z", "Ctrl+X", "Ctrl+C", "Ctrl+V", "Ctrl+A", "Ctrl+S"]),
        (Preset::MacOs, ["\u{2318}Z", "\u{2318}X", "\u{2318}C", "\u{2318}V", "\u{2318}A", "\u{2318}S"]),
    ];
    for (p, labels) in want {
        for (id, l) in ids.iter().zip(labels) {
            assert_eq!(key_label(p, id).as_deref(), Some(l), "{p:?} {id}");
        }
    }
}

#[test]
fn recenter_is_registered() {
    let c = command("editor::recenter").expect("editor::recenter");
    assert_eq!(c.name, "recenter");
    assert!(c.in_mx);
    assert_eq!(c.description, "Scroll so the caret's line is centred, then at the top, then at the bottom");
    assert_eq!(command_by_name("recenter").map(|c| c.id), Some("editor::recenter"));
    let view = menu_items(Menu::View);
    let at = |id: &str| view.iter().position(|c| c.id == id).unwrap_or(usize::MAX);
    assert_eq!(view[at("editor::recenter")].menu.as_ref().unwrap().label, "Recenter");
    assert_eq!(at("editor::recenter"), at("app::toggle_sidebar") + 1);
    for p in Preset::ALL {
        let rows: Vec<_> = bindings(p).into_iter().filter(|b| b.command == "editor::recenter").collect();
        assert_eq!(rows.len(), 1, "{p:?}");
        assert_eq!((rows[0].keys, rows[0].context), ("ctrl-l", "OrgEditor"), "{p:?}");
    }
}

#[test]
fn windows_has_no_ctrl_x_or_ctrl_c_prefix() {
    let b = bindings(Preset::Windows);
    assert!(b.iter().all(|b| !b.keys.starts_with("ctrl-x ") && !b.keys.starts_with("ctrl-c ")));
    assert!(b.contains(&row("ctrl-x", "editor::cut", "OrgEditor")));
    assert!(b.contains(&row("ctrl-c", "editor::copy", "OrgEditor")));
}

#[test]
fn narrow_keys_per_preset() {
    assert_eq!(key_label(Preset::Windows, "editor::narrow_subtree").as_deref(), Some("Ctrl+Shift+N"));
    assert_eq!(key_label(Preset::Windows, "editor::widen").as_deref(), Some("Ctrl+Shift+W"));
    assert_eq!(key_label(Preset::Emacs, "editor::narrow_subtree").as_deref(), Some("C-x n s"));
    assert_eq!(key_label(Preset::MacOs, "editor::narrow_subtree").as_deref(), Some("\u{2303}X N S"));
}

#[test]
fn emacs_edit_keys() {
    let b = bindings(Preset::Emacs);
    assert!(b.contains(&row("ctrl-w", "editor::cut", "OrgEditor")));
    assert!(b.contains(&row("ctrl-o", "editor::open_line", "OrgEditor")));
    assert!(b.contains(&row("ctrl-x k", "app::close_tab", "Workspace")));
    assert!(!b.iter().any(|b| b.command == "app::close_tab" && b.keys == "ctrl-w"));
    assert_eq!(meta_command(Preset::Emacs, "w"), Some("editor::copy"));
    assert_eq!(meta_command(Preset::Emacs, "y"), Some("editor::yank_pop"));
}

#[test]
fn find_moved_from_consult_line() {
    assert!(bindings(Preset::Windows).contains(&row("ctrl-f", "editor::find", "OrgEditor")));
    assert_eq!(key_label(Preset::Windows, "mb::consult_line"), None);
    assert_eq!(key_label(Preset::MacOs, "mb::consult_line"), None);
    assert_eq!(key_label(Preset::Emacs, "mb::consult_line").as_deref(), Some("M-g l"));
}

#[test]
fn question_mark_keys_parse() {
    assert_eq!(check_keys("ctrl-?"), Ok(()));
    assert_eq!(check_keys("ctrl-shift-/"), Ok(()));
}

#[test]
fn find_and_todo_rows() {
    let rows = |p, ctx: &str| bindings(p).into_iter().filter(|b| b.context == ctx).map(|b| (b.keys, b.command)).collect::<Vec<_>>();
    assert!(rows(Preset::Emacs, "FindBar > Input").contains(&("escape", "find::accept")));
    assert!(rows(Preset::Windows, "FindBar > Input").contains(&("shift-f3", "find::prev")));
    assert!(rows(Preset::MacOs, "FindBar > Input").contains(&("cmd-shift-g", "find::prev")));
    assert!(rows(Preset::Emacs, "FindBar > Input").contains(&("ctrl-g", "find::cancel")));
    for p in Preset::ALL {
        let t = rows(p, "TodoSelect");
        assert!(t.contains(&("space", "todo::clear")) && t.contains(&("escape", "todo::cancel")) && t.contains(&("ctrl-g", "todo::cancel")));
    }
    for id in ["editor::shift_left", "editor::shift_right", "editor::shift_control_left", "editor::shift_control_right"] {
        assert!(command(id).unwrap().in_mx, "{id}");
    }
    assert!(!command("editor::select_left").unwrap().in_mx);
    assert!(command("app::save_anyway").unwrap().in_mx);
}

fn keys_of(p: Preset, id: &str, ctx: &str) -> Vec<&'static str> {
    bindings(p).into_iter().filter(|b| b.command == id && b.context == ctx).map(|b| b.keys).collect()
}

#[test]
#[allow(clippy::type_complexity)]
fn outline_keys_per_preset() {
    // (id, name, emacs, windows, macos, context)
    let table: [(&str, &str, &[&str], &[&str], &[&str]); 11] = [
        ("editor::promote", "org-do-promote", &["alt-left"], &[], &[]),
        ("editor::demote", "org-do-demote", &["alt-right"], &[], &[]),
        ("editor::promote_subtree", "org-promote-subtree", &["alt-shift-left"], &["alt-shift-left"], &["ctrl-cmd-left"]),
        ("editor::demote_subtree", "org-demote-subtree", &["alt-shift-right"], &["alt-shift-right"], &["ctrl-cmd-right"]),
        ("editor::move_subtree_up", "org-move-subtree-up", &["alt-up", "alt-k"], &["alt-shift-up"], &["ctrl-cmd-up"]),
        ("editor::move_subtree_down", "org-move-subtree-down", &["alt-down", "alt-j"], &["alt-shift-down"], &["ctrl-cmd-down"]),
        ("editor::insert_heading", "org-insert-item-or-heading", &["ctrl-enter"], &["ctrl-enter"], &["cmd-enter"]),
        ("editor::insert_heading_always", "org-insert-heading-respect-content", &["ctrl-c enter"], &[], &[]),
        (
            "editor::insert_todo_heading",
            "org-insert-todo-heading-respect-content",
            &["ctrl-shift-enter", "alt-shift-enter"],
            &["ctrl-shift-enter"],
            &["cmd-shift-enter"],
        ),
        ("editor::refile", "org-refile", &["ctrl-c ctrl-w"], &["ctrl-shift-r"], &["ctrl-c ctrl-w"]),
        ("editor::follow_link", "org-open-at-point", &["ctrl-c ctrl-o"], &["f12"], &["ctrl-c ctrl-o"]),
    ];
    for (id, name, e, w, m) in table {
        let c = command(id).unwrap_or_else(|| panic!("{id} is registered"));
        assert_eq!(c.name, name);
        assert!(c.in_mx, "{id} is in M-x");
        for (p, want) in [(Preset::Emacs, e), (Preset::Windows, w), (Preset::MacOs, m)] {
            assert_eq!(keys_of(p, id, "OrgEditor"), want, "{p:?} {id}");
        }
    }
    let up = command("editor::move_subtree_up").unwrap();
    assert_eq!(up.menu.as_ref().map(|m| (m.menu, m.order, m.label)), Some((Menu::Edit, 72, "Move Subtree Up")));
    assert_eq!(command("editor::follow_link").unwrap().menu.as_ref().map(|m| (m.menu, m.order)), Some((Menu::Go, 25)));
    for id in ["app::move_file", "app::links_to_moved"] {
        assert!(command(id).unwrap().in_mx);
        for p in Preset::ALL {
            assert!(bindings(p).iter().all(|b| b.command != id), "{id} has no keys");
        }
    }
    assert_eq!(command("app::move_file").unwrap().name, "move-file");
    assert_eq!(command("app::move_file").unwrap().enabled, When::HasTab);
    assert_eq!(command("app::move_file").unwrap().menu.as_ref().map(|m| (m.menu, m.order, m.label)), Some((Menu::File, 35, "Move File…")));
    assert_eq!(command("app::links_to_moved").unwrap().name, "list-links-to-moved-file");
    assert_eq!(command("app::links_to_moved").unwrap().enabled, When::Always);
}

#[test]
fn emacs_back_forward_moved() {
    assert_eq!(keys_of(Preset::Emacs, "app::back", "Workspace"), ["alt-["]);
    assert_eq!(keys_of(Preset::Emacs, "app::forward", "Workspace"), ["alt-]"]);
    assert!(bindings(Preset::Emacs).iter().all(|b| !(b.context == "Workspace" && (b.keys == "alt-left" || b.keys == "alt-right"))));
    assert_eq!(keys_of(Preset::Windows, "app::back", "Workspace"), ["alt-left"]);
    assert_eq!(keys_of(Preset::Windows, "app::forward", "Workspace"), ["alt-right"]);
}

#[test]
fn alt_enter_still_zen() {
    // No outline command takes alt-enter; zen (#112) and the minibuffer hold it in every preset.
    for p in Preset::ALL {
        let on: Vec<_> = bindings(p).into_iter().filter(|b| b.keys == "alt-enter").map(|b| (b.command, b.context)).collect();
        assert!(on.iter().all(|(c, _)| !c.starts_with("editor::")), "{p:?} {on:?}");
        let want: &[(&str, &str)] = &[("app::toggle_zen", "Workspace"), ("mb::accept_input", "Minibuffer > Input")];
        assert_eq!(on, want, "{p:?}");
    }
}

#[test]
fn all_presets_stay_clean_with_outline_rows() {
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(conflicts(&b).is_empty(), "{p:?} conflicts {:?}", conflicts(&b));
        assert!(shadowed(&b).is_empty(), "{p:?} shadowed {:?}", shadowed(&b));
        assert!(prefix_clashes(&b).is_empty(), "{p:?} prefix {:?}", prefix_clashes(&b));
        for r in &b {
            assert_eq!(check_keys(r.keys), Ok(()), "{p:?} {}", r.keys);
        }
    }
}

#[test]
fn edit_menu_outline_items() {
    let edit = menu_items(Menu::Edit);
    let tail: Vec<_> = edit.iter().skip(8).map(|c| (c.menu.as_ref().unwrap().label, c.menu.as_ref().unwrap().order, c.menu.as_ref().unwrap().separator_before, c.enabled)).collect();
    assert_eq!(
        tail,
        [
            ("New Heading", 70, true, When::HasTab),
            ("Move Subtree Up", 72, false, When::HasTab),
            ("Move Subtree Down", 74, false, When::HasTab),
            ("Promote Subtree", 76, false, When::HasTab),
            ("Demote Subtree", 78, false, When::HasTab),
            ("Refile\u{2026}", 80, false, When::HasTab),
            ("Tick / Realign", 82, true, When::HasTab),
            ("Insert Timestamp\u{2026}", 84, false, When::HasTab),
            ("Schedule\u{2026}", 86, false, When::HasTab),
            ("Deadline\u{2026}", 88, false, When::HasTab),
            ("Set Tags\u{2026}", 90, true, When::HasTab),
            ("Set Property\u{2026}", 92, false, When::HasTab),
            ("Delete Property\u{2026}", 94, false, When::HasTab),
            ("Archive Subtree", 96, true, When::HasTab),
            ("Clock In", 98, true, When::HasTab),
            ("Clock Out", 100, false, When::HasTab),
        ]
    );
    assert_eq!(key_label(Preset::Emacs, "editor::insert_heading").as_deref(), Some("C-RET"));
    assert_eq!(key_label(Preset::Windows, "editor::insert_heading").as_deref(), Some("Ctrl+Enter"));
    assert_eq!(key_label(Preset::Windows, "editor::refile").as_deref(), Some("Ctrl+Shift+R"));
    assert_eq!(key_label(Preset::Emacs, "editor::refile").as_deref(), Some("C-c C-w"));
}

#[test]
fn go_and_file_menus() {
    let go = menu_items(Menu::Go);
    let f = go.iter().find(|c| c.id == "editor::follow_link").unwrap();
    assert_eq!(f.menu.as_ref().map(|m| (m.order, m.label)), Some((25, "Follow Link")));
    let file = menu_items(Menu::File);
    let m = file.iter().find(|c| c.id == "app::move_file").unwrap();
    assert_eq!(m.menu.as_ref().map(|m| (m.order, m.label, m.separator_before)), Some((35, "Move File\u{2026}", false)));
}

#[test]
fn escape_meta_promotes() {
    assert_eq!(meta_command(Preset::Emacs, "left"), Some("editor::promote"));
    assert_eq!(meta_command(Preset::Emacs, "right"), Some("editor::demote"));
    assert_eq!(meta_command(Preset::Emacs, "["), Some("app::back"));
}

#[test]
fn hints_group_and_label() {
    let b = bindings(Preset::Emacs);
    let cands: Vec<(&str, &str)> = b.iter().filter(|x| x.keys.starts_with("ctrl-x ")).map(|x| (x.keys, x.command)).collect();
    let h = hints(Preset::Emacs, 1, &cands);
    let n = h.iter().find(|x| x.key == "n").expect("n entry");
    assert_eq!((n.label.as_str(), n.prefix), ("... +prefix", true));
    let k = h.iter().find(|x| x.key == "k").expect("k entry");
    assert_eq!((k.label.as_str(), k.prefix), ("close-tab", false));
    let keys: Vec<&str> = h.iter().map(|x| x.key.as_str()).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert!(h.iter().all(|x| !x.label.contains("NoAction")));
    // NO_ACTION rows and unknown ids are skipped.
    let skip = hints(Preset::Emacs, 1, &[("ctrl-x z", "zed::NoAction"), ("ctrl-x y", "no::such")]);
    assert!(skip.is_empty());
    // A stroke is shown as the preset writes it.
    let c = hints(Preset::Emacs, 1, &[("ctrl-c ctrl-t", "editor::todo")]);
    assert_eq!(c, vec![en_ext::Hint { key: "C-t".into(), label: "org-todo".into(), prefix: false }]);
}

#[test]
#[allow(clippy::type_complexity)]
fn plan6_keys_per_preset() {
    // (id, name, emacs, windows, macos)
    let table: [(&str, &str, &[&str], &[&str], &[&str]); 14] = [
        ("editor::ctrl_c_ctrl_c", "org-ctrl-c-ctrl-c", &["ctrl-c ctrl-c"], &["ctrl-alt-c"], &["ctrl-c ctrl-c"]),
        ("editor::toggle_checkbox", "org-toggle-checkbox", &["ctrl-c ctrl-x ctrl-b"], &[], &[]),
        ("editor::ctrl_c_minus", "org-ctrl-c-minus", &["ctrl-c -"], &["ctrl-alt--"], &["ctrl-c -"]),
        ("editor::timestamp", "org-timestamp", &["ctrl-c ."], &["ctrl-alt-."], &["ctrl-c ."]),
        ("editor::timestamp_inactive", "org-timestamp-inactive", &["ctrl-c !", "ctrl-c shift-1"], &["ctrl-alt-shift-.", "ctrl-alt->"], &["ctrl-c !", "ctrl-c shift-1"]),
        ("editor::schedule", "org-schedule", &["ctrl-c ctrl-s"], &["ctrl-alt-s"], &["ctrl-c ctrl-s"]),
        ("editor::deadline", "org-deadline", &["ctrl-c ctrl-d"], &["ctrl-alt-d"], &["ctrl-c ctrl-d"]),
        ("editor::remove_schedule", "org-remove-schedule", &[], &[], &[]),
        ("editor::remove_deadline", "org-remove-deadline", &[], &[], &[]),
        ("editor::priority", "org-priority", &["ctrl-c ,"], &["ctrl-alt-p"], &["ctrl-c ,"]),
        ("editor::shift_up", "org-shiftup", &["shift-up"], &["ctrl-alt-up"], &[]),
        ("editor::shift_down", "org-shiftdown", &["shift-down"], &["ctrl-alt-down"], &[]),
        ("editor::table_create", "org-table-create-or-convert-from-region", &["ctrl-c |", "ctrl-c shift-\\"], &["ctrl-alt-t"], &["ctrl-c |", "ctrl-c shift-\\"]),
        ("editor::table_hline_move", "org-table-hline-and-move", &["ctrl-c alt-enter"], &[], &[]),
    ];
    for (id, name, e, w, m) in table {
        let c = command(id).unwrap_or_else(|| panic!("{id} is registered"));
        assert_eq!(c.name, name);
        assert!(c.in_mx, "{id} is in M-x");
        for (p, want) in [(Preset::Emacs, e), (Preset::Windows, w), (Preset::MacOs, m)] {
            assert_eq!(keys_of(p, id, "OrgEditor"), want, "{p:?} {id}");
        }
    }
    let smu = command("editor::shift_meta_up").expect("shift_meta_up");
    assert_eq!(smu.name, "org-shiftmetaup");
    assert_eq!(command("editor::shift_meta_down").expect("shift_meta_down").name, "org-shiftmetadown");
    assert_eq!(keys_of(Preset::Emacs, "editor::shift_meta_up", "OrgEditor"), ["alt-shift-up"]);
    assert_eq!(keys_of(Preset::Emacs, "editor::shift_meta_down", "OrgEditor"), ["alt-shift-down"]);
    for p in [Preset::Windows, Preset::MacOs] {
        assert!(keys_of(p, "editor::shift_meta_up", "OrgEditor").is_empty());
        assert!(keys_of(p, "editor::shift_meta_down", "OrgEditor").is_empty());
    }
    for p in [Preset::Windows, Preset::MacOs] {
        let want: &[&str] = if p == Preset::Windows { &["ctrl-alt-left"] } else { &[] };
        let want_r: &[&str] = if p == Preset::Windows { &["ctrl-alt-right"] } else { &[] };
        let have_l: Vec<_> = keys_of(p, "editor::shift_left", "OrgEditor").into_iter().filter(|k| k.starts_with("ctrl-alt")).collect();
        let have_r: Vec<_> = keys_of(p, "editor::shift_right", "OrgEditor").into_iter().filter(|k| k.starts_with("ctrl-alt")).collect();
        assert_eq!(have_l, want, "{p:?}");
        assert_eq!(have_r, want_r, "{p:?}");
    }
    assert_eq!(keys_of(Preset::Emacs, "editor::shift_left", "OrgEditor"), ["shift-left"]);
}

#[test]
fn no_conflicts_no_shadowing_no_prefix_clash() {
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(b.iter().any(|r| r.command == "editor::timestamp"), "{p:?} has plan 6 rows");
        assert!(conflicts(&b).is_empty(), "{p:?} conflicts {:?}", conflicts(&b));
        assert!(shadowed(&b).is_empty(), "{p:?} shadowed {:?}", shadowed(&b));
        assert!(prefix_clashes(&b).is_empty(), "{p:?} prefix {:?}", prefix_clashes(&b));
        for r in &b {
            assert_eq!(check_keys(r.keys), Ok(()), "{p:?} {}", r.keys);
        }
    }
}

#[test]
fn emacs_shift_up_is_org() {
    assert_eq!(keys_of(Preset::Emacs, "editor::shift_up", "OrgEditor"), ["shift-up"]);
    assert_eq!(keys_of(Preset::Emacs, "editor::shift_down", "OrgEditor"), ["shift-down"]);
    for p in [Preset::Emacs] {
        let b = bindings(p);
        assert!(b.iter().all(|r| !(r.keys == "shift-up" && r.command == "editor::select_up")));
        assert!(b.iter().all(|r| !(r.keys == "shift-down" && r.command == "editor::select_down")));
    }
    // Windows and macOS keep select_up/select_down on the shift-arrows.
    for p in [Preset::Windows, Preset::MacOs] {
        assert_eq!(keys_of(p, "editor::select_up", "OrgEditor"), ["shift-up"]);
        assert_eq!(keys_of(p, "editor::select_down", "OrgEditor"), ["shift-down"]);
    }
}

#[test]
fn emacs_alt_shift_up_is_shift_meta() {
    let b = bindings(Preset::Emacs);
    let on = |k: &str| b.iter().filter(|r| r.keys == k).map(|r| r.command).collect::<Vec<_>>();
    assert_eq!(on("alt-shift-up"), ["editor::shift_meta_up"]);
    assert_eq!(on("alt-shift-down"), ["editor::shift_meta_down"]);
}

#[test]
fn plan5_ctrl_c_enter_unchanged() {
    for p in [Preset::Emacs, Preset::MacOs] {
        let on: Vec<_> = bindings(p).into_iter().filter(|r| r.keys == "ctrl-c enter").map(|r| r.command).collect();
        assert_eq!(on, if p == Preset::Emacs { vec!["editor::insert_heading_always"] } else { vec![] }, "{p:?}");
    }
}

#[test]
fn every_plan6_command_has_name_and_description() {
    let ids = [
        "editor::ctrl_c_ctrl_c", "editor::toggle_checkbox", "editor::ctrl_c_minus", "editor::timestamp", "editor::timestamp_inactive",
        "editor::schedule", "editor::deadline", "editor::remove_schedule", "editor::remove_deadline", "editor::priority",
        "editor::shift_up", "editor::shift_down", "editor::table_create", "editor::shift_meta_up", "editor::shift_meta_down",
        "editor::table_hline_move",
    ];
    for id in ids {
        let c = command(id).unwrap_or_else(|| panic!("{id} is registered"));
        assert!(!c.name.is_empty() && !c.description.is_empty(), "{id}");
        assert!(c.in_mx, "{id}");
        assert_eq!(command_by_name(c.name).map(|x| x.id), Some(id));
    }
}

#[test]
fn plan6_menu_labels() {
    for (id, order, label) in [
        ("editor::ctrl_c_ctrl_c", 82, "Tick / Realign"),
        ("editor::timestamp", 84, "Insert Timestamp\u{2026}"),
        ("editor::schedule", 86, "Schedule\u{2026}"),
        ("editor::deadline", 88, "Deadline\u{2026}"),
    ] {
        let m = command(id).unwrap().menu.as_ref().map(|m| (m.menu, m.order, m.label)).unwrap();
        assert_eq!(m, (Menu::Edit, order, label));
    }
    let want = [
        (Preset::Emacs, ["C-c C-c", "C-c .", "C-c C-s", "C-c C-d"]),
        (Preset::Windows, ["Ctrl+Alt+C", "Ctrl+Alt+.", "Ctrl+Alt+S", "Ctrl+Alt+D"]),
        (Preset::MacOs, ["\u{2303}C \u{2303}C", "\u{2303}C .", "\u{2303}C \u{2303}S", "\u{2303}C \u{2303}D"]),
    ];
    for (p, labels) in want {
        for (id, l) in ["editor::ctrl_c_ctrl_c", "editor::timestamp", "editor::schedule", "editor::deadline"].iter().zip(labels) {
            assert_eq!(key_label(p, id).as_deref(), Some(l), "{p:?} {id}");
        }
    }
}

// ---- plan 7, Task 8: agenda and capture ----

#[test]
fn capture_keys_per_preset() {
    #[allow(clippy::type_complexity)]
    let table: [(&str, &str, &[&str], &[&str], &[&str]); 6] = [
        ("app::agenda", "org-agenda", &["ctrl-c a"], &["ctrl-shift-a"], &["ctrl-cmd-a"]),
        ("app::agenda_week", "org-agenda-list", &[], &[], &[]),
        ("app::todo_list", "org-todo-list", &[], &[], &[]),
        ("app::tags_view", "org-tags-view", &[], &[], &[]),
        ("app::capture", "org-capture", &["ctrl-c c"], &["ctrl-shift-c"], &["ctrl-cmd-c"]),
        ("app::capture_select", "org-capture-select", &[], &[], &[]),
    ];
    for (id, name, e, w, m) in table {
        let cmd = command(id).unwrap_or_else(|| panic!("{id} missing"));
        assert_eq!(cmd.name, name);
        assert!(cmd.in_mx, "{id}");
        assert_eq!(keys_of(Preset::Emacs, id, "Workspace"), e, "{id} emacs");
        assert_eq!(keys_of(Preset::Windows, id, "Workspace"), w, "{id} windows");
        assert_eq!(keys_of(Preset::MacOs, id, "Workspace"), m, "{id} macos");
    }
    for id in ["capture::finalize", "capture::refile", "capture::abort"] {
        let cmd = command(id).unwrap_or_else(|| panic!("{id} missing"));
        assert!(cmd.in_mx, "{id}");
        assert_eq!(cmd.enabled, When::CaptureOpen, "{id}");
    }
    assert_eq!(command("capture::finalize").unwrap().name, "org-capture-finalize");
    assert_eq!(command("capture::refile").unwrap().name, "org-capture-refile");
    assert_eq!(command("capture::abort").unwrap().name, "org-capture-kill");
    for p in Preset::ALL {
        for id in ["capture::finalize", "capture::refile"] {
            assert!(bindings(p).iter().all(|b| b.command != id), "{id} has no row of its own");
        }
    }
}

#[test]
fn abort_rows_in_capture_panel_only() {
    assert_eq!(en_ext::CAPTURE_PANEL, "CapturePanel");
    assert_eq!(keys_of(Preset::Emacs, "capture::abort", en_ext::CAPTURE_PANEL), ["ctrl-c ctrl-k"]);
    assert_eq!(keys_of(Preset::Windows, "capture::abort", en_ext::CAPTURE_PANEL), ["escape"]);
    assert_eq!(keys_of(Preset::MacOs, "capture::abort", en_ext::CAPTURE_PANEL), ["escape", "ctrl-c ctrl-k"]);
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(b.iter().filter(|b| b.command == "capture::abort").all(|b| b.context == en_ext::CAPTURE_PANEL));
        assert!(
            b.iter().filter(|b| b.context == "OrgEditor").all(|b| !b.command.starts_with("capture::") && !b.command.starts_with("agenda::")),
            "no plan-7 row in OrgEditor"
        );
        assert!(b.iter().all(|b| b.command != "editor::capture_abort"));
    }
    assert!(command("editor::capture_abort").is_none());
}

#[test]
fn agenda_keys_in_context() {
    assert_eq!(en_ext::AGENDA, "Agenda");
    let single: [(&str, &str, &str); 15] = [
        ("agenda::jump", "enter", "agenda-jump"),
        ("agenda::jump_other", "tab", "agenda-jump-other"),
        ("agenda::todo", "t", "agenda-todo"),
        ("agenda::forward", "f", "agenda-later"),
        ("agenda::back", "b", "agenda-earlier"),
        ("agenda::today", ".", "agenda-goto-today"),
        ("agenda::day", "d", "agenda-day-view"),
        ("agenda::week", "w", "agenda-week-view"),
        ("agenda::month", "m", "agenda-month-view"),
        ("agenda::refresh", "r", "agenda-redo"),
        ("agenda::filter", "/", "agenda-filter"),
        ("agenda::clear_filter", "\\", "agenda-filter-clear"),
        ("agenda::next", "n", "agenda-next-line"),
        ("agenda::previous", "p", "agenda-previous-line"),
        ("agenda::close", "q", "agenda-quit"),
    ];
    for p in Preset::ALL {
        let b = bindings(p);
        for (id, k, name) in single {
            let cmd = command(id).unwrap_or_else(|| panic!("{id} missing"));
            assert_eq!(cmd.name, name);
            assert!(!cmd.in_mx, "{id} is tab-local");
            assert!(b.contains(&row(k, id, en_ext::AGENDA)), "{id} {k} ({})", p.id());
        }
        let ag: Vec<_> = b.iter().filter(|x| x.context == en_ext::AGENDA).collect();
        assert!(ag.iter().all(|x| x.keys != "escape"), "no escape row");
        for x in &ag {
            assert!(!b.iter().any(|y| y.context == "Workspace" && y.keys == x.keys), "{} duplicates a Workspace row", x.keys);
        }
        let arrows = b.contains(&row("down", "agenda::next", en_ext::AGENDA)) && b.contains(&row("up", "agenda::previous", en_ext::AGENDA));
        assert_eq!(arrows, p == Preset::Windows, "arrow moves only in the Windows preset");
    }
}

#[test]
fn plan7_rows_stay_clean() {
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(conflicts(&b).is_empty(), "{:?} {:?}", p, conflicts(&b));
        assert!(shadowed(&b).is_empty(), "{:?} {:?}", p, shadowed(&b));
        assert!(prefix_clashes(&b).is_empty(), "{:?} {:?}", p, prefix_clashes(&b));
        for x in &b {
            check_keys(x.keys).unwrap();
        }
    }
    // C-c a and C-c c are leaves.
    let e = bindings(Preset::Emacs);
    assert!(!e.iter().any(|b| b.keys.starts_with("ctrl-c a ") || b.keys.starts_with("ctrl-c c ")));
    // Plan 6's key stays free of plan-7 rows.
    assert!(bindings(Preset::Windows).iter().filter(|b| b.keys == "ctrl-alt-c").all(|b| b.command == "editor::ctrl_c_ctrl_c"));
}

#[test]
fn menus_show_keys() {
    let file = menu_items(Menu::File);
    let names: Vec<_> = file.iter().map(|c| c.id).collect();
    let of = names.iter().position(|i| *i == "app::open_folder").unwrap();
    assert_eq!(names[of + 1], "app::capture", "Capture follows Open Folder");
    let cap = command("app::capture").unwrap().menu.as_ref().unwrap();
    assert_eq!((cap.menu, cap.order, cap.label, cap.separator_before), (Menu::File, 20, "Capture\u{2026}", true));
    let go: Vec<_> = menu_items(Menu::Go).iter().map(|c| (c.id, c.menu.as_ref().unwrap().order, c.menu.as_ref().unwrap().label)).collect();
    assert!(go.contains(&("app::agenda", 30, "Agenda")));
    assert!(go.contains(&("app::todo_list", 32, "All TODOs")));
    let k = |p, id| key_label(p, id);
    assert_eq!(k(Preset::Emacs, "app::capture").as_deref(), Some("C-c c"));
    assert_eq!(k(Preset::Windows, "app::capture").as_deref(), Some("Ctrl+Shift+C"));
    assert_eq!(k(Preset::Emacs, "app::agenda").as_deref(), Some("C-c a"));
    assert_eq!(k(Preset::Windows, "app::agenda").as_deref(), Some("Ctrl+Shift+A"));
    assert_eq!(k(Preset::Emacs, "app::todo_list"), None);
}

#[test]
fn mx_names() {
    for (name, id) in [
        ("org-agenda", "app::agenda"),
        ("org-agenda-list", "app::agenda_week"),
        ("org-todo-list", "app::todo_list"),
        ("org-tags-view", "app::tags_view"),
        ("org-capture", "app::capture"),
        ("org-capture-select", "app::capture_select"),
        ("org-capture-finalize", "capture::finalize"),
        ("org-capture-refile", "capture::refile"),
        ("org-capture-kill", "capture::abort"),
    ] {
        assert_eq!(command_by_name(name).map(|c| c.id), Some(id), "{name}");
    }
    assert!(commands().iter().all(|c| c.id != "editor::ctrl_c_ctrl_c") || commands().iter().filter(|c| c.id == "editor::ctrl_c_ctrl_c").count() == 1);
}
#[test]
fn icon_colour_command_registered() {
    let c = command("app::icon_and_colour").expect("app::icon_and_colour");
    assert_eq!(c.name, "set-icon-and-colour");
    assert!(c.in_mx);
    assert_eq!(c.description, "Choose an icon and colour for the current file");
    assert_eq!(command_by_name("set-icon-and-colour").map(|c| c.id), Some("app::icon_and_colour"));
    for p in Preset::ALL {
        assert!(bindings(p).into_iter().all(|b| b.command != "app::icon_and_colour"), "{p:?}");
    }
    for p in Preset::ALL {
        assert!(conflicts(&bindings(p)).is_empty(), "{p:?}");
    }
}

#[test]
fn heading_icon_colour_command_registered() {
    let c = command("app::heading_icon_and_colour").expect("app::heading_icon_and_colour");
    assert_eq!(c.name, "set-heading-icon-and-colour");
    assert!(c.in_mx);
    assert_eq!(c.description, "Choose an icon and colour for the heading at point");
    assert_eq!(command_by_name("set-heading-icon-and-colour").map(|c| c.id), Some("app::heading_icon_and_colour"));
    for p in Preset::ALL {
        assert!(bindings(p).into_iter().all(|b| b.command != "app::heading_icon_and_colour"), "{p:?}");
        assert!(key_label(p, "app::heading_icon_and_colour").is_none(), "{p:?}");
        assert!(conflicts(&bindings(p)).is_empty(), "{p:?}");
        assert!(shadowed(&bindings(p)).is_empty(), "{p:?}");
        assert!(prefix_clashes(&bindings(p)).is_empty(), "{p:?}");
    }
}

#[test]
fn pane_keys_per_preset() {
    // Plan 10's key table: (command, [emacs, windows, macos]); no keys = no row.
    let table: [(&str, [&[&str]; 3]); 13] = [
        ("pane::split_below", [&["ctrl-x 2"], &["ctrl-k 2"], &["cmd-k 2"]]),
        ("pane::split_right", [&["ctrl-x 3"], &["ctrl-\\", "ctrl-k 3"], &["cmd-\\", "cmd-k 3"]]),
        ("pane::delete", [&["ctrl-x 0"], &["ctrl-k 0"], &["cmd-k 0"]]),
        ("pane::only", [&["ctrl-x 1"], &["ctrl-k 1"], &["cmd-k 1"]]),
        ("pane::other", [&["ctrl-x o"], &["ctrl-k o"], &["cmd-k o"]]),
        ("pane::find_file_other", [&["ctrl-x 4 f", "ctrl-x 4 ctrl-f"], &["ctrl-k 4 f"], &["cmd-k 4 f"]]),
        ("pane::switch_buffer_other", [&["ctrl-x 4 b"], &["ctrl-k 4 b"], &["cmd-k 4 b"]]),
        ("pane::enlarge", [&["ctrl-x ^", "ctrl-x shift-6"], &["ctrl-k ^", "ctrl-k shift-6"], &["cmd-k ^", "cmd-k shift-6"]]),
        ("pane::enlarge_h", [&["ctrl-x }", "ctrl-x shift-]"], &["ctrl-k }", "ctrl-k shift-]"], &["cmd-k }", "cmd-k shift-]"]]),
        ("pane::shrink_h", [&["ctrl-x {", "ctrl-x shift-["], &["ctrl-k {", "ctrl-k shift-["], &["cmd-k {", "cmd-k shift-["]]),
        ("pane::balance", [&["ctrl-x +", "ctrl-x shift-="], &["ctrl-k +", "ctrl-k shift-="], &["cmd-k +", "cmd-k shift-="]]),
        ("pane::outline", [&[], &[], &[]]),
        ("pane::agenda", [&[], &[], &[]]),
    ];
    for (i, p) in Preset::ALL.into_iter().enumerate() {
        let got: Vec<_> = bindings(p).into_iter().filter(|b| b.command.starts_with("pane::")).collect();
        let want: Vec<_> =
            table.iter().flat_map(|(id, keys)| keys[i].iter().map(move |k| row(k, id, "Workspace"))).collect();
        assert_eq!(got, want, "{p:?}");
        for (id, _) in &table {
            assert!(command(id).is_some(), "{id} is registered");
        }
    }
    let win = bindings(Preset::Windows);
    assert!(win.iter().all(|b| !b.keys.starts_with("ctrl-x ") && !b.keys.starts_with("ctrl-c ")));
    assert!(win.iter().all(|b| b.keys != "ctrl-k"));
    assert!(bindings(Preset::MacOs).iter().all(|b| b.keys != "cmd-k"));
}

#[test]
fn keys_clean_in_every_preset() {
    // (id, [emacs, windows, macos])
    let app: [(&str, [&[&str]; 3]); 9] = [
        ("app::export_preview", [&["ctrl-c ctrl-e"], &["ctrl-shift-e"], &["cmd-shift-e"]]),
        ("app::export_markdown", [&[], &[], &[]]),
        ("app::export_html", [&[], &[], &[]]),
        ("app::export_pdf", [&[], &[], &[]]),
        ("app::export_docx", [&[], &[], &[]]),
        ("app::export_epub", [&[], &[], &[]]),
        ("app::export_pin_template", [&[], &[], &[]]),
        ("app::new_from_template", [&[], &[], &[]]),
        ("app::sample_documents", [&[], &[], &[]]),
    ];
    let same = |k: &'static [&'static str]| [k, k, k];
    let preview: [(&str, [&[&str]; 3]); 14] = [
        ("preview::template_pick", same(&["t"])),
        ("preview::export", same(&["enter"])),
        ("preview::format_next", same(&["f"])),
        ("preview::contents", same(&["c"])),
        ("preview::jump_to_source", same(&["o"])),
        ("preview::zoom_in", [&["+", "=", "ctrl-=", "ctrl-+"], &["+", "=", "ctrl-=", "ctrl-+"], &["+", "=", "cmd-=", "cmd-+"]]),
        ("preview::zoom_out", [&["-", "ctrl--"], &["-", "ctrl--"], &["-", "cmd--"]]),
        ("preview::zoom_width", [&["w", "ctrl-0"], &["w", "ctrl-0"], &["w", "cmd-0"]]),
        ("preview::zoom_page", same(&["p"])),
        ("preview::page_down", same(&["space", "pagedown"])),
        ("preview::page_up", same(&["shift-space", "pageup"])),
        ("preview::first_page", same(&["home"])),
        ("preview::last_page", same(&["end"])),
        ("preview::close", [&["q"], &["escape"], &["escape"]]),
    ];
    for (i, p) in Preset::ALL.into_iter().enumerate() {
        let b = bindings(p);
        assert!(conflicts(&b).is_empty(), "{p:?}: {:?}", conflicts(&b));
        assert!(shadowed(&b).is_empty(), "{p:?}: {:?}", shadowed(&b));
        assert!(prefix_clashes(&b).is_empty(), "{p:?}: {:?}", prefix_clashes(&b));
        for (context, rows) in [("Workspace", &app[..]), ("ExportPreview", &preview[..])] {
            for (id, keys) in rows {
                let c = command(id).unwrap_or_else(|| panic!("{id} registered"));
                assert!(c.in_mx, "{id}");
                let always = matches!(*id, "app::new_from_template" | "app::sample_documents");
                assert_eq!(c.enabled, if always { When::Always } else { When::HasTab }, "{id}");
                let got: Vec<(&str, &str)> = b.iter().filter(|b| b.command == *id).map(|b| (b.keys, b.context)).collect();
                let want: Vec<(&str, &str)> = keys[i].iter().map(|k| (*k, context)).collect();
                assert_eq!(got, want, "{p:?} {id}");
                for k in keys[i] {
                    assert_eq!(check_keys(k), Ok(()), "{k}");
                }
            }
        }
        if p == Preset::Windows {
            for b in b.iter().filter(|b| b.command != "zed::NoAction") {
                assert!(!b.keys.starts_with("ctrl-x ") && !b.keys.starts_with("ctrl-c "), "{} {}", b.keys, b.command);
            }
        }
    }
    assert_eq!(command_by_name("org-export-preview").map(|c| c.id), Some("app::export_preview"));
}

#[test]
fn quick_capture_rows_live_in_en_ext() {
    assert_eq!(en_ext::QUICK_CAPTURE, "QuickCapture > Input");
    for (id, e, w, m) in [
        ("quick::hide", ["escape"], ["escape"], ["escape"]),
        ("quick::expand", ["tab"], ["tab"], ["tab"]),
        ("quick::template", ["alt-t"], ["alt-t"], ["alt-t"]),
    ] {
        assert!(command(id).is_some(), "{id}");
        assert_eq!(keys_of(Preset::Emacs, id, en_ext::QUICK_CAPTURE), e, "{id}");
        assert_eq!(keys_of(Preset::Windows, id, en_ext::QUICK_CAPTURE), w, "{id}");
        assert_eq!(keys_of(Preset::MacOs, id, en_ext::QUICK_CAPTURE), m, "{id}");
    }
}

#[test]
fn reload_and_refresh_folder_commands_registered() {
    let reload = command("file::reload").expect("file::reload");
    assert_eq!(reload.name, "revert-buffer");
    assert!(reload.in_mx);
    assert_eq!(reload.enabled, When::HasTab);
    assert_eq!(reload.menu.as_ref().map(|m| (m.menu, m.label)), Some((Menu::File, "Reload File")));
    assert_eq!(command_by_name("revert-buffer").map(|c| c.id), Some("file::reload"));
    assert_eq!(keys_of(Preset::Emacs, "file::reload", "Workspace"), ["ctrl-c r"]);
    assert_eq!(keys_of(Preset::Windows, "file::reload", "Workspace"), ["ctrl-r"]);
    assert_eq!(keys_of(Preset::MacOs, "file::reload", "Workspace"), ["cmd-r"]);

    let refresh = command("file::refresh_folder").expect("file::refresh_folder");
    assert_eq!(refresh.name, "refresh-folder");
    assert!(refresh.in_mx);
    assert_eq!(refresh.enabled, When::Always);
    assert_eq!(refresh.menu.as_ref().map(|m| (m.menu, m.label)), Some((Menu::File, "Refresh Folder")));
    assert_eq!(command_by_name("refresh-folder").map(|c| c.id), Some("file::refresh_folder"));
    assert_eq!(keys_of(Preset::Emacs, "file::refresh_folder", "Workspace"), ["f5"]);
    assert_eq!(keys_of(Preset::Windows, "file::refresh_folder", "Workspace"), ["f5"]);
    assert_eq!(keys_of(Preset::MacOs, "file::refresh_folder", "Workspace"), ["cmd-shift-r", "f5"]);
}

#[test]
fn tags_and_property_commands_registered() {
    let table = [
        ("org::set_tags", "org-set-tags", "Set tags on heading", "Set Tags\u{2026}", "ctrl-c ctrl-q", "ctrl-alt-q", "ctrl-c ctrl-q"),
        ("org::set_property", "org-set-property", "Set property on heading", "Set Property\u{2026}", "ctrl-c ctrl-x p", "ctrl-alt-shift-p", "ctrl-c ctrl-x p"),
        ("org::delete_property", "org-delete-property", "Delete property on heading", "Delete Property\u{2026}", "ctrl-c ctrl-x d", "ctrl-alt-shift-d", "ctrl-c ctrl-x d"),
    ];
    for (id, name, desc, label, e, w, m) in table {
        let c = command(id).unwrap_or_else(|| panic!("{id} missing"));
        assert_eq!(c.name, name);
        assert_eq!(c.description, desc);
        assert!(c.in_mx);
        assert_eq!(c.enabled, When::HasTab);
        assert_eq!(c.menu.as_ref().map(|x| (x.menu, x.label)), Some((Menu::Edit, label)));
        assert_eq!(command_by_name(name).map(|x| x.id), Some(id));
        assert_eq!(keys_of(Preset::Emacs, id, "OrgEditor"), [e], "{id} emacs");
        assert_eq!(keys_of(Preset::Windows, id, "OrgEditor"), [w], "{id} windows");
        assert_eq!(keys_of(Preset::MacOs, id, "OrgEditor"), [m], "{id} macos");
    }
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(conflicts(&b).is_empty(), "{p:?}: {:?}", conflicts(&b));
        assert!(shadowed(&b).is_empty(), "{p:?}: {:?}", shadowed(&b));
        assert!(prefix_clashes(&b).is_empty(), "{p:?}: {:?}", prefix_clashes(&b));
    }
}

#[test]
fn archive_and_clock_commands_registered() {
    let table = [
        ("org::archive_subtree", "org-archive-subtree", "Archive subtree", Some((Menu::Edit, "Archive Subtree")), "ctrl-c ctrl-x ctrl-a", "ctrl-alt-shift-a", "ctrl-c ctrl-x ctrl-a"),
        ("org::clock_in", "org-clock-in", "Clock in on heading", Some((Menu::Edit, "Clock In")), "ctrl-c ctrl-x ctrl-i", "ctrl-alt-shift-i", "ctrl-c ctrl-x ctrl-i"),
        ("org::clock_out", "org-clock-out", "Clock out", Some((Menu::Edit, "Clock Out")), "ctrl-c ctrl-x ctrl-o", "ctrl-alt-shift-o", "ctrl-c ctrl-x ctrl-o"),
        ("org::clock_cancel", "org-clock-cancel", "Cancel open clock", None, "ctrl-c ctrl-x ctrl-q", "ctrl-alt-shift-q", "ctrl-c ctrl-x ctrl-q"),
    ];
    for (id, name, desc, menu, e, w, m) in table {
        let c = command(id).unwrap_or_else(|| panic!("{id} missing"));
        assert_eq!(c.name, name);
        assert_eq!(c.description, desc);
        assert!(c.in_mx);
        assert_eq!(c.enabled, When::HasTab);
        assert_eq!(c.menu.as_ref().map(|x| (x.menu, x.label)), menu);
        assert_eq!(command_by_name(name).map(|x| x.id), Some(id));
        assert_eq!(keys_of(Preset::Emacs, id, "OrgEditor"), [e], "{id} emacs");
        assert_eq!(keys_of(Preset::Windows, id, "OrgEditor"), [w], "{id} windows");
        assert_eq!(keys_of(Preset::MacOs, id, "OrgEditor"), [m], "{id} macos");
    }
    for p in Preset::ALL {
        let b = bindings(p);
        assert!(conflicts(&b).is_empty(), "{p:?}: {:?}", conflicts(&b));
        assert!(shadowed(&b).is_empty(), "{p:?}: {:?}", shadowed(&b));
        assert!(prefix_clashes(&b).is_empty(), "{p:?}: {:?}", prefix_clashes(&b));
    }
}



