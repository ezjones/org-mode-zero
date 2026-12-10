//! Plan 8, Task 10: every surface honours reduce motion. One list of triggers runs three times. At
//! `full` each must move (so the other two runs are not passing on a dead trigger), at `off` nothing
//! may run or ask for a frame, and at `reduced` nothing may outlast the 80 ms fade or move.
//! Assertions are on the running count, frame requests and state, never pixels.
use en_app::completing::{Candidate, Payload, Request, Source};
use en_app::motion::tokens::{BADGE_IDLE, REDUCED_FADE, TOSS};
use en_app::motion::Motion;
use en_app::sidebar::ROW_H;
use en_app::sidebar_drag::Pointer;
use en_app::workspace::{Args, Workspace};
use en_editor::actions::ToggleCheckbox;
use en_editor::{MotionEvent, OrgEditor};
use en_ext::Preset;
use gpui_kit::{point, px, AnyWindowHandle, AppContext as _, Entity, Subscription, TestAppContext};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const A: &str = "#+STARTUP: showall\n* TODO task\n** child\n*bold* and [[http://x.org][label]] text\n:NOTES:\nhidden\n:END:\n#+begin_src c\nx\n#+end_src\n- [ ] a\n- [ ] b\n| a long value | x |\n| a | b |\n* Other\nbody\n";
const B: &str = "* Yard\nA roof garden.\n* Shed\n* TODO agenda\nSCHEDULED: <2026-11-21 Sat>\n";

/// Exhaustive: a new variant does not compile until it is named here and driven below.
fn variant(e: &MotionEvent) -> &'static str {
    match e {
        MotionEvent::CheckboxToggled { .. } => "CheckboxToggled",
        MotionEvent::ListFinished { .. } => "ListFinished",
        MotionEvent::TodoChanged { .. } => "TodoChanged",
        MotionEvent::TableRealigned { .. } => "TableRealigned",
        MotionEvent::CaptureOpened => "CaptureOpened",
        MotionEvent::CaptureFiled { .. } => "CaptureFiled",
        MotionEvent::CaptureAborted => "CaptureAborted",
        MotionEvent::AgendaViewChanged { .. } => "AgendaViewChanged",
        MotionEvent::HeadingMoved { .. } => "HeadingMoved",
        MotionEvent::PaneSplit { .. } => "PaneSplit",
        MotionEvent::PaneClosed { .. } => "PaneClosed",
        MotionEvent::PaneResized { .. } => "PaneResized",
        MotionEvent::PaneFocused { .. } => "PaneFocused",
    }
}
const VARIANTS: usize = 13;

type Seen = Rc<RefCell<BTreeSet<&'static str>>>;

struct Run {
    level: &'static str,
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
    seen: Seen,
    subs: Vec<Subscription>,
    watched: BTreeSet<gpui_kit::EntityId>,
    failures: Vec<String>,
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

fn ms(cx: &mut TestAppContext, n: u64) {
    cx.executor().advance_clock(Duration::from_millis(n));
    cx.run_until_parked();
}

impl Run {
    fn new(cx: &mut TestAppContext, level: &'static str) -> Run {
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        for (name, bytes) in [("a.org", A.as_bytes()), ("b.org", B.as_bytes()), ("l.org", b"* L\n"), ("u.org", b"* U \xff\n"), ("tasks.org", b"* INBOX\n")] {
            put(&root.path().join(name), bytes);
        }
        std::os::unix::fs::symlink("user@box.4242:1700000000", root.path().join(".#l.org")).unwrap(); // gate: allowed
        cx.update(|cx| {
            en_app::init(cx);
            en_app::bind_keys(cx);
        });
        let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
        let (win, ws) = cx
            .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
            .expect("open window");
        let mut r = Run {
            level,
            win: win.into(),
            ws,
            root,
            _data: data,
            seen: Default::default(),
            subs: Vec::new(),
            watched: BTreeSet::new(),
            failures: Vec::new(),
        };
        cx.run_until_parked();
        r.with(cx, |w, window, cx| {
            w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
            w.set_preset(Preset::Emacs, cx);
            w.set_setting("motion", level, window, cx).unwrap();
            w.focus_workspace(window, cx);
        });
        let ws = r.ws.clone();
        r.watch(cx, &ws);
        r.settle(cx);
        r
    }

    fn watch<T: gpui_kit::EventEmitter<MotionEvent> + 'static>(&mut self, cx: &mut TestAppContext, e: &Entity<T>) {
        if self.watched.insert(e.entity_id()) {
            let seen = self.seen.clone();
            self.subs.push(cx.update(|cx| {
                cx.subscribe(e, move |_, ev: &MotionEvent, _| {
                    seen.borrow_mut().insert(variant(ev));
                })
            }));
        }
    }

    fn with<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }

    fn command(&self, cx: &mut TestAppContext, id: &str) {
        self.with(cx, |w, window, cx| w.run_command(id, window, cx).unwrap());
    }

    fn draw(&self, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }

    /// Delivers one frame's callbacks and returns how many there were.
    fn frame(&self, cx: &mut TestAppContext) -> usize {
        let n = cx.update_window(self.win, |_, window, cx| window.simulate_next_frame(cx)).unwrap();
        cx.run_until_parked();
        n
    }

    /// No frame is asked for, once the layout probes of the last draws (the tab strip's) are
    /// delivered. The clock does not move, so a running tween would keep asking.
    fn idle(&self, cx: &mut TestAppContext) -> bool {
        for _ in 0..3 {
            if self.frame(cx) == 0 {
                break;
            }
        }
        (0..3).all(|_| self.frame(cx) == 0)
    }

    fn settle(&self, cx: &mut TestAppContext) {
        ms(cx, 2000);
        self.draw(cx);
        self.idle(cx);
    }

    /// State that only exists while something moves.
    fn moving_state(&self, cx: &mut TestAppContext) -> Vec<String> {
        let off = self.level == "off";
        self.ws.read_with(cx, |w, cx| {
            let mut v = Vec::new();
            if w.sidebar_row_heights(cx).iter().any(|h| *h < ROW_H) {
                v.push("a sidebar row is part height".to_string());
            }
            if w.sidebar_slide(cx).is_some() {
                v.push("the sidebar is sliding".into());
            }
            if let Some(g) = w.drag_ghost(cx).filter(|g| !g.returning && g.at != g.target) {
                v.push(format!("the drag ghost trails the pointer: {g:?}"));
            }
            let capture = w.capture_motion_keys();
            if capture.iter().any(|k| k.starts_with("capture-rise") || k.starts_with("capture-fly")) {
                v.push(format!("capture moves: {capture:?}"));
            }
            if off {
                let mut none = |name: &str, empty: bool| {
                    if !empty {
                        v.push(format!("{name} has an effect"));
                    }
                };
                none("a bar", w.bar_effects().is_empty());
                none("a tab", w.tab_effects().is_empty());
                none("capture", capture.is_empty() && w.capture_pulses().is_empty() && !w.capture_closing());
                none("the minibuffer", w.minibuffer().is_none_or(|m| m.read(cx).motion_keys().is_empty()));
                none("a closing minibuffer", w.closing_minibuffer().is_none());
                none("the search overlay", w.search_overlay().is_none_or(|o| o.read(cx).motion_keys().is_empty()));
                none("the agenda", w.agenda_state(cx).is_none() || w.agenda_fx_keys(cx).is_empty());
            }
            v
        })
    }

    /// Runs one trigger and checks what the level allows.
    fn step(&mut self, cx: &mut TestAppContext, name: &str, trigger: impl FnOnce(&mut Run, &mut TestAppContext)) {
        trigger(self, cx);
        self.draw(cx);
        let mut bad = Vec::new();
        match self.level {
            "full" => {
                if running(cx) == 0 && self.idle(cx) {
                    bad.push("nothing moved: the trigger is dead".to_string());
                }
            }
            level => {
                bad.extend(self.moving_state(cx));
                if level == "reduced" {
                    // Only the fades exist, so all is over after one.
                    ms(cx, REDUCED_FADE + 20);
                    self.draw(cx);
                }
                let idle = self.idle(cx);
                if !idle {
                    bad.push("a frame is still requested".into());
                }
                let n = running(cx);
                if n != 0 {
                    bad.push(format!("{n} effects running"));
                }
            }
        }
        self.failures.extend(bad.into_iter().map(|b| format!("{} / {name}: {b}", self.level)));
        self.settle(cx);
    }

    fn open(&mut self, cx: &mut TestAppContext, name: &str) {
        self.with(cx, |w, window, cx| w.open_file(Path::new(name), window, cx));
        let ed = self.ed(cx);
        self.watch(cx, &ed);
        cx.update_window(self.win, |_, window, cx| ed.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
        cx.run_until_parked();
    }

    fn ed(&self, cx: &mut TestAppContext) -> Entity<OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }

    fn at(&self, cx: &mut TestAppContext, needle: &str) -> usize {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).find(needle).unwrap_or_else(|| panic!("{needle:?} in {:?}", e.text(cx))))
    }

    fn go(&self, cx: &mut TestAppContext, needle: &str, plus: usize) {
        let at = self.at(cx, needle) + plus;
        self.ed(cx).update(cx, |e, cx| e.set_point(at, cx));
        cx.run_until_parked();
    }

    fn row_key(&self, cx: &mut TestAppContext, label: &str) -> (usize, String) {
        self.ws.read_with(cx, |w, _| {
            let (i, r) = w.sidebar_rows().iter().enumerate().find(|(_, r)| r.label.contains(label)).expect("sidebar row");
            (i, r.key.clone())
        })
    }

    /// Picks up Shed, holds it over Yard, then moves the pointer away.
    fn carry(&self, cx: &mut TestAppContext) -> usize {
        let (_, shed) = self.row_key(cx, "Shed");
        let (yard, _) = self.row_key(cx, "Yard");
        self.with(cx, |w, _, cx| {
            w.sidebar_drag_start(&shed, cx);
            w.drag_ghost_begin("Shed".into(), point(px(10.), px(100.)), point(px(4.), px(4.)), cx);
            w.sidebar_hover(&shed, Some(yard), Pointer::Row { index: yard, frac: 0.1 }, cx);
            w.sidebar_drag_pointer(point(px(10.), px(300.)), cx);
        });
        yard
    }

    fn capture(&self, cx: &mut TestAppContext) {
        self.keys(cx, "ctrl-c c");
        let ed = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("capture panel");
        ed.update(cx, |e, cx| {
            e.insert_at_point("buy milk", cx);
        });
        cx.run_until_parked();
    }

    fn walk(&mut self, cx: &mut TestAppContext) {
        // Task 4: sidebar folds.
        self.step(cx, "sidebar expand all", |r, cx| r.with(cx, |w, _, cx| w.expand_all(cx)));
        self.step(cx, "sidebar collapse all", |r, cx| r.with(cx, |w, _, cx| w.collapse_all(cx)));
        self.with(cx, |w, _, cx| w.expand_all(cx));
        self.settle(cx);
        let row = self.row_key(cx, "Yard").0 - 1; // b.org's own row
        self.step(cx, "sidebar chevron fold", move |r, cx| r.with(cx, |w, _, cx| w.toggle_row(row, cx)));
        self.step(cx, "sidebar chevron unfold", move |r, cx| r.with(cx, |w, _, cx| w.toggle_row(row, cx)));

        // Task 8: tabs.
        self.step(cx, "tab open", |r, cx| r.open(cx, "a.org"));
        self.open(cx, "b.org");
        self.settle(cx);
        self.step(cx, "tab switch", |r, cx| r.open(cx, "a.org"));

        // Task 4: editor folds and narrowing.
        self.go(cx, "* TODO task", 0);
        self.step(cx, "fold", |r, cx| r.keys(cx, "tab"));
        self.step(cx, "unfold", |r, cx| r.keys(cx, "tab"));
        // A global cycle, a narrow and a widen draw their rows at once: no surface to walk.

        // Task 6: reveals.
        self.go(cx, "#+STARTUP", 0);
        self.settle(cx);
        self.step(cx, "reveal emphasis", |r, cx| r.go(cx, "*bold*", 2));
        self.step(cx, "reveal link", |r, cx| r.go(cx, "[[http", 3));

        // Task 5 and 9: checkbox, finished list, TODO, table. The first tab-effect is the dirty dot.
        self.go(cx, "- [ ] a", 2);
        self.settle(cx);
        self.step(cx, "checkbox", |r, cx| {
            let fh = r.ed(cx).read_with(cx, |e, _| e.focus_handle().clone());
            cx.update_window(r.win, |_, w, cx| fh.dispatch_action(&ToggleCheckbox, w, cx)).unwrap();
            cx.run_until_parked();
        });
        self.step(cx, "list finished", |r, cx| {
            let offset = r.at(cx, "- [X] a");
            let file = r.root.path().join("a.org");
            r.ed(cx).update(cx, |e, cx| {
                // An op that changes nothing, carrying the event.
                let first = e.text(cx).chars().next().unwrap().to_string();
                let op = org_core::OpResult { splices: vec![org_core::Splice { from: 0, to: first.len(), insert: first }], caret: offset };
                assert!(e.apply_op(op, vec![MotionEvent::ListFinished { file, offset, from_user: true }], cx));
            });
            cx.run_until_parked();
        });
        self.go(cx, "* TODO task", 0);
        self.settle(cx);
        self.step(cx, "todo change", |r, cx| r.keys(cx, "ctrl-c ctrl-t"));
        self.go(cx, "| a | b", 2);
        self.settle(cx);
        self.step(cx, "table realign", |r, cx| r.keys(cx, "tab"));

        // Task 8: a moved heading (editor and sidebar).
        self.go(cx, "* DONE task", 0);
        self.settle(cx);
        self.step(cx, "heading moved", |r, cx| r.keys(cx, "alt-down"));

        // Task 3: minibuffer and search overlay.
        let request = || {
            let candidates = (0..5).map(|i| Candidate { text: format!("cand-{i}"), annotation: None, payload: Payload::None }).collect();
            Request::new("Pick ", "test-prompt", vec![Source { name: "", narrow: None, candidates }], Rc::new(|_, _, _, _| {}))
        };
        self.step(cx, "minibuffer open", move |r, cx| r.with(cx, |w, window, cx| w.completing_read(request(), window, cx)));
        self.step(cx, "selection glide", |r, cx| r.keys(cx, "down"));
        self.step(cx, "chosen row", |r, cx| r.keys(cx, "enter"));
        self.step(cx, "M-x", |r, cx| r.keys(cx, "alt-x"));
        self.keys(cx, "ctrl-g");
        self.settle(cx);
        self.step(cx, "search overlay", |r, cx| r.keys(cx, "ctrl-\\"));
        self.step(cx, "search results", |r, cx| {
            cx.simulate_input(r.win, "roof");
            cx.run_until_parked();
            ms(cx, en_app::search_ui::DEBOUNCE_MS * 4);
        });
        self.keys(cx, "escape");
        self.settle(cx);

        // Task 7: capture.
        self.step(cx, "capture open", |r, cx| r.keys(cx, "ctrl-c c"));
        self.step(cx, "capture abort", |r, cx| r.command(cx, "capture::abort"));
        self.capture(cx);
        self.settle(cx);
        self.step(cx, "capture filed", |r, cx| r.command(cx, "capture::finalize"));
        self.capture(cx);
        self.settle(cx);
        self.step(cx, "capture landed", |r, cx| {
            r.command(cx, "capture::finalize");
            ms(cx, TOSS + 10);
        });
        // Up to the moment the idle badge starts to leave (at `off` there is none: the wait runs out).
        self.step(cx, "badge leaves", |r, cx| {
            for _ in 0..BADGE_IDLE / 10 {
                if r.ws.read_with(cx, |w, _| w.capture_motion_keys().iter().any(|k| k.starts_with("capture-badge-out"))) {
                    break;
                }
                ms(cx, 10);
            }
        });

        // Task 8: sidebar drag and toggle.
        self.step(cx, "drag", |r, cx| {
            r.carry(cx);
        });
        self.step(cx, "drag cancelled", |r, cx| r.keys(cx, "escape"));
        let yard = self.carry(cx);
        self.settle(cx);
        self.step(cx, "drop", move |r, cx| r.with(cx, |w, _, cx| w.sidebar_drop(Some(yard), cx)));
        self.step(cx, "sidebar hide", |r, cx| r.command(cx, "app::toggle_sidebar"));
        self.step(cx, "sidebar show", |r, cx| r.command(cx, "app::toggle_sidebar"));

        // Task 9: bars and toasts.
        self.step(cx, "lock banner", |r, cx| r.open(cx, "l.org"));
        self.step(cx, "not UTF-8 bar", |r, cx| r.open(cx, "u.org"));
        self.open(cx, "tasks.org");
        self.ed(cx).update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
        cx.run_until_parked();
        self.step(cx, "conflict bar", |r, cx| {
            put(&r.root.path().join("tasks.org"), b"* external\n");
            r.ws.update(cx, |w, cx| w.file_changed(Path::new("tasks.org"), cx));
            cx.run_until_parked();
        });
        self.step(cx, "conflict resolved", |r, cx| r.command(cx, "app::take_theirs"));
        self.step(cx, "find bar", |r, cx| r.with(cx, |w, window, cx| w.open_find(true, window, cx)));
        self.step(cx, "find bar closed", |r, cx| r.keys(cx, "ctrl-g"));
        self.step(cx, "toast", |r, cx| r.with(cx, |w, _, cx| w.message("hello", cx)));
        self.step(cx, "toast leaves", |r, cx| r.keys(cx, "right"));

        // Task 9: the agenda.
        self.keys(cx, "ctrl-c a");
        self.settle(cx);
        self.step(cx, "agenda view change", |r, cx| r.keys(cx, "d"));

        // Task 8: closing a tab.
        self.open(cx, "b.org");
        self.settle(cx);
        self.step(cx, "tab close", |r, cx| r.with(cx, |w, window, cx| w.close_tab(window, cx)));

        // Plan 11: the reader's page images fade in. A new zoom lands new ones.
        self.open(cx, "b.org");
        self.command(cx, "app::export_preview");
        self.settle(cx);
        self.step(cx, "reader page lands", |r, cx| r.command(cx, "preview::zoom_in"));
        self.step(cx, "template gallery opens", |r, cx| r.command(cx, "preview::template_pick"));
        self.step(cx, "template gallery closes", |r, cx| r.command(cx, "preview::template_pick"));
        self.command(cx, "preview::close");
        self.settle(cx);

        // Plan 10: panes. The resize needs the split painted, which `step`'s settle does.
        self.open(cx, "a.org");
        self.settle(cx);
        self.step(cx, "pane split", |r, cx| r.command(cx, "pane::split_right"));
        self.step(cx, "pane resize", |r, cx| r.command(cx, "pane::enlarge_h"));
        self.step(cx, "pane focus", |r, cx| r.keys(cx, "ctrl-x o"));
        self.step(cx, "pane close", |r, cx| r.command(cx, "pane::delete"));
    }
}

#[gpui_kit::test]
fn every_surface_respects_off(cx: &mut TestAppContext) {
    let mut said = Vec::new();
    for level in ["full", "off", "reduced"] {
        let mut run = Run::new(cx, level);
        run.walk(cx);
        let seen = run.seen.borrow().clone();
        assert_eq!(seen.len(), VARIANTS, "{level}: every event variant was emitted: {seen:?}");
        said.append(&mut run.failures);
        run.subs.clear();
        cx.update_window(run.win, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
    }
    assert!(said.is_empty(), "{} failures:\n{}", said.len(), said.join("\n"));
}
