use en_app::saving::{Pause, Why};
use en_app::workspace::{Args, Workspace};
use en_editor::actions::CycleLocal;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use org_store::OnDisk;
use org_view::RowKind;
use std::path::{Path, PathBuf};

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

fn build(cx: &mut TestAppContext, bytes: &[u8]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), bytes);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    assert!(!args.watch);
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    let fx = Fx { win, ws, root, _data: data };
    cx.run_until_parked();
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx
}

const RELOADED: &str = "Reloaded a.org from disk";

impl Fx {
    fn path(&self) -> PathBuf {
        self.root.path().join("a.org")
    }
    fn ed(&self, cx: &mut TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    fn text(&self, cx: &mut TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn echo(&self, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn pause(&self, cx: &mut TestAppContext) -> Option<Pause> {
        let p = self.path();
        self.ws.read_with(cx, |w, _| w.file_state(&p).and_then(|s| s.pause.clone()))
    }
    fn focus(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.win, cx).deactivate_window();
        cx.run_until_parked();
        cx.update_window(self.win, |_, w, _| w.activate_window()).unwrap();
        cx.run_until_parked();
    }
    fn watcher_event(&self, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.file_changed(Path::new("a.org"), cx));
        cx.run_until_parked();
    }
    fn folded_rows(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ed(cx).read_with(cx, |e, cx| {
            let lines = org_view::classify(e.document(cx));
            e.view()
                .rows()
                .iter()
                .filter(|r| r.kind == RowKind::FoldedHeading)
                .map(|r| {
                    let l = lines.lines[r.line];
                    e.text(cx)[l.start..l.end].to_string()
                })
                .collect()
        })
    }
    fn type_x(&self, cx: &mut TestAppContext) {
        self.ed(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
    }
}

#[gpui_kit::test]
fn clean_tab_reloads_on_focus(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    put(&fx.path(), b"* A\n* New\n");
    fx.focus(cx);
    assert_eq!(fx.text(cx), "* A\n* New\n");
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)));
    assert_eq!(fx.echo(cx).as_deref(), Some(RELOADED));
}

#[gpui_kit::test]
fn reload_keeps_folds_by_path(cx: &mut TestAppContext) {
    let fx = build(cx, b"#+STARTUP: showall\n* A\n** A1\n* B\n** B1\n");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| {
        let at = e.text(cx).find("* B").unwrap();
        e.set_point(at, cx);
    });
    let fh = ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(fx.win, |_, w, cx| fh.dispatch_action(&CycleLocal, w, cx)).unwrap();
    assert_eq!(fx.folded_rows(cx), vec!["* B".to_string()]);
    put(&fx.path(), b"#+STARTUP: showall\n* Z\n* A\n** A1\n* B\n** B1\n");
    fx.focus(cx);
    assert!(fx.text(cx).contains("* Z\n"));
    let folded = fx.folded_rows(cx);
    assert!(folded.contains(&"* B".to_string()), "{folded:?}");
    assert!(!folded.contains(&"* A".to_string()), "{folded:?}");
}

#[gpui_kit::test]
fn reload_keeps_point_in_heading(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n* B\ntext\n");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| {
        let at = e.text(cx).find("* B").unwrap() + 2;
        e.set_point(at, cx);
    });
    put(&fx.path(), b"* Z\n* A\n* B\ntext more\n");
    fx.focus(cx);
    let (p, t) = ed.read_with(cx, |e, cx| (e.point(), e.text(cx).to_string()));
    assert_eq!(p, t.find("* B").unwrap() + 2);
}

#[gpui_kit::test]
fn reload_keeps_narrowing(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n* B\nbody\n");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    assert!(ed.read_with(cx, |e, _| e.view().narrowed().is_some()));
    put(&fx.path(), b"* A\n* B\nbody changed\n");
    fx.focus(cx);
    let (range, t) = ed.read_with(cx, |e, cx| (e.view().narrowed(), e.text(cx).to_string()));
    let range = range.expect("still narrowed");
    assert_eq!(&t[range], "* B\nbody changed\n");
}

#[gpui_kit::test]
fn own_save_echo_ignored(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    let p = fx.path();
    fx.ws.update(cx, |w, cx| w.save_file(&p, Why::Command, cx).detach());
    cx.run_until_parked();
    fx.watcher_event(cx);
    assert_ne!(fx.echo(cx).as_deref(), Some(RELOADED));
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)));
}

#[gpui_kit::test]
fn watcher_event_reloads(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    put(&fx.path(), b"* A\n* From Emacs\n");
    fx.watcher_event(cx);
    assert_eq!(fx.text(cx), "* A\n* From Emacs\n");
    assert_eq!(fx.echo(cx).as_deref(), Some(RELOADED));
}

#[gpui_kit::test]
fn dirty_tab_conflicts_instead_of_reloading(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    put(&fx.path(), b"* external\n");
    fx.focus(cx);
    assert!(fx.text(cx).starts_with('x'));
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
    assert_eq!(std::fs::read(fx.path()).unwrap(), b"* external\n");
}

#[gpui_kit::test]
fn conflict_pause_keeps_its_version(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    put(&fx.path(), b"* first external\n");
    fx.focus(cx);
    let first = match fx.pause(cx) {
        Some(Pause::Conflict(OnDisk::Changed(l))) => l.disk,
        other => panic!("{other:?}"),
    };
    put(&fx.path(), b"* second external version\n");
    fx.watcher_event(cx);
    match fx.pause(cx) {
        Some(Pause::Conflict(OnDisk::Changed(l))) => assert_eq!(l.disk, first),
        other => panic!("{other:?}"),
    }
}

#[gpui_kit::test]
fn deleted_file_is_a_conflict(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Missing)));
    assert_eq!(fx.text(cx), "* A\n");
}

#[gpui_kit::test]
fn deleted_then_back_reloads_clean_tab(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    std::fs::remove_file(fx.path()).unwrap(); // gate: allowed
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Missing)));
    put(&fx.path(), b"* Back again\n");
    fx.watcher_event(cx);
    assert_eq!(fx.pause(cx), None);
    assert_eq!(fx.text(cx), "* Back again\n");
}

#[gpui_kit::test]
fn external_non_utf8_becomes_read_only(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    put(&fx.path(), b"* A\n\xff\xfe bad\n");
    fx.watcher_event(cx);
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.read_only(cx)));
    assert!(fx.ws.read_with(cx, |w, _| w.lossy_bar().is_some()));
}

impl Fx {
    fn run(&self, id: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx).unwrap()))
            .unwrap();
        cx.run_until_parked();
    }
    fn open_todo_agenda(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_agenda(en_app::agenda_view::ViewId::Todo, window, cx));
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn agenda_titles(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| {
            w.agenda_state(cx)
                .map(|s| s.days.into_iter().flat_map(|d| d.rows.into_iter().map(|r| r.title)).collect())
                .unwrap_or_default()
        })
    }
    fn sidebar_labels(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, _| w.sidebar_rows().iter().map(|r| r.label.clone()).collect())
    }
    fn index_headings(&self, rel: &str, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, _| {
            w.index_for_test()
                .and_then(|ix| ix.files.get(Path::new(rel)))
                .map(|f| f.headings.iter().map(|h| h.title.clone()).collect())
                .unwrap_or_default()
        })
    }
    fn corpus_text(&self, rel: &str, cx: &mut TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.corpus().and_then(|c| c.text(Path::new(rel)).map(str::to_string)))
    }
    fn has_index_file(&self, rel: &str, cx: &mut TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.index_for_test().is_some_and(|ix| ix.files.contains_key(Path::new(rel))))
    }
    fn resolve_id(&self, id: &str, cx: &mut TestAppContext) -> Option<PathBuf> {
        self.ws.read_with(cx, |w, _| w.index_for_test().and_then(|ix| ix.resolve_id(id)).map(|loc| loc.rel_path.clone()))
    }
}

#[gpui_kit::test]
fn external_edit_of_closed_file_updates_index_corpus_and_agenda(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    let closed = fx.root.path().join("closed.org");
    put(&closed, b"* TODO Initial task\n:PROPERTIES:\n:ID: closed-id-1\n:END:\n");
    fx.ws.update(cx, |w, cx| w.file_changed(Path::new("closed.org"), cx));
    cx.run_until_parked();
    fx.open_todo_agenda(cx);
    assert!(fx.agenda_titles(cx).contains(&"Initial task".to_string()));
    assert_eq!(fx.resolve_id("closed-id-1", cx), Some(PathBuf::from("closed.org")));

    put(&closed, b"* TODO Synced from phone\n:PROPERTIES:\n:ID: closed-id-2\n:END:\nBody from Orgzly\n");
    fx.ws.update(cx, |w, cx| w.file_changed(Path::new("closed.org"), cx));
    cx.run_until_parked();

    assert_eq!(fx.index_headings("closed.org", cx), vec!["Synced from phone".to_string()]);
    assert_eq!(fx.resolve_id("closed-id-1", cx), None);
    assert_eq!(fx.resolve_id("closed-id-2", cx), Some(PathBuf::from("closed.org")));
    assert!(fx.corpus_text("closed.org", cx).as_deref().is_some_and(|t| t.contains("Body from Orgzly")));
    let agenda = fx.agenda_titles(cx);
    assert!(agenda.contains(&"Synced from phone".to_string()), "{agenda:?}");
    assert!(!agenda.contains(&"Initial task".to_string()), "{agenda:?}");
}

#[gpui_kit::test]
fn external_create_and_delete_updates_index_sidebar_and_corpus(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    let created = fx.root.path().join("phone.org");
    assert!(!fx.has_index_file("phone.org", cx));

    put(&created, b"#+TITLE: Phone Notes\n* TODO Call back\n:PROPERTIES:\n:ID: phone-1\n:END:\n");
    fx.ws.update(cx, |w, cx| w.file_changed(Path::new("phone.org"), cx));
    cx.run_until_parked();

    assert!(fx.has_index_file("phone.org", cx));
    assert_eq!(fx.index_headings("phone.org", cx), vec!["Call back".to_string()]);
    assert_eq!(fx.resolve_id("phone-1", cx), Some(PathBuf::from("phone.org")));
    assert!(fx.corpus_text("phone.org", cx).as_deref().is_some_and(|t| t.contains("Call back")));
    assert!(fx.sidebar_labels(cx).iter().any(|l| l == "Phone Notes"), "{:?}", fx.sidebar_labels(cx));

    std::fs::remove_file(&created).unwrap(); // gate: allowed
    fx.ws.update(cx, |w, cx| w.file_changed(Path::new("phone.org"), cx));
    cx.run_until_parked();

    assert!(!fx.has_index_file("phone.org", cx));
    assert_eq!(fx.resolve_id("phone-1", cx), None);
    assert_eq!(fx.corpus_text("phone.org", cx), None);
    assert!(!fx.sidebar_labels(cx).iter().any(|l| l == "Phone Notes"), "{:?}", fx.sidebar_labels(cx));
}

#[gpui_kit::test]
fn reload_command_reloads_clean_tab_and_preserves_folds(cx: &mut TestAppContext) {
    let fx = build(cx, b"#+STARTUP: showall\n* A\n** A1\n* B\n** B1\n");
    let ed = fx.ed(cx);
    // Unchanged clean tab echoes "Already up to date".
    fx.run("file::reload", cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("Already up to date"));

    // Fold `* B`, then edit externally and invoke `file::reload` (`revert-buffer`).
    ed.update(cx, |e, cx| {
        let at = e.text(cx).find("* B").unwrap();
        e.set_point(at, cx);
    });
    let fh = ed.read_with(cx, |e, _| e.focus_handle().clone());
    cx.update_window(fx.win, |_, w, cx| fh.dispatch_action(&CycleLocal, w, cx)).unwrap();
    assert_eq!(fx.folded_rows(cx), vec!["* B".to_string()]);

    put(&fx.path(), b"#+STARTUP: showall\n* Z\n* A\n** A1\n* B\n** B1\n");
    fx.run("file::reload", cx);

    assert!(fx.text(cx).contains("* Z\n"));
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.can_undo(cx)));
    assert_eq!(fx.echo(cx).as_deref(), Some(RELOADED));
    let folded = fx.folded_rows(cx);
    assert!(folded.contains(&"* B".to_string()), "{folded:?}");
    assert!(!folded.contains(&"* A".to_string()), "{folded:?}");
    assert!(fx.index_headings("a.org", cx).contains(&"Z".to_string()));
}

#[gpui_kit::test]
fn reload_command_protects_dirty_tab(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    // Dirty tab with unchanged disk file: refuses and keeps edits.
    fx.run("file::reload", cx);
    assert!(fx.text(cx).starts_with('x'));
    assert!(fx.echo(cx).as_deref().is_some_and(|e| e.contains("Unsaved changes")), "{:?}", fx.echo(cx));
    assert_eq!(fx.pause(cx), None);

    // Dirty tab with externally modified disk file: raises conflict bar and keeps edits.
    put(&fx.path(), b"* External change\n");
    fx.run("file::reload", cx);
    assert!(fx.text(cx).starts_with('x'));
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
    assert!(fx.echo(cx).as_deref().is_some_and(|e| e.contains("Unsaved changes")), "{:?}", fx.echo(cx));
}

#[gpui_kit::test]
fn refresh_folder_command_syncs_added_edited_and_deleted_files(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    let closed_edit = fx.root.path().join("closed.org");
    let closed_del = fx.root.path().join("gone.org");
    put(&closed_edit, b"* TODO Old closed\n");
    put(&closed_del, b"* TODO To be removed\n");
    // Initial refresh picks up the two setup files.
    fx.run("file::refresh_folder", cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("Refreshed folder (2 added)"));
    // No changes -> "Folder up to date".
    fx.run("file::refresh_folder", cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("Folder up to date"));

    let a_ed = fx.ed(cx);
    fx.open_todo_agenda(cx);
    // Make external changes with NO watcher events:
    // 1. Edit open clean tab `a.org`
    // 2. Edit closed file `closed.org`
    // 3. Create new file `added.org`
    // 4. Delete closed file `gone.org`
    put(&fx.path(), b"* A\n* TODO From open reload\n");
    put(&closed_edit, b"* TODO Updated closed task\n");
    put(&fx.root.path().join("added.org"), b"#+TITLE: Added Note\n* TODO Fresh from phone\n");
    std::fs::remove_file(&closed_del).unwrap(); // gate: allowed

    fx.run("file::refresh_folder", cx);

    assert_eq!(fx.echo(cx).as_deref(), Some("Refreshed folder (2 updated, 1 added, 1 removed)"));
    assert_eq!(a_ed.read_with(cx, |e, cx| e.text(cx).to_string()), "* A\n* TODO From open reload\n");
    assert_eq!(fx.index_headings("closed.org", cx), vec!["Updated closed task".to_string()]);
    assert!(fx.has_index_file("added.org", cx));
    assert!(!fx.has_index_file("gone.org", cx));
    assert!(fx.corpus_text("added.org", cx).as_deref().is_some_and(|t| t.contains("Fresh from phone")));
    assert_eq!(fx.corpus_text("gone.org", cx), None);
    let labels = fx.sidebar_labels(cx);
    assert!(labels.iter().any(|l| l == "Added Note"), "{labels:?}");
    assert!(!labels.iter().any(|l| l == "gone"), "{labels:?}");
    let agenda = fx.agenda_titles(cx);
    assert!(agenda.contains(&"From open reload".to_string()), "{agenda:?}");
    assert!(agenda.contains(&"Updated closed task".to_string()), "{agenda:?}");
    assert!(agenda.contains(&"Fresh from phone".to_string()), "{agenda:?}");
    assert!(!agenda.contains(&"Old closed".to_string()), "{agenda:?}");
    assert!(!agenda.contains(&"To be removed".to_string()), "{agenda:?}");
}

#[gpui_kit::test]
fn refresh_folder_protects_dirty_tab_index_and_buffer(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.type_x(cx);
    // Nothing changed on disk -> dirty tab must not be falsely counted or overwritten.
    fx.run("file::refresh_folder", cx);
    assert_eq!(fx.echo(cx).as_deref(), Some("Folder up to date"));
    assert!(fx.text(cx).starts_with('x'));

    // Disk changes underneath dirty tab -> conflict bar raised, edits preserved.
    put(&fx.path(), b"* Disk overwrite attempt\n");
    fx.run("file::refresh_folder", cx);
    assert!(fx.text(cx).starts_with('x'));
    assert!(matches!(fx.pause(cx), Some(Pause::Conflict(OnDisk::Changed(_)))));
    assert_eq!(fx.echo(cx).as_deref(), Some("Refreshed folder (1 conflict)"));
}

#[gpui_kit::test]
fn focus_picks_up_closed_external_changes_without_watcher(cx: &mut TestAppContext) {
    let fx = build(cx, b"* A\n");
    fx.open_todo_agenda(cx);
    put(&fx.root.path().join("synced.org"), b"#+TITLE: Synced\n* TODO Focus task\n");
    fx.focus(cx);

    assert!(fx.has_index_file("synced.org", cx));
    assert!(fx.corpus_text("synced.org", cx).as_deref().is_some_and(|t| t.contains("Focus task")));
    assert!(fx.sidebar_labels(cx).iter().any(|l| l == "Synced"), "{:?}", fx.sidebar_labels(cx));
    assert!(fx.agenda_titles(cx).contains(&"Focus task".to_string()), "{:?}", fx.agenda_titles(cx));
    // Focus refresh is silent so it does not clobber echo messages.
    assert_eq!(fx.echo(cx), None);
}

