use en_app::outline_move::write_log;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Stamp;
use std::path::Path;
use std::rc::Rc;

// 2026-11-19 is a Thursday.
const NOW: Stamp = Stamp { year: 2026, month: 11, day: 19, weekday: 3, hour: 14, minute: 3 };
const A: &str = "* TODO Head\nbody\n";
const B: &str = "* Other\n";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext) -> Fx {
    build_with(cx, A)
}

fn build_with(cx: &mut TestAppContext, a: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), a);
    put(&root.path().join("b.org"), B);
    put(&data.path().join("settings.json"), r#"{"autosave":false}"#);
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
    fx.ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| NOW));
        w.set_preset(Preset::Emacs, cx);
    });
    fx.open(cx, "a.org");
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, f: &'static str) {
        self.open_unfocused(cx, f);
        self.focus_editor(cx);
    }
    fn open_unfocused(&self, cx: &mut TestAppContext, f: &'static str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(f), window, cx))).unwrap();
        cx.run_until_parked();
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
    fn cmd(&self, cx: &mut TestAppContext, id: &'static str) {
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
    fn focus_minibuffer(&self, cx: &mut TestAppContext) {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        cx.update_window(self.win, |_, window, cx| mb.update(cx, |m, cx| m.focus_input(window, cx))).unwrap();
        cx.run_until_parked();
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
    fn hint(&self, cx: &TestAppContext) -> Option<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, cx| m.hint(cx))
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn disk(&self, f: &str) -> String {
        std::fs::read_to_string(self.root.path().join(f)).unwrap()
    }
}

#[gpui_kit::test]
fn preview_updates_per_keystroke(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.cmd(cx, "editor::timestamp");
    assert!(fx.mb_open(cx));
    assert_eq!(fx.prompt(cx).trim_start_matches(|c: char| c != 'D'), "Date+time: ");
    fx.type_(cx, "+99999999999999d");
    assert_eq!(fx.hint(cx).as_deref(), Some("Invalid date"));
    fx.keys(cx, "ctrl-g");
    fx.cmd(cx, "editor::timestamp");
    fx.type_(cx, "+1d");
    assert_eq!(fx.hint(cx).as_deref(), Some("2026-11-20 Fri"));
    fx.type_(cx, " 9:30");
    assert_eq!(fx.hint(cx).as_deref(), Some("2026-11-20 Fri 09:30"));
    assert_eq!(fx.text(cx), A, "typing never edits the buffer");
}

#[gpui_kit::test]
fn enter_applies_to_the_asking_editor(cx: &mut TestAppContext) {
    let fx = build(cx);
    let asking = fx.ed(cx);
    fx.set_point(cx, 11);
    fx.cmd(cx, "editor::timestamp");
    fx.type_(cx, "+1d");
    // Another tab becomes active while the prompt is open.
    fx.open_unfocused(cx, "b.org");
    assert_ne!(fx.ed(cx).entity_id(), asking.entity_id());
    fx.focus_minibuffer(cx);
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(asking.read_with(cx, |e, cx| e.text(cx).to_string()), "* TODO Head<2026-11-20 Fri>\nbody\n");
    assert_eq!(fx.text(cx), B);
}

#[gpui_kit::test]
fn escape_cancels_and_changes_nothing(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.cmd(cx, "editor::timestamp");
    fx.type_(cx, "+1d");
    fx.keys(cx, "ctrl-g");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.text(cx), A);
    assert!(fx.ws.read_with(cx, |w, _| w.histories().get("org-date").is_none()));
}

#[gpui_kit::test]
fn invalid_stays_open(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.cmd(cx, "editor::timestamp");
    fx.type_(cx, "+99999999999999d");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx), "an error keeps the prompt open");
    assert_eq!(fx.input(cx), "+99999999999999d");
    assert!(fx.echo(cx).unwrap_or_default().starts_with("Invalid date"));
    assert_eq!(fx.text(cx), A);
    fx.keys(cx, "ctrl-g");
    assert!(!fx.mb_open(cx));
}

#[gpui_kit::test]
fn history_recalled(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.set_point(cx, 11);
    fx.cmd(cx, "editor::timestamp");
    fx.type_(cx, "+2d");
    fx.keys(cx, "enter");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.histories().get("org-date").unwrap().recent.clone()), ["+2d"]);
    fx.cmd(cx, "editor::timestamp");
    fx.keys(cx, "alt-p");
    assert_eq!(fx.input(cx), "+2d");
}

#[gpui_kit::test]
fn empty_means_today(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.set_point(cx, 11);
    fx.cmd(cx, "editor::timestamp");
    assert_eq!(fx.hint(cx).as_deref(), Some("2026-11-19 Thu"));
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.text(cx), "* TODO Head<2026-11-19 Thu>\nbody\n");
}

#[gpui_kit::test]
fn priority_letter_and_space(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.cmd(cx, "editor::priority");
    assert_eq!(fx.prompt(cx).trim_start_matches(|c: char| c != 'P'), "Priority A-C, SPC to remove: ");
    fx.type_(cx, "b");
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "* TODO [#B] Head\nbody\n");
    fx.cmd(cx, "editor::priority");
    fx.type_(cx, " ");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.text(cx), A);
}

#[gpui_kit::test]
fn table_size_default_5x2(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.set_point(cx, 11);
    fx.cmd(cx, "editor::table_create");
    assert_eq!(fx.prompt(cx).trim_start_matches(|c: char| c != 'T'), "Table size CxR: ");
    assert_eq!(fx.input(cx), "5x2");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    let t = fx.text(cx);
    assert!(t.lines().any(|l| l.matches('|').count() == 6), "5 columns: {t:?}");
    fx.set_point(cx, 0);
    fx.cmd(cx, "editor::table_create");
    fx.type_(cx, "q");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx), "a bad size stays open");
    assert_eq!(fx.hint(cx).as_deref(), Some("Invalid size"));
}

#[gpui_kit::test]
fn prompt_never_calls_door_write(cx: &mut TestAppContext) {
    let fx = build(cx);
    let before = write_log().len();
    fx.set_point(cx, 11);
    fx.cmd(cx, "editor::timestamp");
    fx.type_(cx, "+1d");
    fx.keys(cx, "enter");
    fx.cmd(cx, "editor::priority");
    fx.type_(cx, "a");
    fx.keys(cx, "enter");
    fx.cmd(cx, "editor::table_create");
    fx.keys(cx, "enter");
    assert_ne!(fx.text(cx), A);
    assert_eq!(write_log().len(), before);
    assert_eq!(fx.disk("a.org"), A, "the file on disk is untouched");
}

const STAMP: &str = "#+STARTUP: showall\n* H\nSee <2026-12-25 Fri 10:00 +1w> now\n";

#[gpui_kit::test]
fn ctrl_c_dot_on_stamp_enter_keeps_it(cx: &mut TestAppContext) {
    let fx = build_with(cx, STAMP);
    fx.set_point(cx, 30);
    fx.cmd(cx, "editor::timestamp");
    assert_eq!(fx.input(cx), "10:00");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.text(cx), STAMP);
}

#[gpui_kit::test]
fn ctrl_c_dot_on_stamp_empty_answer_keeps_date(cx: &mut TestAppContext) {
    let fx = build_with(cx, STAMP);
    fx.set_point(cx, 30);
    fx.cmd(cx, "editor::timestamp");
    fx.focus_minibuffer(cx);
    fx.keys(cx, "backspace backspace backspace backspace backspace");
    assert_eq!(fx.input(cx), "");
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), STAMP.replace(" 10:00", ""));
}

#[gpui_kit::test]
fn ctrl_c_dot_on_stamp_plus_plus_counts_from_stamp(cx: &mut TestAppContext) {
    let fx = build_with(cx, STAMP);
    fx.set_point(cx, 30);
    fx.cmd(cx, "editor::timestamp");
    fx.focus_minibuffer(cx);
    fx.keys(cx, "home");
    fx.type_(cx, "++1w ");
    assert_eq!(fx.hint(cx).as_deref(), Some("2027-01-01 Fri 10:00"));
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "#+STARTUP: showall\n* H\nSee <2027-01-01 Fri 10:00 +1w> now\n");
}

#[gpui_kit::test]
fn ctrl_c_dot_on_stamp_weekday_keeps_time(cx: &mut TestAppContext) {
    let fx = build_with(cx, STAMP);
    fx.set_point(cx, 30);
    fx.cmd(cx, "editor::timestamp");
    fx.focus_minibuffer(cx);
    fx.type_(cx, " mon");
    fx.keys(cx, "enter");
    assert_eq!(fx.text(cx), "#+STARTUP: showall\n* H\nSee <2026-12-28 Mon 10:00 +1w> now\n");
}
