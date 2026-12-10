//! Plan 7, Task 14: filters, the global TODO list, the match view and the dispatcher.
use en_app::agenda_view::{AgendaState, ViewId};
use en_app::minibuffer::MbRow;
use en_app::workspace::{Args, Workspace};
use en_editor::MotionEvent;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Date;
use org_index::{match_list, parse_match, todo_list, FileSet, Filter, RowKey, Span};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };
const A: &str = "#+TODO: TODO NEXT | DONE\n* TODO [#A] Write report :work:\nSCHEDULED: <2026-11-21 Sat>\n* NEXT Call mum :home:\nSCHEDULED: <2026-11-21 Sat>\n* TODO Buy milk :home:\nSCHEDULED: <2026-11-22 Sun>\n* DONE Old thing :work:\n* Plain heading :work:\n";
const B: &str = "* TODO Both tags :work:home:\n* TODO [#C] Low one\n";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
    events: Rc<RefCell<Vec<MotionEvent>>>,
    _sub: gpui_kit::Subscription,
}

fn build(cx: &mut TestAppContext, settings: Option<&str>) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A);
    put(&root.path().join("sub/b.org"), B);
    if let Some(s) = settings {
        put(&data.path().join("settings.json"), s);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
        w.set_preset(Preset::Emacs, cx);
    });
    let events: Rc<RefCell<Vec<MotionEvent>>> = Default::default();
    let log = events.clone();
    let sub = cx.update(|cx| cx.subscribe(&ws, move |_, ev: &MotionEvent, _| log.borrow_mut().push(ev.clone())));
    // A focused editor, so that the Workspace keys (C-c a, M-x) have somewhere to land.
    let (w2, ws2) = (win, ws.clone());
    cx.update_window(w2, |_, window, cx| ws2.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    Fx { win, ws, root, _data: data, events, _sub: sub }
}

impl Fx {
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn type_(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.win, text);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn mx(&self, cx: &mut TestAppContext, name: &str) {
        self.keys(cx, "alt-x");
        self.type_(cx, name);
        self.keys(cx, "enter");
    }
    fn week(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_agenda(ViewId::Agenda { start: TODAY, span: Span::Week }, window, cx))
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn state(&self, cx: &TestAppContext) -> AgendaState {
        self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).expect("an agenda tab")
    }
    fn titles(&self, cx: &TestAppContext) -> Vec<String> {
        self.state(cx).days.into_iter().flat_map(|d| d.rows.into_iter().map(|r| r.title)).collect()
    }
    fn keys_of(&self, cx: &TestAppContext) -> Vec<RowKey> {
        self.state(cx).days.into_iter().flat_map(|d| d.rows.into_iter().map(|r| r.key)).collect()
    }
    fn tab_titles(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.tab_titles(cx))
    }
    fn mb_cands(&self, cx: &TestAppContext) -> Vec<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("a minibuffer");
        mb.read_with(cx, |m, _| m.drawn_rows())
            .into_iter()
            .filter_map(|r| if let MbRow::Cand { text, .. } = r { Some(text) } else { None })
            .collect()
    }
    fn mb_open(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.minibuffer().is_some())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn changes(&self) -> Vec<(String, String)> {
        self.events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                MotionEvent::AgendaViewChanged { from, to } => Some((from.clone(), to.clone())),
                _ => None,
            })
            .collect()
    }
    fn disk(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.path().join(rel)).unwrap()
    }
    fn filter(&self, cx: &mut TestAppContext, m: &str) {
        self.keys(cx, "/");
        self.type_(cx, m);
        self.keys(cx, "enter");
    }
}

fn default_filter() -> Filter {
    Filter { only_todo: true, ..Filter::default() }
}

#[gpui_kit::test]
fn todo_list_view(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.mx(cx, "org-todo-list");
    let s = fx.state(cx);
    assert_eq!(s.view, ViewId::Todo);
    let expected: Vec<String> = fx
        .ws
        .read_with(cx, |w, _| todo_list(w.agenda_source(), &FileSet::default(), &default_filter()))
        .into_iter()
        .map(|r| r.title)
        .collect();
    assert_eq!(expected.len(), 5, "{expected:?}");
    assert_eq!(fx.titles(cx), expected);
    assert_eq!(fx.titles(cx)[0], "Write report", "priority A first");
    assert!(!fx.titles(cx).contains(&"Old thing".to_string()));
    assert!(!fx.titles(cx).contains(&"Plain heading".to_string()));
    assert_eq!(s.message, None);
    assert!(fx.tab_titles(cx).iter().any(|t| t.contains("(5)")), "{:?}", fx.tab_titles(cx));
}

#[gpui_kit::test]
fn filter_prompt(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.week(cx);
    fx.keys(cx, "/");
    assert!(fx.mb_open(cx));
    fx.type_(cx, "+work-home");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.titles(cx), vec!["Write report".to_string()]);
    assert_eq!(fx.state(cx).filter.as_deref(), Some("+work-home"));
    // The filter survives f and b.
    fx.keys(cx, "f");
    assert_eq!(fx.state(cx).filter.as_deref(), Some("+work-home"));
    assert!(fx.titles(cx).is_empty());
    fx.keys(cx, "b");
    assert_eq!(fx.titles(cx), vec!["Write report".to_string()]);
    // An invalid match echoes Org's wording from parse_match and keeps the prompt.
    fx.keys(cx, "/");
    fx.type_(cx, "+");
    fx.keys(cx, "enter");
    assert!(fx.mb_open(cx));
    assert_eq!(fx.echo(cx), Some(parse_match("+").unwrap_err()));
    assert_eq!(fx.titles(cx), vec!["Write report".to_string()], "the old filter stays");
    fx.keys(cx, "escape");
    assert!(!fx.mb_open(cx));
    // A clears the filter.
    fx.keys(cx, "\\");
    assert_eq!(fx.state(cx).filter, None);
    assert_eq!(fx.titles(cx).len(), 3);
}

#[gpui_kit::test]
fn keyword_and_priority_filters(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.mx(cx, "org-todo-list");
    fx.filter(cx, "TODO=\"NEXT\"");
    assert_eq!(fx.titles(cx), vec!["Call mum".to_string()]);
    fx.filter(cx, "PRIORITY=\"A\"");
    assert_eq!(fx.titles(cx), vec!["Write report".to_string()]);
    fx.keys(cx, "\\");
    assert_eq!(fx.titles(cx).len(), 5);
}

#[gpui_kit::test]
fn tags_view(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.mx(cx, "org-tags-view");
    assert!(fx.mb_open(cx), "it prompts for a match");
    fx.type_(cx, "work");
    fx.keys(cx, "enter");
    let s = fx.state(cx);
    assert_eq!(s.view, ViewId::Match("work".into()));
    assert_eq!(s.view.as_string(), "match:work");
    let expected: Vec<String> = fx
        .ws
        .read_with(cx, |w, _| match_list(w.agenda_source(), &FileSet::default(), &parse_match("work").unwrap()))
        .into_iter()
        .map(|r| r.title)
        .collect();
    assert_eq!(fx.titles(cx), expected);
    for t in ["Write report", "Old thing", "Plain heading", "Both tags"] {
        assert!(expected.iter().any(|x| x == t), "{t} in {expected:?}");
    }
    assert!(!expected.iter().any(|x| x == "Buy milk"));
}

#[gpui_kit::test]
fn dispatcher_when_default_empty(cx: &mut TestAppContext) {
    let fx = build(cx, Some(r#"{"agenda_default": ""}"#));
    fx.keys(cx, "ctrl-c a");
    assert!(fx.mb_open(cx));
    let cands = fx.mb_cands(cx);
    for k in ["a", "t", "m"] {
        assert!(cands.iter().any(|c| c == k), "{k} in {cands:?}");
    }
    fx.type_(cx, "t");
    fx.keys(cx, "enter");
    assert!(!fx.mb_open(cx));
    assert_eq!(fx.state(cx).view, ViewId::Todo);
}

#[gpui_kit::test]
fn change_state_in_list(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    fx.mx(cx, "org-todo-list");
    assert_eq!(fx.titles(cx)[0], "Write report");
    fx.keys(cx, "t");
    assert_eq!(fx.titles(cx).len(), 5, "TODO -> NEXT keeps the row");
    fx.keys(cx, "t");
    // a.org is open: the buffer changed at once, and autosave writes it 2 s later.
    let text = ed.read_with(cx, |e, cx| e.text(cx).to_string());
    assert!(text.contains("* DONE [#A] Write report"), "{text}");
    cx.executor().advance_clock(Duration::from_millis(2500));
    cx.run_until_parked();
    assert!(fx.disk("a.org").contains("* DONE [#A] Write report"), "{}", fx.disk("a.org"));
    assert!(!fx.titles(cx).contains(&"Write report".to_string()), "a done row leaves the list");
    assert_eq!(fx.titles(cx).len(), 4);
}

#[gpui_kit::test]
fn view_switch_events(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.week(cx);
    let seen: Rc<RefCell<Vec<(String, String, String)>>> = Default::default();
    let (log, ws) = (seen.clone(), fx.ws.clone());
    let _sub = cx.update(|cx| {
        cx.subscribe(&fx.ws, move |_, ev: &MotionEvent, cx| {
            if let MotionEvent::AgendaViewChanged { from, to } = ev {
                let shown = ws.read(cx).agenda_state(cx).expect("tab").view.as_string();
                log.borrow_mut().push((from.clone(), to.clone(), shown));
            }
        })
    });
    fx.mx(cx, "org-todo-list");
    fx.mx(cx, "org-tags-view");
    fx.type_(cx, "home");
    fx.keys(cx, "enter");
    let w = "agenda:2026-11-21:week".to_string();
    assert_eq!(
        *seen.borrow(),
        vec![
            (w.clone(), "todo".to_string(), "todo".to_string()),
            ("todo".to_string(), "match:home".to_string(), "match:home".to_string()),
        ]
    );
    assert_eq!(fx.changes(), vec![(w, "todo".into()), ("todo".into(), "match:home".into())]);
    assert_eq!(fx.tab_titles(cx).iter().filter(|t| t.contains("Agenda") || t.contains("TODO") || t.contains("home")).count(), 1);
}

#[gpui_kit::test]
fn filter_changes_rows_state_first(cx: &mut TestAppContext) {
    let fx = build(cx, None);
    fx.week(cx);
    let before = fx.keys_of(cx);
    assert!(before.len() >= 3);
    fx.filter(cx, "+home");
    let after = fx.keys_of(cx);
    assert_eq!(after.len(), 2, "{:?}", fx.titles(cx));
    assert!(after.iter().all(|k| before.contains(k)), "keys are unchanged");
    assert_eq!(fx.titles(cx), vec!["Call mum".to_string(), "Buy milk".to_string()]);
    assert_eq!(fx.state(cx).filter.as_deref(), Some("+home"));
}
