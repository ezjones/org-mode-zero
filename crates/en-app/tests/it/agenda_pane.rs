//! Plan 10, Task 10: the live agenda pane.
use en_app::agenda_view::{AgendaState, ViewId};
use en_app::saving::{writes, LIVE_AGENDA_MS};
use en_app::workspace::{Args, Workspace};
use en_editor::{EditKind, OrgEditor};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Date;
use org_index::Span;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };
const A: &str = "* Task\n\n";
const PLAN: &str = "SCHEDULED: <2026-11-21 Sat>";

fn put(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// `a.org` is open; autosave is off, the preset is Emacs, today is `TODAY`.
fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A.as_bytes());
    put(&data.path().join("settings.json"), br#"{"autosave":false}"#);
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
    let fx = Fx { win: win.into(), ws, root, _data: data };
    cx.update_window(fx.win, |_, window, _| window.activate_window()).unwrap();
    fx.open("a.org", cx);
    fx
}

impl Fx {
    fn open(&self, n: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    /// `M-x agenda-pane`.
    fn agenda_pane(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("pane::agenda", window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    /// The agenda as an ordinary tab of the focused pane.
    fn agenda_tab(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_agenda(ViewId::Agenda { start: TODAY, span: Span::Week }, window, cx))
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn editor(&self, cx: &mut TestAppContext) -> Option<Entity<OrgEditor>> {
        self.ws.read_with(cx, |w, _| w.editor().cloned())
    }
    /// Types the planning line on the empty line under the heading, without letting any time pass.
    fn type_plan(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        let at = "* Task\n".len();
        ed.update(cx, |e, cx| e.apply(vec![org_core::Splice { from: at, to: at, insert: PLAN.into() }], at + PLAN.len(), EditKind::Yank, cx));
        cx.run_until_parked();
    }
    fn advance(&self, ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    fn titles(&self, cx: &mut TestAppContext) -> Vec<String> {
        let state: AgendaState = self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).expect("an agenda");
        state.days.into_iter().flat_map(|d| d.rows).map(|r| r.title).collect()
    }
    fn panes(&self, cx: &mut TestAppContext) -> usize {
        self.ws.read_with(cx, |w, cx| w.pane_count(cx))
    }
    fn layout(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, cx| w.layout_for_test(cx))
    }
    fn refreshes(&self, cx: &mut TestAppContext) -> usize {
        self.ws.read_with(cx, |w, _| w.live_refreshes())
    }
}

#[gpui_kit::test]
fn agenda_pane_opens_beside(cx: &mut TestAppContext) {
    let fx = build(cx);
    let a = fx.editor(cx).expect("a file view");
    assert_eq!(fx.layout(cx), "[a.org]");
    fx.agenda_pane(cx);
    assert_eq!(fx.panes(cx), 2);
    let layout = fx.layout(cx);
    assert!(layout.starts_with("row([a.org] [") && layout.to_lowercase().contains("agenda"), "{layout}");
    assert_eq!(fx.editor(cx), Some(a.clone()), "focus stays on the file");
    a.read_with(cx, |e, cx| assert_eq!(e.text(cx), A));

    // The second press goes to the agenda and creates nothing.
    fx.agenda_pane(cx);
    assert_eq!(fx.editor(cx), None, "the agenda has focus");
    assert_eq!(fx.layout(cx), layout);
}

#[gpui_kit::test]
fn agenda_updates_while_typing(cx: &mut TestAppContext) {
    let fx = build(cx);
    let a = fx.editor(cx).expect("a file view");
    fx.agenda_pane(cx);
    assert_eq!(fx.titles(cx), Vec::<String>::new());
    let before = writes();
    fx.type_plan(&a, cx);
    fx.advance(LIVE_AGENDA_MS, cx);
    assert_eq!(fx.titles(cx), ["Task"]);
    assert_eq!(std::fs::read(fx.root.path().join("a.org")).unwrap(), A.as_bytes());
    assert_eq!(writes(), before);
}

#[gpui_kit::test]
fn no_live_refresh_without_visible_agenda(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.agenda_tab(cx);
    fx.open("a.org", cx);
    let a = fx.editor(cx).expect("a file view");
    assert_eq!(fx.panes(cx), 1, "the agenda tab is behind the file");
    fx.type_plan(&a, cx);
    // Past the live delay, short of the idle one.
    fx.advance(LIVE_AGENDA_MS + 100, cx);
    assert_eq!(fx.refreshes(cx), 0);

    // The control: the same tab moved into its own pane is visible, and then the edit is followed.
    fx.agenda_pane(cx);
    assert_eq!(fx.panes(cx), 2);
    assert_eq!(fx.editor(cx), Some(a.clone()), "focus stays on the file");
    a.update(cx, |e, cx| {
        e.insert_at_point(" ", cx);
    });
    cx.run_until_parked();
    fx.advance(LIVE_AGENDA_MS, cx);
    assert_eq!(fx.refreshes(cx), 1);
}
