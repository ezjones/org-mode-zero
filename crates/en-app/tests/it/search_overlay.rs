use en_app::search_overlay::SearchOverlay;
use en_app::search_ui::SearchSource;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
use std::time::Duration;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, ready: bool) -> Fx {
    build_with(
        cx,
        ready,
        &[
            ("a.org", "* Home\nThe roof leaks.\n"),
            ("b.org", "* Yard\nA roof garden.\n"),
            ("c.org", "x\n"),
        ],
    )
}

fn build_with(cx: &mut TestAppContext, ready: bool, files: &[(&str, &str)]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (name, text) in files {
        put(&root.path().join(name), text);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data.path().to_path_buf()),
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                Workspace::build(args, window, cx)
            })
        })
        .expect("open window");
    let fx = Fx {
        win,
        ws,
        _root: root,
        _data: data,
    };
    if ready {
        cx.run_until_parked();
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))
        })
        .unwrap();
        cx.run_until_parked();
        fx.focus_editor(cx);
    }
    fx
}

impl Fx {
    fn focus_editor(&self, cx: &mut TestAppContext) {
        let ed = self
            .ws
            .read_with(cx, |w, _| w.editor().cloned())
            .expect("editor");
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    /// Lets the debounce timer fire and the background query finish.
    fn park(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor()
            .advance_clock(Duration::from_millis(en_app::search_ui::DEBOUNCE_MS * 4));
        cx.run_until_parked();
    }
    fn overlay(&self, cx: &TestAppContext) -> Option<Entity<SearchOverlay>> {
        self.ws.read_with(cx, |w, _| w.search_overlay().cloned())
    }
    fn open(&self, cx: &mut TestAppContext) -> Entity<SearchOverlay> {
        self.keys(cx, "ctrl-\\");
        self.overlay(cx).expect("overlay open")
    }
}

#[gpui_kit::test]
fn keys_open_text_per_preset(cx: &mut TestAppContext) {
    let fx = build(cx, true);
    let o = fx.open(cx);
    assert_eq!(o.read_with(cx, |o, _| o.source()), SearchSource::Text);
    fx.keys(cx, "escape");
    assert!(fx.overlay(cx).is_none());
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
    cx.run_until_parked();
    fx.keys(cx, "ctrl-shift-f");
    let o = fx.overlay(cx).expect("opened by the Windows key");
    assert_eq!(o.read_with(cx, |o, _| o.source()), SearchSource::Text);
}

#[gpui_kit::test]
fn typing_queries(cx: &mut TestAppContext) {
    let fx = build(cx, true);
    let o = fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    o.read_with(cx, |o, _| {
        assert_eq!(o.rows().len(), 2);
        let r = &o.rows()[0];
        assert_eq!(r.line1, "a \u{b7} Home");
        assert_eq!(r.line2, "The roof leaks.");
        assert_eq!(&r.line2[r.line2_marks[0].range.clone()], "roof");
    });
}

#[gpui_kit::test]
fn stale_results_dropped(cx: &mut TestAppContext) {
    let fx = build(cx, true);
    let o = fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    let before = o.read_with(cx, |o, _| o.rows().to_vec());
    assert_eq!(before.len(), 2);
    let applied = cx
        .update_window(fx.win, |_, _, cx| {
            o.update(cx, |o, cx| {
                let g = o.generation() - 1;
                o.apply_result(g, vec![], cx)
            })
        })
        .unwrap();
    assert!(!applied);
    assert_eq!(o.read_with(cx, |o, _| o.rows().to_vec()), before);
    // Keys typed with no park between them: only the settled query shows.
    fx.keys(cx, "ctrl-a backspace");
    fx.park(cx);
    cx.simulate_input(fx.win, "r");
    cx.simulate_input(fx.win, "o");
    cx.simulate_input(fx.win, "o");
    cx.simulate_input(fx.win, "f");
    fx.park(cx);
    o.read_with(cx, |o, _| {
        assert_eq!(o.rows().len(), 2);
        assert_eq!(o.rows()[0].line2, "The roof leaks.");
    });
}

#[gpui_kit::test]
fn keys_move_and_wrap(cx: &mut TestAppContext) {
    let fx = build(cx, true);
    let o = fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    let sel = |cx: &TestAppContext| o.read_with(cx, |o, _| o.selected());
    assert_eq!(sel(cx), 0);
    fx.keys(cx, "down");
    assert_eq!(sel(cx), 1);
    fx.keys(cx, "down");
    assert_eq!(sel(cx), 0);
    fx.keys(cx, "ctrl-p");
    assert_eq!(sel(cx), 1);
    fx.keys(cx, "up");
    assert_eq!(sel(cx), 0);
}

#[gpui_kit::test]
fn close_restores_focus(cx: &mut TestAppContext) {
    let fx = build(cx, true);
    fx.open(cx);
    fx.keys(cx, "escape");
    assert!(fx.overlay(cx).is_none());
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    let focused = cx
        .update_window(fx.win, |_, window, cx| {
            ed.read(cx).focus_handle().is_focused(window)
        })
        .unwrap();
    assert!(focused, "the editor has focus again");
    fx.open(cx);
    fx.keys(cx, "ctrl-g");
    assert!(fx.overlay(cx).is_none());
    assert!(fx.ws.read_with(cx, |w, _| w.echo().is_none()));
}

#[gpui_kit::test]
fn before_corpus_shows_status(cx: &mut TestAppContext) {
    let fx = build(cx, false);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| {
        ws.update(cx, |w, cx| w.open_search(SearchSource::Text, window, cx))
    })
    .unwrap();
    let o = fx.overlay(cx).expect("open");
    assert!(fx.ws.read_with(cx, |w, _| w.corpus().is_none()));
    let n = o.read_with(cx, |o, cx| o.notice(cx));
    assert_eq!(n.as_deref(), Some("Reading files for search\u{2026}"));
}

fn active_path(fx: &Fx, cx: &TestAppContext) -> Option<std::path::PathBuf> {
    fx.ws.read_with(cx, |w, cx| {
        w.editor().and_then(|e| e.read(cx).path(cx).cloned())
    })
}

#[gpui_kit::test]
fn enter_opens_at_match(cx: &mut TestAppContext) {
    let text = "* A\n** B\nfirst para\n\nthe roof leaks\n";
    let fx = build_with(cx, true, &[("a.org", text)]);
    let o = fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    fx.keys(cx, "enter");
    fx.park(cx);
    assert!(fx.overlay(cx).is_none());
    assert!(active_path(&fx, cx).unwrap().ends_with("a.org"));
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.point(), text.find("roof").unwrap());
        assert!(
            e.drawn_rows()
                .iter()
                .any(|r| r.text.contains("the roof leaks"))
        );
    });
    drop(o);
}

#[gpui_kit::test]
fn bom_crlf_offsets_land(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, &[("a.org", "\u{feff}* A\r\nthe roof\r\n")]);
    fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    fx.keys(cx, "enter");
    fx.park(cx);
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    ed.read_with(cx, |e, cx| {
        let p = e.point();
        assert!(e.document(cx).text[p..].starts_with("roof"), "at {p}");
    });
}

#[gpui_kit::test]
fn preview_follows_selection(cx: &mut TestAppContext) {
    let fx = build_with(
        cx,
        true,
        &[
            (
                "a.org",
                "* Home\nThe roof leaks.\n\nAnother roof here.\n\nA third roof.\n",
            ),
            ("b.org", "* Yard\nA roof garden.\n"),
        ],
    );
    let o = fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    let rows = o.read_with(cx, |o, _| o.rows().to_vec());
    assert!(rows.len() >= 3, "{} rows", rows.len());
    let point = |t: &en_app::search_ui::Target| match t {
        en_app::search_ui::Target::Point { path, marks, .. } => (path.clone(), marks.clone()),
        other => panic!("not a text row: {other:?}"),
    };
    let snap = |cx: &TestAppContext| {
        o.read_with(cx, |o, cx| {
            let p = o.preview().expect("preview").clone();
            let (path, marks) = p.read_with(cx, |e, _| (e.path(cx).cloned(), e.marks().to_vec()));
            (path, marks, o.preview_parses())
        })
    };
    let (want_path, want_marks) = point(&rows[0].target);
    let (path, marks, mut parses) = snap(cx);
    assert_eq!(path.as_ref(), Some(&want_path));
    assert_eq!(marks, want_marks);
    let mut prev = want_path;
    let mut moved_within = false;
    let mut changed_file = false;
    for row in &rows[1..] {
        fx.keys(cx, "down");
        fx.park(cx);
        let (want_path, want_marks) = point(&row.target);
        let (path, marks, n) = snap(cx);
        assert_eq!(path.as_ref(), Some(&want_path));
        assert_eq!(marks, want_marks);
        if want_path == prev {
            assert_eq!(n, parses, "same file must not reparse");
            moved_within = true;
        } else {
            assert!(n > parses);
            changed_file = true;
        }
        parses = n;
        prev = want_path;
    }
    assert!(moved_within && changed_file);
    // Back up one row: the previous file again.
    fx.keys(cx, "up");
    fx.park(cx);
    let (want_path, want_marks) = point(&rows[rows.len() - 2].target);
    let (path, marks, _) = snap(cx);
    assert_eq!(path.as_ref(), Some(&want_path));
    assert_eq!(marks, want_marks);
}

#[gpui_kit::test]
fn back_after_search_jump(cx: &mut TestAppContext) {
    let fx = build_with(
        cx,
        true,
        &[("a.org", "* A\n** B\nthe roof leaks\n"), ("z.org", "* Z\n")],
    );
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| {
        ws.update(cx, |w, cx| w.open_file(Path::new("z.org"), window, cx))
    })
    .unwrap();
    cx.run_until_parked();
    assert!(active_path(&fx, cx).unwrap().ends_with("z.org"));
    fx.open(cx);
    cx.simulate_input(fx.win, "roof");
    fx.park(cx);
    fx.keys(cx, "enter");
    fx.park(cx);
    assert!(active_path(&fx, cx).unwrap().ends_with("a.org"));
    fx.keys(cx, "alt-[");
    fx.park(cx);
    assert!(active_path(&fx, cx).unwrap().ends_with("z.org"));
}

// ---- Task 11c: Headings, Files and Tabs sources ----

fn source(o: &Entity<SearchOverlay>, cx: &TestAppContext) -> SearchSource {
    o.read_with(cx, |o, _| o.source())
}

fn input_text(o: &Entity<SearchOverlay>, cx: &TestAppContext) -> String {
    o.read_with(cx, |o, cx| o.query(cx))
}

#[gpui_kit::test]
fn tab_cycles_sources(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, SRC_FILES_A);
    let o = fx.open(cx);
    cx.simulate_input(fx.win, "ro");
    fx.park(cx);
    for want in [
        SearchSource::Headings,
        SearchSource::Files,
        SearchSource::Tabs,
        SearchSource::Text,
    ] {
        fx.keys(cx, "tab");
        fx.park(cx);
        assert_eq!(source(&o, cx), want);
    }
    fx.keys(cx, "shift-tab");
    fx.park(cx);
    assert_eq!(source(&o, cx), SearchSource::Tabs);
    assert_eq!(input_text(&o, cx), "ro");
}

// The root has p.org too, but a.org is what `build_with(.., true, ..)` opens: keep that file present.
const SRC_FILES_A: &[(&str, &str)] = &[
    ("a.org", "* Home\nThe roof leaks.\n"),
    ("p.org", "* Projects\n** TODO Roof :home:\n*** Gutter\n"),
    ("notes/roof.org", "#+title: Roof notes\nx\n"),
    ("z.org", "* Z\n"),
];

#[gpui_kit::test]
fn headings_with_annotations(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, SRC_FILES_A);
    fx.keys(cx, "alt-r");
    let o = fx.overlay(cx).expect("overlay");
    assert_eq!(source(&o, cx), SearchSource::Headings);
    cx.simulate_input(fx.win, "proj roof");
    fx.park(cx);
    o.read_with(cx, |o, _| {
        // "Projects / Roof" and its child "Projects / Roof / Gutter" both match; the shorter ranks first.
        assert_eq!(o.rows().len(), 2);
        assert_eq!(o.rows()[0].line1, "Projects / Roof");
        assert_eq!(o.rows()[0].line2, "p.org \u{b7} TODO \u{b7} :home:");
    });
}

#[gpui_kit::test]
fn files_by_title_and_path(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, SRC_FILES_A);
    fx.keys(cx, "ctrl-c s");
    let o = fx.overlay(cx).expect("overlay");
    assert_eq!(source(&o, cx), SearchSource::Files);
    let want = fx.ws.read_with(cx, |w, _| w.root().join("notes/roof.org"));
    for q in ["notes roof", "roof notes"] {
        fx.keys(cx, "ctrl-a backspace");
        fx.park(cx);
        cx.simulate_input(fx.win, q);
        fx.park(cx);
        o.read_with(cx, |o, _| {
            let r = o
                .rows()
                .first()
                .unwrap_or_else(|| panic!("no rows for {q}"));
            assert_eq!(
                r.target,
                en_app::search_ui::Target::File(want.clone()),
                "{q}"
            );
        });
    }
}

#[gpui_kit::test]
fn enter_on_heading_jumps(cx: &mut TestAppContext) {
    let text = "* Projects\n** TODO Roof :home:\n*** Gutter\n";
    let fx = build_with(cx, true, SRC_FILES_A);
    fx.keys(cx, "alt-r");
    cx.simulate_input(fx.win, "gutter");
    fx.park(cx);
    fx.keys(cx, "enter");
    fx.park(cx);
    assert!(fx.overlay(cx).is_none());
    assert!(active_path(&fx, cx).unwrap().ends_with("p.org"));
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
    ed.read_with(cx, |e, _| {
        assert_eq!(e.point(), text.find("*** Gutter").unwrap());
    });
}

#[gpui_kit::test]
fn windows_keys_open_sources(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, SRC_FILES_A);
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::Windows, cx));
    cx.run_until_parked();
    fx.keys(cx, "ctrl-t");
    let o = fx.overlay(cx).expect("overlay");
    assert_eq!(source(&o, cx), SearchSource::Headings);
    fx.keys(cx, "escape");
    fx.keys(cx, "ctrl-p");
    let o = fx.overlay(cx).expect("overlay");
    assert_eq!(source(&o, cx), SearchSource::Files);
    fx.keys(cx, "escape");
    fx.ws.update(cx, |w, cx| w.set_preset(Preset::MacOs, cx));
    cx.run_until_parked();
    fx.keys(cx, "cmd-t");
    let o = fx.overlay(cx).expect("overlay");
    assert_eq!(source(&o, cx), SearchSource::Headings);
}

#[gpui_kit::test]
fn tabs_source_lists_open_tabs(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, SRC_FILES_A);
    let ws = fx.ws.clone();
    for f in ["p.org", "z.org"] {
        cx.update_window(fx.win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_file(Path::new(f), window, cx))
        })
        .unwrap();
        cx.run_until_parked();
    }
    cx.update_window(fx.win, |_, window, cx| {
        ws.update(cx, |w, cx| w.open_search(SearchSource::Tabs, window, cx))
    })
    .unwrap();
    cx.run_until_parked();
    let o = fx.overlay(cx).expect("overlay");
    fx.park(cx);
    o.read_with(cx, |o, _| {
        let t: Vec<_> = o.rows().iter().map(|r| r.line1.clone()).collect();
        assert_eq!(t, ["a.org", "p.org", "z.org"]);
    });
    cx.simulate_input(fx.win, "z");
    fx.park(cx);
    fx.keys(cx, "enter");
    fx.park(cx);
    assert!(fx.overlay(cx).is_none());
    assert!(active_path(&fx, cx).unwrap().ends_with("z.org"));
}

#[gpui_kit::test]
fn component_colours(cx: &mut TestAppContext) {
    let fx = build_with(cx, true, SRC_FILES_A);
    fx.keys(cx, "alt-r");
    let o = fx.overlay(cx).expect("overlay");
    cx.simulate_input(fx.win, "roof proj");
    fx.park(cx);
    o.read_with(cx, |o, _| {
        let r = &o.rows()[0];
        let on = |c: u8| -> Vec<&str> {
            r.line1_marks
                .iter()
                .filter(|m| m.component == c)
                .map(|m| &r.line1[m.range.clone()])
                .collect()
        };
        assert_eq!(on(0), ["Roof"]);
        assert_eq!(on(1), ["Proj"]);
    });
}
