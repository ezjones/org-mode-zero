//! Plan 7 follow-up (#423, part A): the quick-capture model: fields from a template's prompts, the exact
//! text to file, filing through the one path, the draft kept on hide, the one-line mode and the hotkey key.
use en_app::capture::CapturePhase;
use en_app::quick_capture::{FieldKind, Mode, QuickCapture, QuickEnv};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

fn tpl(key: &str, text: &str) -> String {
    format!(
        r#"{{"key":"{key}","name":"X","entry":"entry","target":{{"Headline":{{"file":"tasks.org","headline":"INBOX"}}}},"text":{},"prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}}"#,
        serde_json::to_string(text).unwrap()
    )
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, templates: &[(&str, &str)]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("tasks.org"), b"* Z\n* INBOX\n** old\n");
    let list: Vec<String> = templates.iter().map(|(k, t)| tpl(k, t)).collect();
    put(&data.path().join("settings.json"), format!(r#"{{"capture_templates":[{}],"capture_default":"{}"}}"#, list.join(","), templates[0].0).as_bytes());
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, _| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
    });
    Fx { win: win.into(), ws, root, data }
}

impl Fx {
    fn disk(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.root.path().join(n)).unwrap()
    }
    fn draft_path(&self) -> PathBuf {
        self.data.path().join("capture-draft.json")
    }
}

fn env() -> QuickEnv {
    QuickEnv { tags: vec!["home".into(), "work".into()], keywords: vec!["TODO".into(), "DONE".into()], place: Some("[[file:~/org/a.org::*Plan]]".into()) }
}

#[gpui_kit::test]
fn prompts_become_fields_and_exact_text(cx: &mut TestAppContext) {
    let fx = build(cx, &[("w", "* TODO [#B] %^{Project|Alpha|Beta} %^g\nDUE %^t\nsee %a\n%U\n%?")]);
    let template = fx.ws.read_with(cx, |w, _| w.settings().capture_templates[0].clone());
    let mut q = QuickCapture::new(template, env());
    let kinds: Vec<&str> = q
        .fields()
        .iter()
        .map(|f| match &f.kind {
            FieldKind::Todo { .. } => "todo",
            FieldKind::Priority => "priority",
            FieldKind::Text { choices } if choices.len() == 2 => "choice",
            FieldKind::Text { .. } => "text",
            FieldKind::Tags { candidates } if candidates.len() == 2 => "tags",
            FieldKind::Tags { .. } => "tags?",
            FieldKind::Date { .. } => "date",
            FieldKind::Body => "body",
        })
        .collect();
    assert_eq!(kinds, ["todo", "priority", "choice", "tags", "date", "body"]);
    assert_eq!(q.fields()[0].value, "TODO");
    assert_eq!(q.fields()[1].value, "B");
    q.set(1, "A");
    q.set(2, "Beta");
    q.set(3, "home:work");
    q.set(4, "+1");
    q.set(5, "call Bob");
    assert_eq!(q.date_stamp(4, org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }).unwrap(), "2026-11-22 Sun");
    let text = fx.ws.update(cx, |w, cx| w.quick_capture_text(&q, cx)).unwrap();
    assert_eq!(text, "* TODO [#A] Beta :home:work:\nDUE <2026-11-22 Sun>\nsee [[file:~/org/a.org::*Plan]]\n[2026-11-21 Sat 14:03]\ncall Bob");
    // no last place: %a is left out
    let mut none = env();
    none.place = None;
    let q2 = QuickCapture::new(fx.ws.read_with(cx, |w, _| w.settings().capture_templates[0].clone()), none);
    let t2 = fx.ws.update(cx, |w, cx| w.quick_capture_text(&q2, cx)).unwrap();
    assert!(t2.contains("\nsee \n"), "{t2:?}");
}

#[gpui_kit::test]
fn filing_equals_the_panel_path(cx: &mut TestAppContext) {
    let a = build(cx, &[("w", "* %?\n%U\n")]);
    // C-c c: the panel, typed text, finalize
    let (ws, win) = (a.ws.clone(), a.win);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(Some("w"), window, cx))).unwrap();
    cx.run_until_parked();
    let p = a.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
    p.update(cx, |e, cx| {
        e.insert_at_point("buy milk", cx);
    });
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("capture::finalize", window, cx).unwrap())).unwrap();
    cx.run_until_parked();
    let panel_bytes = a.disk("tasks.org");

    let b = build(cx, &[("w", "* %?\n%U\n")]);
    let template = b.ws.read_with(cx, |w, _| w.settings().capture_templates[0].clone());
    let mut q = QuickCapture::new(template, env());
    let body = q.fields().iter().position(|f| f.kind == FieldKind::Body).unwrap();
    q.set(body, "buy milk");
    let task = b.ws.update(cx, |w, cx| w.quick_capture_file(&q, cx));
    cx.run_until_parked();
    drop(task);
    assert_eq!(b.disk("tasks.org"), panel_bytes);
    assert!(String::from_utf8(panel_bytes).unwrap().contains("** buy milk\n"));
    assert!(matches!(b.ws.read_with(cx, |w, _| w.capture_phase()), CapturePhase::Filed { .. }));
    assert!(!b.draft_path().exists(), "the draft is gone once filed");
}

#[gpui_kit::test]
fn hide_keeps_the_draft_and_reopen_restores_it(cx: &mut TestAppContext) {
    let fx = build(cx, &[("w", "* %^{What} %^g\n%?")]);
    let template = fx.ws.read_with(cx, |w, _| w.settings().capture_templates[0].clone());
    let mut q = QuickCapture::new(template, env());
    q.set(0, "Call");
    q.set(1, "home");
    q.set(2, "line one");
    fx.ws.update(cx, |w, cx| w.quick_capture_hide(&q, cx));
    assert!(fx.draft_path().exists());
    let r = fx.ws.update(cx, |w, cx| w.quick_capture_reopen(env(), cx)).expect("a draft to restore");
    assert_eq!(r.template_key(), "w");
    let vals: Vec<&str> = r.fields().iter().map(|f| f.value.as_str()).collect();
    assert_eq!(vals, ["Call", "home", "line one"]);
    // nothing in the draft: nothing to restore
    std::fs::remove_file(fx.draft_path()).unwrap(); // gate: allowed
    assert!(fx.ws.update(cx, |w, cx| w.quick_capture_reopen(env(), cx)).is_none());
}

#[gpui_kit::test]
fn one_line_mode_files_on_enter_and_tab_reveals(cx: &mut TestAppContext) {
    let fx = build(cx, &[("w", "* %?\n")]);
    let template = fx.ws.read_with(cx, |w, _| w.settings().capture_templates[0].clone());
    let mut q = QuickCapture::one_line(template, env());
    assert_eq!(q.mode(), Mode::OneLine);
    assert!(q.enter_files());
    q.type_line("pay rent");
    q.tab();
    assert_eq!(q.mode(), Mode::Full);
    assert!(!q.enter_files());
    assert_eq!(fx.ws.update(cx, |w, cx| w.quick_capture_text(&q, cx)).unwrap(), "* pay rent\n");
}

#[test]
fn hotkey_comes_from_en_ext_and_empty_registers_nothing() {
    let mut s = en_app::settings::Settings::default();
    assert_eq!(s.quick_capture_key, en_ext::default_quick_capture_key());
    assert_eq!(en_app::quick_capture::hotkey_to_register(&s).as_deref(), Some(en_ext::default_quick_capture_key()));
    s.quick_capture_key = String::new();
    assert_eq!(en_app::quick_capture::hotkey_to_register(&s), None);
    assert!(en_ext::check_global_key("ctrl-alt-space").is_ok());
    assert!(en_ext::check_global_key("ctrl-space-").is_err());
}
