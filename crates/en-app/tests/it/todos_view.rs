//! Issue #422: the TODOs view's filter column, grouping and DONE switch (view model, not pixels).
use en_app::agenda_view::ViewId;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_index::GroupBy;
use std::path::Path;
use std::rc::Rc;

const A: &str = "#+TODO: TODO NEXT | DONE\n* TODO [#A] Write report :work:\n* NEXT Call mum :home:\n* TODO Buy milk :home:\n* DONE Old thing :work:\n";
const B: &str = "* TODO Both tags :work:home:\n* TODO [#C] Low one\n";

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

fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A);
    put(&root.path().join("sub/b.org"), B);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws): (AnyWindowHandle, _) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, _| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
    });
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Todo, window, cx))).unwrap();
    cx.run_until_parked();
    Fx { win, ws, _root: root, _data: data }
}

impl Fx {
    fn titles(&self, cx: &TestAppContext) -> Vec<String> {
        let mut t: Vec<String> = self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).unwrap().days.into_iter().flat_map(|d| d.rows.into_iter().map(|r| r.title)).collect();
        t.sort();
        t
    }
    fn edit(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut en_app::agenda_todos::TodoUi)) {
        self.ws.update(cx, |w, cx| w.todo_edit(cx, f));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn state_and_tag_filter_narrows_rows(cx: &mut TestAppContext) {
    let fx = build(cx);
    assert_eq!(fx.titles(cx), ["Both tags", "Buy milk", "Call mum", "Low one", "Write report"]);
    fx.edit(cx, |u| {
        u.keywords.push("TODO".into());
        u.all_tags.push("home".into());
    });
    assert_eq!(fx.titles(cx), ["Both tags", "Buy milk"]);
}

#[gpui_kit::test]
fn group_by_tag_puts_a_two_tag_item_in_both_groups(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.edit(cx, |u| u.group = GroupBy::Tag);
    let m = fx.ws.read_with(cx, |w, cx| w.todo_model(cx)).expect("a model");
    let in_group = |g: &str| m.groups.iter().find(|(n, _)| n == g).map(|(_, r)| r.iter().map(|r| r.title.clone()).collect::<Vec<_>>()).unwrap_or_default();
    assert!(in_group("work").contains(&"Both tags".to_string()));
    assert!(in_group("home").contains(&"Both tags".to_string()));
    assert!(in_group("untagged").contains(&"Low one".to_string()));
}

#[gpui_kit::test]
fn done_is_hidden_unless_shown(cx: &mut TestAppContext) {
    let fx = build(cx);
    assert!(!fx.titles(cx).contains(&"Old thing".to_string()));
    let m = fx.ws.read_with(cx, |w, cx| w.todo_model(cx)).unwrap();
    assert_eq!(m.facets.states.get("DONE"), Some(&1), "the chip still counts DONE");
    fx.edit(cx, |u| u.show_done = true);
    assert!(fx.titles(cx).contains(&"Old thing".to_string()));
}

impl Fx {
    /// A real click on the element with this debug selector.
    fn click(&self, cx: &mut TestAppContext, sel: String) {
        let sel: &'static str = Box::leak(sel.into_boxed_str());
        let mut vcx = gpui_kit::VisualTestContext::from_window(self.win, cx);
        vcx.run_until_parked();
        let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} not drawn"));
        vcx.simulate_click(b.center(), gpui_kit::Modifiers::none());
        vcx.run_until_parked();
    }
    fn ui(&self, cx: &TestAppContext) -> en_app::agenda_todos::TodoUi {
        self.ws.read_with(cx, |w, cx| w.todo_ui(cx)).expect("the agenda tab")
    }
    fn selected(&self, cx: &TestAppContext) -> Option<org_index::RowKey> {
        self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).unwrap().selected
    }
    /// Nothing focused: the next click has to bring the focus to the agenda itself.
    fn blur(&self, cx: &mut TestAppContext) {
        cx.update_window(self.win, |_, window, cx| window.blur(cx)).unwrap();
    }
    /// The agenda's `n` moves the selection.
    fn assert_agenda_keys(&self, cx: &mut TestAppContext) {
        let before = self.selected(cx);
        cx.simulate_keystrokes(self.win, "n");
        cx.run_until_parked();
        assert_ne!(self.selected(cx), before, "an agenda key still works after the click");
    }
}

#[gpui_kit::test]
fn agenda_todos_chip_and_group_clicks_filter_and_keep_agenda_keys_working(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.blur(cx);
    fx.click(cx, "todo-state:NEXT".into());
    assert_eq!(fx.ui(cx).keywords, ["NEXT"]);
    assert_eq!(fx.titles(cx), ["Call mum"]);
    fx.click(cx, "todo-state:NEXT".into());
    assert!(fx.ui(cx).keywords.is_empty(), "a second click takes the filter off");
    fx.blur(cx);
    fx.click(cx, "todo-group:Tag".into());
    assert_eq!(fx.ui(cx).group, GroupBy::Tag);
    fx.assert_agenda_keys(cx);
}

#[gpui_kit::test]
fn agenda_todos_checkbox_click_ticks_without_selecting_and_bulk_clear_unticks(cx: &mut TestAppContext) {
    let fx = build(cx);
    let key = fx.ws.read_with(cx, |w, cx| w.todo_model(cx)).unwrap().flat()[1].key.clone();
    let before = fx.selected(cx);
    assert_ne!(before.as_ref(), Some(&key));
    fx.blur(cx);
    fx.click(cx, format!("todo-check:{}", en_app::agenda_view::row_id(&key)));
    assert_eq!(fx.ui(cx).checked, std::slice::from_ref(&key));
    assert_eq!(fx.selected(cx), before, "the checkbox click does not select the row");
    assert_eq!(std::fs::read_to_string(fx._root.path().join("a.org")).unwrap(), A);
    fx.assert_agenda_keys(cx);
    fx.blur(cx);
    fx.click(cx, "todo-bulk:clear".into());
    assert!(fx.ui(cx).checked.is_empty());
    fx.assert_agenda_keys(cx);
}
