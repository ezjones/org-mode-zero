use en_app::minibuffer::MbRow;
use en_app::outline_move::write_log;
use en_app::properties;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;

const A: &str = "preamble line\n* First\nbody line\n* Second :work:\n:PROPERTIES:\n:OWNER: Alice\n:STATUS: open\n:END:\n";
const B: &str = "#+FILETAGS: :shared:\n* Other :urgent:home:\n";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build_with(cx: &mut TestAppContext, a: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), a.as_bytes());
    put(&root.path().join("b.org"), B.as_bytes());
    put(&data.path().join("settings.json"), br#"{"autosave":false,"default_fold":"showall"}"#);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, root, _data: data };
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Emacs, cx));
    fx.open(cx, "a.org");
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, f: &str) {
        let ws = self.ws.clone();
        let p = self.root.path().join(f);
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&p, window, cx))).unwrap();
        cx.run_until_parked();
        self.focus_editor(cx);
    }

    fn focus_editor(&self, cx: &mut TestAppContext) {
        let ed = self.ed(cx);
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }

    fn text(&self, cx: &TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }

    fn set_point(&self, cx: &mut TestAppContext, p: usize) {
        self.ed(cx).update(cx, |e, cx| e.set_point(p, cx));
        cx.run_until_parked();
    }

    fn cmd(&self, cx: &mut TestAppContext, id: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }

    fn type_(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.win, text);
        cx.run_until_parked();
    }

    fn clear_mb_input(&self, cx: &mut TestAppContext) {
        let len = self.input(cx).chars().count();
        for _ in 0..len {
            self.keys(cx, "backspace");
        }
    }

    fn mb_open(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.minibuffer().is_some())
    }

    fn prompt(&self, cx: &TestAppContext) -> String {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.prompt_line())
    }

    fn input(&self, cx: &TestAppContext) -> String {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, cx| m.input_text(cx))
    }

    fn cands(&self, cx: &TestAppContext) -> Vec<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| {
            m.drawn_rows()
                .into_iter()
                .filter_map(|r| match r {
                    MbRow::Cand { text, .. } => Some(text),
                    MbRow::Header(_) => None,
                })
                .collect()
        })
    }

    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }

    fn disk(&self, f: &str) -> String {
        std::fs::read_to_string(self.root.path().join(f)).unwrap()
    }
}

#[gpui_kit::test]
fn set_tags_add_replace_clear_undo_and_index(cx: &mut TestAppContext) {
    let fx = build_with(cx, A);
    let before_writes = write_log().len();

    // Point on body line under "* First" still targets "* First".
    fx.set_point(cx, A.find("body line").unwrap());
    fx.keys(cx, "ctrl-c ctrl-q");
    assert!(fx.mb_open(cx));
    assert!(fx.prompt(cx).ends_with("Tags: "));
    assert_eq!(fx.input(cx), "");
    // Completion candidates include tags from both the folder index and current document.
    let cands = fx.cands(cx);
    assert!(cands.iter().any(|c| c == "urgent"), "folder tag urgent offered: {cands:?}");
    assert!(cands.iter().any(|c| c == "home"), "folder tag home offered: {cands:?}");
    assert!(cands.iter().any(|c| c == "shared"), "filetag shared offered: {cands:?}");
    assert!(cands.iter().any(|c| c == "work"), "doc tag work offered: {cands:?}");

    // Add tags :work:urgent:
    fx.type_(cx, "work:urgent");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Tags set: :work:urgent:"));
    assert!(fx.text(cx).contains("* First :work:urgent:\n"), "{}", fx.text(cx));

    // Index reflects the new tags without writing to disk.
    let indexed_tags = fx.ws.read_with(cx, |w, _| {
        w.index_for_test()
            .and_then(|ix| ix.files.get(Path::new("a.org")))
            .map(|f| f.headings[0].tags.clone())
            .unwrap_or_default()
    });
    assert_eq!(indexed_tags, vec!["work", "urgent"]);
    assert_eq!(fx.disk("a.org"), A, "no disk write before save");
    assert_eq!(write_log().len(), before_writes);

    // Single-step undo restores original text.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), A);

    // Replace existing tags on "* Second :work:" (pre-filled with ":work:").
    fx.set_point(cx, A.find("* Second").unwrap());
    fx.cmd(cx, "org::set_tags");
    assert!(fx.mb_open(cx));
    assert_eq!(fx.input(cx), ":work:");
    fx.clear_mb_input(cx);
    fx.type_(cx, "alpha:beta");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Tags set: :alpha:beta:"));
    assert!(fx.text(cx).contains("* Second :alpha:beta:\n"), "{}", fx.text(cx));

    // Clear tags on "* Second :alpha:beta:".
    fx.cmd(cx, "org::set_tags");
    assert_eq!(fx.input(cx), ":alpha:beta:");
    fx.clear_mb_input(cx);
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Tags cleared"));
    assert!(fx.text(cx).contains("* Second\n"), "{}", fx.text(cx));

    // Undo restores ":alpha:beta:" in one step.
    fx.cmd(cx, "editor::undo");
    assert!(fx.text(cx).contains("* Second :alpha:beta:\n"), "{}", fx.text(cx));
}

#[gpui_kit::test]
fn set_tags_refuses_invalid_readonly_lossy_and_preamble(cx: &mut TestAppContext) {
    let fx = build_with(cx, A);

    // Preamble (before first heading) refuses without opening minibuffer.
    fx.set_point(cx, 0);
    fx.cmd(cx, "org::set_tags");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Not on a heading"));
    assert_eq!(fx.text(cx), A);

    // Invalid tag input keeps minibuffer open, echoes error, does not mutate buffer.
    fx.set_point(cx, A.find("* First").unwrap());
    fx.cmd(cx, "org::set_tags");
    assert!(fx.mb_open(cx));
    fx.type_(cx, "bad!tag");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx), "invalid tag keeps prompt open");
    assert_eq!(fx.echo(cx).as_deref(), Some("Invalid tag"));
    assert_eq!(fx.text(cx), A);
    fx.keys(cx, "ctrl-g");
    assert!(!fx.mb_open(cx));

    // Read-only buffer refuses cleanly.
    fx.ed(cx).update(cx, |e, cx| e.set_read_only(true, cx));
    cx.run_until_parked();
    fx.cmd(cx, "org::set_tags");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Buffer is read-only"));
    assert_eq!(fx.text(cx), A);

    // Non-UTF-8 (lossy) file refuses cleanly.
    put(&fx.root.path().join("lossy.org"), b"* Heading\n\xff\xfe\n");
    fx.open(cx, "lossy.org");
    let lossy_before = fx.text(cx);
    fx.set_point(cx, 0);
    fx.cmd(cx, "org::set_tags");
    assert!(!fx.mb_open(cx));
    assert!(fx.echo(cx).unwrap_or_default().contains("read-only"), "{:?}", fx.echo(cx));
    assert_eq!(fx.text(cx), lossy_before);
}

#[gpui_kit::test]
fn set_property_add_update_case_insensitive_invalid_and_undo(cx: &mut TestAppContext) {
    let fx = build_with(cx, A);

    // Add a new property to "* First" (which has no drawer yet) via C-c C-x p.
    fx.set_point(cx, A.find("* First").unwrap());
    fx.keys(cx, "ctrl-c ctrl-x p");
    assert!(fx.mb_open(cx));
    assert!(fx.prompt(cx).ends_with("Property: "));
    // Document keys (OWNER, STATUS) and standard keys (CUSTOM_ID, etc.) are offered.
    let cands = fx.cands(cx);
    assert!(cands.iter().any(|c| c == "OWNER"), "doc key OWNER offered: {cands:?}");
    assert!(cands.iter().any(|c| c == "CUSTOM_ID"), "standard key CUSTOM_ID offered: {cands:?}");

    // Invalid key refuses without closing minibuffer or mutating buffer.
    fx.type_(cx, "BAD:KEY");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx), "invalid property key keeps prompt open");
    assert_eq!(fx.echo(cx).as_deref(), Some("Invalid property name"));
    assert_eq!(fx.text(cx), A);

    // Enter a valid new property name "AUTHOR" and value "Ada".
    fx.clear_mb_input(cx);
    fx.type_(cx, "AUTHOR");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx), "step 2 value prompt opens");
    assert!(fx.prompt(cx).ends_with("AUTHOR value: "));
    assert_eq!(fx.input(cx), "");
    fx.type_(cx, "Ada");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Set AUTHOR"));
    assert!(
        fx.text(cx).contains("* First\n:PROPERTIES:\n:AUTHOR:   Ada\n:END:\nbody line\n"),
        "{}",
        fx.text(cx)
    );

    // Properties panel sees the new property immediately.
    let panel = fx.ed(cx).read_with(cx, |e, cx| properties::panel_info(e.document(cx), e.point()));
    assert!(panel.props.iter().any(|(k, v, _)| k == "AUTHOR" && v == "Ada"), "{:?}", panel.props);

    // Single-step undo removes the created drawer cleanly.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), A);

    // Update existing property case-insensitively on "* Second" (pre-filled with "Alice").
    fx.set_point(cx, A.find("* Second").unwrap());
    fx.cmd(cx, "org::set_property");
    assert!(fx.mb_open(cx));
    fx.type_(cx, "owner");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx), "value prompt opens");
    assert_eq!(fx.input(cx), "Alice", "existing property value is pre-filled");
    fx.clear_mb_input(cx);
    fx.type_(cx, "Bob");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Set OWNER"));
    let updated = fx.text(cx);
    assert!(updated.contains(":OWNER:    Bob\n"), "{updated}");
    assert!(updated.contains(":STATUS: open\n"), "{updated}");
    assert_eq!(updated.matches("OWNER").count(), 1, "updated in place, not duplicated");

    // Undo reverts back to Alice in one step.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), A);
}

#[gpui_kit::test]
fn delete_property_one_last_empty_and_undo(cx: &mut TestAppContext) {
    let fx = build_with(cx, A);

    // Heading with no properties echoes and does not open minibuffer.
    fx.set_point(cx, A.find("* First").unwrap());
    fx.cmd(cx, "org::delete_property");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("No properties on heading"));
    assert_eq!(fx.text(cx), A);

    // Delete one property ("OWNER") on "* Second", leaving "STATUS" intact via C-c C-x d.
    fx.set_point(cx, A.find("* Second").unwrap());
    fx.keys(cx, "ctrl-c ctrl-x d");
    assert!(fx.mb_open(cx));
    assert!(fx.prompt(cx).ends_with("Delete property: "));
    let mut del_cands = fx.cands(cx);
    del_cands.sort();
    assert_eq!(del_cands, vec!["OWNER", "STATUS"]);
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Deleted OWNER"));
    let after_one = fx.text(cx);
    assert!(!after_one.contains("OWNER"), "{after_one}");
    assert!(after_one.contains(":PROPERTIES:\n:STATUS: open\n:END:\n"), "{after_one}");

    // Delete the last property ("STATUS"): removes the empty drawer cleanly.
    fx.cmd(cx, "org::delete_property");
    assert!(fx.mb_open(cx));
    assert_eq!(fx.cands(cx), vec!["STATUS"]);
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.echo(cx).as_deref(), Some("Deleted STATUS"));
    let after_last = fx.text(cx);
    assert!(!after_last.contains(":PROPERTIES:"), "{after_last}");
    assert!(!after_last.contains(":END:"), "{after_last}");

    // Undo restores STATUS + drawer, second undo restores OWNER.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), after_one);
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), A);
}

#[gpui_kit::test]
fn windows_preset_shortcuts_open_tag_and_property_prompts(cx: &mut TestAppContext) {
    let fx = build_with(cx, A);
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
    cx.run_until_parked();
    fx.focus_editor(cx);
    fx.set_point(cx, A.find("* First").unwrap());

    fx.keys(cx, "ctrl-alt-q");
    assert!(fx.mb_open(cx), "Windows ctrl-alt-q opens tags prompt");
    assert!(fx.prompt(cx).ends_with("Tags: "));
    fx.keys(cx, "escape");
    assert!(!fx.mb_open(cx));

    fx.keys(cx, "ctrl-alt-shift-p");
    assert!(fx.mb_open(cx), "Windows ctrl-alt-shift-p opens set-property prompt");
    assert!(fx.prompt(cx).ends_with("Property: "));
    fx.keys(cx, "escape");
    assert!(!fx.mb_open(cx));
}
