use en_app::archive_clock_ui::ArchiveOutcome;
use en_app::outline_move::{write_log, Via};
use en_app::saving::Pause;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::{ClockTime, Stamp};
use org_store::OnDisk;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

const DOC: &str = "preamble\n* Project\n** DONE Task A\nbody line\n*** Subtask\n** TODO Task B\nother body\n* Standalone\n";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn stamp(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> Stamp {
    ClockTime { year, month, day, hour, minute }.to_stamp()
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
    now: Rc<Cell<Stamp>>,
}

fn build_with(cx: &mut TestAppContext, files: &[(&str, &[u8])]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (name, bytes) in files {
        put(&root.path().join(name), bytes);
    }
    put(&data.path().join("settings.json"), br#"{"autosave":false,"default_fold":"showall"}"#);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let now = Rc::new(Cell::new(stamp(2026, 12, 21, 9, 0)));
    let clock = now.clone();
    ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(move || clock.get()));
        w.set_preset(Preset::Emacs, cx);
    });
    let fx = Fx { win, ws, root, _data: data, now };
    cx.run_until_parked();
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

    fn set_time(&self, year: i32, month: u8, day: u8, hour: u8, minute: u8) {
        self.now.set(stamp(year, month, day, hour, minute));
    }

    fn cmd(&self, cx: &mut TestAppContext, id: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }

    fn archive(&self, cx: &mut TestAppContext) -> ArchiveOutcome {
        let t = self.ws.update(cx, |w, cx| w.org_archive_subtree(cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(t)
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }

    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }

    fn clock_label(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, cx| w.active_clock_label(cx))
    }

    fn disk(&self, f: &str) -> String {
        std::fs::read_to_string(self.root.path().join(f)).unwrap()
    }

    fn exists(&self, f: &str) -> bool {
        self.root.path().join(f).exists()
    }
}

#[gpui_kit::test]
fn archive_to_new_file_relevels_sets_properties_and_single_undo(cx: &mut TestAppContext) {
    let fx = build_with(cx, &[("a.org", DOC.as_bytes())]);
    fx.set_time(2026, 12, 21, 10, 15);
    fx.set_point(cx, DOC.find("body line").unwrap());

    // Trigger via Emacs keybinding C-c C-x C-a.
    fx.keys(cx, "ctrl-c ctrl-x ctrl-a");
    assert_eq!(fx.echo(cx).as_deref(), Some("Archived to a.org_archive"));
    assert!(fx.exists("a.org_archive"));

    let archived = fx.disk("a.org_archive");
    assert!(archived.starts_with("* DONE Task A\n"), "releveled to level 1: {archived}");
    assert!(archived.contains(":ARCHIVE_TIME:"), "{archived}");
    assert!(archived.contains("2026-12-21 Mon 10:15"), "{archived}");
    assert!(archived.contains(":ARCHIVE_FILE:"), "{archived}");
    assert!(archived.contains("a.org"), "{archived}");
    assert!(archived.contains(":ARCHIVE_OLPATH:"), "{archived}");
    assert!(archived.contains("Project"), "{archived}");
    assert!(archived.contains(":ARCHIVE_CATEGORY:"), "{archived}");
    assert!(archived.contains(":ARCHIVE_TODO:"), "{archived}");
    assert!(archived.contains("DONE"), "{archived}");
    assert!(archived.contains("** Subtask\n"), "child releveled to level 2: {archived}");

    // Source buffer removed the subtree cleanly and updated the index.
    let src = fx.text(cx);
    assert!(!src.contains("Task A"), "{src}");
    assert!(!src.contains("Subtask"), "{src}");
    assert!(src.contains("* Project\n** TODO Task B\n"), "{src}");
    let indexed_titles: Vec<String> = fx.ws.read_with(cx, |w, _| {
        w.index_for_test()
            .and_then(|ix| ix.files.get(Path::new("a.org")))
            .map(|f| f.headings.iter().map(|h| h.title.clone()).collect())
            .unwrap_or_default()
    });
    assert!(!indexed_titles.iter().any(|t| t == "Task A"), "{indexed_titles:?}");

    // Single-step undo restores the source buffer cleanly.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), DOC);
}

#[gpui_kit::test]
fn archive_appends_to_existing_file_preserving_crlf_and_content(cx: &mut TestAppContext) {
    let existing_archive = "* Earlier\r\nold notes\r\n";
    let fx = build_with(
        cx,
        &[("a.org", DOC.as_bytes()), ("a.org_archive", existing_archive.as_bytes())],
    );
    fx.set_time(2026, 12, 21, 14, 30);
    fx.set_point(cx, DOC.find("** TODO Task B").unwrap());

    let out = fx.archive(cx);
    assert_eq!(out, ArchiveOutcome::Archived(fx.root.path().join("a.org_archive")));
    assert_eq!(fx.echo(cx).as_deref(), Some("Archived to a.org_archive"));

    let archived = fx.disk("a.org_archive");
    assert!(archived.starts_with(existing_archive), "preserved existing content: {archived:?}");
    assert!(archived.contains("\r\n* TODO Task B\r\n"), "converted to CRLF: {archived:?}");
    assert!(!archived.replace("\r\n", "").contains('\n'), "no stray LF in CRLF archive: {archived:?}");
    assert!(write_log().contains(&(fx.root.path().join("a.org_archive"), Via::Door)));
    assert!(!fx.text(cx).contains("Task B"));
}

#[gpui_kit::test]
fn archive_into_open_archive_tab_saves_via_buffer_first(cx: &mut TestAppContext) {
    let existing_archive = "* Earlier\n";
    let fx = build_with(
        cx,
        &[("a.org", DOC.as_bytes()), ("a.org_archive", existing_archive.as_bytes())],
    );
    // Open the archive file in a tab, then switch back to a.org.
    fx.open(cx, "a.org_archive");
    fx.open(cx, "a.org");
    fx.set_point(cx, DOC.find("* Standalone").unwrap());

    let out = fx.archive(cx);
    assert_eq!(out, ArchiveOutcome::Archived(fx.root.path().join("a.org_archive")));
    assert_eq!(fx.echo(cx).as_deref(), Some("Archived to a.org_archive"));
    assert!(fx.disk("a.org_archive").contains("* Standalone\n"));
    assert!(!fx.text(cx).contains("* Standalone"));
    assert!(write_log().contains(&(fx.root.path().join("a.org_archive"), Via::Buffer)));
}

#[gpui_kit::test]
fn archive_refuses_when_target_or_source_has_emacs_lock(cx: &mut TestAppContext) {
    let fx = build_with(cx, &[("a.org", DOC.as_bytes()), ("a.org_archive", b"* Kept\n")]);
    std::os::unix::fs::symlink("user@host.4242:1700000000", fx.root.path().join(".#a.org_archive")).unwrap(); // gate: allowed
    fx.set_point(cx, DOC.find("** DONE Task A").unwrap());

    let out = fx.archive(cx);
    match out {
        ArchiveOutcome::Refused(m) => assert!(m.contains("Emacs"), "{m}"),
        other => panic!("expected refused, got {other:?}"),
    }
    assert_eq!(fx.text(cx), DOC, "source buffer untouched when target locked");
    assert_eq!(fx.disk("a.org_archive"), "* Kept\n", "locked archive untouched");

    // Remove target lock, add source lock -> also refused before any write.
    std::fs::remove_file(fx.root.path().join(".#a.org_archive")).unwrap(); // gate: allowed
    std::os::unix::fs::symlink("user@host.4242:1700000000", fx.root.path().join(".#a.org")).unwrap(); // gate: allowed
    let out2 = fx.archive(cx);
    match out2 {
        ArchiveOutcome::Refused(m) => assert!(m.contains("Emacs"), "{m}"),
        other => panic!("expected refused, got {other:?}"),
    }
    assert_eq!(fx.text(cx), DOC);
    assert_eq!(fx.disk("a.org_archive"), "* Kept\n");
}

#[gpui_kit::test]
fn archive_refuses_preamble_readonly_lossy_paused_and_narrowed(cx: &mut TestAppContext) {
    let fx = build_with(cx, &[("a.org", DOC.as_bytes())]);

    // Preamble refuses cleanly.
    fx.set_point(cx, 0);
    let out = fx.archive(cx);
    assert!(matches!(out, ArchiveOutcome::Refused(_)), "{out:?}");
    assert_eq!(fx.echo(cx).as_deref(), Some("Not on a heading"));
    assert!(!fx.exists("a.org_archive"));
    assert_eq!(fx.text(cx), DOC);

    // Narrowed out-of-bounds: split pane, narrow the second view to "** DONE Task A", then from
    // the wide first view try to archive "* Project" whose subtree extends outside that range.
    fx.cmd(cx, "pane::split_right");
    let a_path_for_views = fx.root.path().join("a.org");
    let views: Vec<Entity<en_editor::OrgEditor>> = fx.ws.read_with(cx, |w, cx| {
        w.views_of(&a_path_for_views, cx)
            .iter()
            .map(|t| t.read(cx).editor().cloned().expect("editor"))
            .collect()
    });
    assert_eq!(views.len(), 2, "split created a second view");
    let (first_view, second_view) = (views[0].clone(), views[1].clone());
    second_view.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    cx.update_window(fx.win, |_, window, cx| {
        let h = first_view.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    fx.set_point(cx, DOC.find("* Project").unwrap());
    let out = fx.archive(cx);
    assert!(matches!(out, ArchiveOutcome::Refused(_)), "{out:?}");
    assert!(fx.echo(cx).unwrap_or_default().contains("narrowed"), "{:?}", fx.echo(cx));
    assert!(!fx.exists("a.org_archive"));
    assert_eq!(fx.text(cx), DOC);
    fx.cmd(cx, "pane::only");

    // Deleted-on-disk pause refuses cleanly.
    let a_path = fx.root.path().join("a.org");
    fx.ws.update(cx, |w, _| {
        w.file_state_mut(&a_path).unwrap().pause = Some(Pause::Conflict(OnDisk::Missing));
    });
    fx.set_point(cx, DOC.find("** DONE Task A").unwrap());
    let out = fx.archive(cx);
    assert!(matches!(out, ArchiveOutcome::Refused(_)), "{out:?}");
    assert!(!fx.exists("a.org_archive"));
    assert_eq!(fx.text(cx), DOC);
    fx.ws.update(cx, |w, _| {
        w.file_state_mut(&a_path).unwrap().pause = None;
    });

    // Read-only buffer refuses cleanly.
    fx.ed(cx).update(cx, |e, cx| e.set_read_only(true, cx));
    cx.run_until_parked();
    let out = fx.archive(cx);
    assert!(matches!(out, ArchiveOutcome::Refused(_)), "{out:?}");
    assert!(!fx.exists("a.org_archive"));
    assert_eq!(fx.text(cx), DOC);

    // Lossy (non-UTF-8) file refuses cleanly.
    put(&fx.root.path().join("lossy.org"), b"* Heading\n\xff\xfe\n");
    fx.open(cx, "lossy.org");
    let lossy_before = fx.text(cx);
    fx.set_point(cx, 0);
    let out = fx.archive(cx);
    assert!(matches!(out, ArchiveOutcome::Refused(_)), "{out:?}");
    assert!(!fx.exists("lossy.org_archive"));
    assert_eq!(fx.text(cx), lossy_before);
}

#[gpui_kit::test]
fn clocking_in_out_switch_cancel_indicator_and_undo(cx: &mut TestAppContext) {
    let text = "* First\nbody\n* Second\nmore\n* A very long heading title that exceeds thirty two characters easily\n";
    let fx = build_with(cx, &[("a.org", text.as_bytes())]);
    assert_eq!(fx.clock_label(cx), None);

    // Clock out / cancel when no open clock.
    fx.cmd(cx, "org::clock_out");
    assert_eq!(fx.echo(cx).as_deref(), Some("No open clock in this file"));
    fx.cmd(cx, "org::clock_cancel");
    assert_eq!(fx.echo(cx).as_deref(), Some("No open clock in this file"));

    // Clock in on "* First" at 09:00 via Emacs keybinding C-c C-x C-i.
    fx.set_time(2026, 12, 21, 9, 0);
    fx.set_point(cx, text.find("body").unwrap());
    fx.keys(cx, "ctrl-c ctrl-x ctrl-i");
    assert_eq!(fx.echo(cx).as_deref(), Some("Clocked in: First"));
    assert_eq!(fx.clock_label(cx).as_deref(), Some("Clock: First (since 09:00)"));
    assert!(
        fx.text(cx).contains("* First\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 09:00]\n:END:\nbody\n"),
        "{}",
        fx.text(cx)
    );

    // Clocking in again on the same heading is a no-op.
    let after_first_in = fx.text(cx);
    fx.cmd(cx, "org::clock_in");
    assert_eq!(fx.echo(cx).as_deref(), Some("Already clocked in on this heading"));
    assert_eq!(fx.text(cx), after_first_in);

    // Clock out at 10:35 via C-c C-x C-o.
    fx.set_time(2026, 12, 21, 10, 35);
    fx.keys(cx, "ctrl-c ctrl-x ctrl-o");
    assert_eq!(fx.echo(cx).as_deref(), Some("Clocked out (1:35)"));
    assert_eq!(fx.clock_label(cx), None);
    assert!(
        fx.text(cx).contains("CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 10:35] =>  1:35\n"),
        "{}",
        fx.text(cx)
    );

    // Clock in on "* First" at 11:00, then switch to "* Second" at 11:45 in one undo step.
    fx.set_time(2026, 12, 21, 11, 0);
    fx.set_point(cx, fx.text(cx).find("* First").unwrap());
    fx.cmd(cx, "org::clock_in");
    let before_switch = fx.text(cx);
    assert_eq!(fx.clock_label(cx).as_deref(), Some("Clock: First (since 11:00)"));

    fx.set_time(2026, 12, 21, 11, 45);
    fx.set_point(cx, before_switch.find("* Second").unwrap());
    fx.cmd(cx, "org::clock_in");
    assert_eq!(fx.echo(cx).as_deref(), Some("Clocked in: Second"));
    assert_eq!(fx.clock_label(cx).as_deref(), Some("Clock: Second (since 11:45)"));
    let after_switch = fx.text(cx);
    assert!(
        after_switch.contains("CLOCK: [2026-12-21 Mon 11:00]--[2026-12-21 Mon 11:45] =>  0:45\n"),
        "first clock auto-closed: {after_switch}"
    );
    assert!(
        after_switch.contains("* Second\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 11:45]\n:END:\n"),
        "second clock opened: {after_switch}"
    );

    // Single undo reverts BOTH the auto-close of First and the open on Second.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), before_switch);
    assert_eq!(fx.clock_label(cx).as_deref(), Some("Clock: First (since 11:00)"));

    // Redo back to Second open, then cancel via C-c C-x C-q (removes empty :LOGBOOK: on Second).
    fx.cmd(cx, "editor::redo");
    assert_eq!(fx.text(cx), after_switch);
    fx.keys(cx, "ctrl-c ctrl-x ctrl-q");
    assert_eq!(fx.echo(cx).as_deref(), Some("Clock cancelled"));
    assert_eq!(fx.clock_label(cx), None);
    let after_cancel = fx.text(cx);
    assert!(after_cancel.contains("* Second\nmore\n"), "empty :LOGBOOK: removed: {after_cancel}");

    // Single undo restores the cancelled clock on Second.
    fx.cmd(cx, "editor::undo");
    assert_eq!(fx.text(cx), after_switch);
    assert_eq!(fx.clock_label(cx).as_deref(), Some("Clock: Second (since 11:45)"));
    fx.cmd(cx, "org::clock_cancel");

    // Long heading title is cleanly truncated in active_clock_label.
    let cur = fx.text(cx);
    fx.set_point(cx, cur.find("* A very long heading").unwrap());
    fx.set_time(2026, 12, 21, 12, 5);
    fx.cmd(cx, "org::clock_in");
    let label = fx.clock_label(cx).expect("clock label");
    assert!(label.starts_with("Clock: "), "{label}");
    assert!(label.contains('\u{2026}'), "truncated with ellipsis: {label}");
    assert!(label.ends_with(" (since 12:05)"), "{label}");

    // Read-only buffer refuses clock commands.
    let frozen = fx.text(cx);
    fx.ed(cx).update(cx, |e, cx| e.set_read_only(true, cx));
    cx.run_until_parked();
    fx.cmd(cx, "org::clock_out");
    assert_eq!(fx.echo(cx).as_deref(), Some("Buffer is read-only"));
    assert_eq!(fx.text(cx), frozen);
    fx.cmd(cx, "org::clock_cancel");
    assert_eq!(fx.echo(cx).as_deref(), Some("Buffer is read-only"));
    assert_eq!(fx.text(cx), frozen);
    fx.cmd(cx, "org::clock_in");
    assert_eq!(fx.echo(cx).as_deref(), Some("Buffer is read-only"));
    assert_eq!(fx.text(cx), frozen);
}

#[gpui_kit::test]
fn windows_preset_clock_and_archive_shortcuts(cx: &mut TestAppContext) {
    let text = "* Alpha\n* Beta\n";
    let fx = build_with(cx, &[("a.org", text.as_bytes())]);
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
    cx.run_until_parked();
    fx.focus_editor(cx);
    fx.set_point(cx, 0);

    fx.set_time(2026, 12, 21, 8, 15);
    fx.keys(cx, "ctrl-alt-shift-i");
    assert_eq!(fx.echo(cx).as_deref(), Some("Clocked in: Alpha"));
    assert_eq!(fx.clock_label(cx).as_deref(), Some("Clock: Alpha (since 08:15)"));

    fx.set_time(2026, 12, 21, 8, 45);
    fx.keys(cx, "ctrl-alt-shift-o");
    assert_eq!(fx.echo(cx).as_deref(), Some("Clocked out (0:30)"));
    assert_eq!(fx.clock_label(cx), None);

    fx.keys(cx, "ctrl-alt-shift-a");
    assert_eq!(fx.echo(cx).as_deref(), Some("Archived to a.org_archive"));
    assert!(fx.exists("a.org_archive"));
    assert_eq!(fx.text(cx), "* Beta\n");
}
