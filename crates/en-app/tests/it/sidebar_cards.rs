//! The sidebar's cards view: the library column and the view toggle (#405).
use en_app::app_data::AppData;
use en_app::folder_styles::FolderStyles;
use en_app::library::{library_rows, place_files, Card, Place, WEEK_SECS};
use en_app::settings::{self, SidebarView};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{point, AnyWindowHandle, Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn put(path: &Path, text: &str, mtime: u64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    data: tempfile::TempDir,
}

impl Fx {
    fn saved(&self) -> settings::Settings {
        settings::load(&AppData::new(self.data.path().to_path_buf(), &[self.root.path()]).unwrap())
    }
    fn vcx(&self, cx: &TestAppContext) -> VisualTestContext {
        let v = VisualTestContext::from_window(self.win, cx);
        v.run_until_parked();
        v
    }
    fn run(&self, vcx: &mut VisualTestContext, id: &str) {
        self.ws.update_in(vcx, |w, window, cx| w.run_command(id, window, cx)).unwrap();
        vcx.run_until_parked();
    }
    fn files(&self, vcx: &VisualTestContext) -> Vec<String> {
        self.ws.read_with(vcx, |w, _| w.place_files().iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect())
    }
}

fn open(cx: &mut TestAppContext) -> Fx {
    open_with(cx, &["a/x.org", "a/sub/y.org", "b/z.org", "top.org"].map(|f| (f, "* H\n", 1_000)))
}

/// A workspace over these files: (relative path, text, mtime in seconds).
fn open_with(cx: &mut TestAppContext, files: &[(&str, &str, u64)]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for &(f, text, mtime) in files {
        put(&root.path().join(f), text, mtime);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    Fx { win, ws, root, data }
}

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let at = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
    vcx.simulate_click(at, Modifiers::none());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn toggle_switches_the_view_and_persists(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = fx.vcx(cx);
    assert!(vcx.debug_bounds("sidebar-row-0").is_some(), "tree is the default");
    assert!(vcx.debug_bounds("library-row-0").is_none());
    assert!(vcx.debug_bounds("sidebar-view-toggle").is_none(), "the library view is hidden for now: no button");
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    assert!(vcx.debug_bounds("sidebar-row-0").is_none(), "tree rows gone");
    assert!(vcx.debug_bounds("library-row-0").is_some());
    assert!(vcx.debug_bounds("card-file-0").is_some());
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.sidebar_view()), SidebarView::Cards);
    assert_eq!(fx.saved().sidebar_view, SidebarView::Tree, "while the view is hidden a saved `cards` loads as the tree");
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    assert!(vcx.debug_bounds("sidebar-row-0").is_some());
    assert!(vcx.debug_bounds("library-row-0").is_none());
    assert_eq!(fx.saved().sidebar_view, SidebarView::Tree);
}

#[gpui_kit::test]
fn selecting_a_folder_lists_only_its_own_files(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = fx.vcx(cx);
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    assert_eq!(fx.files(&vcx).len(), 4, "All");
    // Rows: All, Last 7 days, a, b.
    click(&mut vcx, "library-row-2");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.library_place().clone()), Place::Folder(PathBuf::from("a")));
    assert_eq!(fx.files(&vcx), ["a/x.org"], "not the subfolder's");
    // The chevron opens the folder in the tree's own open keys.
    click(&mut vcx, "library-chevron-2");
    assert!(fx.ws.read_with(&vcx, |w, _| w.sidebar_open().contains("dir:a")));
    click(&mut vcx, "library-row-3");
    assert_eq!(fx.files(&vcx), ["a/sub/y.org"]);
}

#[gpui_kit::test]
fn both_columns_resize_save_and_hide(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = fx.vcx(cx);
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    for (handle, dx) in [("library-resize", 30.0), ("cards-resize", 50.0)] {
        let c = vcx.debug_bounds(handle).unwrap_or_else(|| panic!("{handle} drawn")).center();
        let to = point(c.x + gpui_kit::px(dx), c.y);
        vcx.simulate_mouse_down(c, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        vcx.run_until_parked();
    }
    let s = fx.saved();
    assert_eq!((s.library_w, s.cards_w), (230.0, 330.0));
    fx.run(&mut vcx, "app::toggle_sidebar");
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    vcx.run_until_parked();
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("library").is_none() && vcx.debug_bounds("cards").is_none(), "hidden");
    fx.run(&mut vcx, "app::toggle_sidebar");
    fx.run(&mut vcx, "app::toggle_zen");
    assert!(vcx.debug_bounds("library").is_none() && vcx.debug_bounds("cards").is_none(), "zen");
}

fn entry(rel: &str, mtime: u64) -> (PathBuf, org_index::FileEntry) {
    let rel = PathBuf::from(rel);
    (rel.clone(), org_index::file_entry(&rel, "", 0, (mtime, 0), &org_core::Defaults::default(), false))
}

#[test]
fn last_seven_days_filters_by_mtime_newest_first() {
    let now = 10 * WEEK_SECS;
    let files: BTreeMap<_, _> =
        [entry("old.org", now - WEEK_SECS - 1), entry("edge.org", now - WEEK_SECS), entry("d/new.org", now - 5)].into();
    let names = |p: &Place| place_files(files.values(), p, now).iter().map(|f| f.rel_path.to_string_lossy().into_owned()).collect::<Vec<_>>();
    assert_eq!(names(&Place::Recent), ["d/new.org", "edge.org"]);
    assert_eq!(names(&Place::All), ["d/new.org", "edge.org", "old.org"]);
}

#[test]
fn library_has_all_recent_and_folder_rows_only() {
    let files: BTreeMap<_, _> = [entry("a/x.org", 1), entry("a/sub/y.org", 1), entry("top.org", 1)].into();
    let rows = |open: &BTreeSet<String>| {
        library_rows(files.values(), open, &FolderStyles::default(), Path::new("r"))
            .iter()
            .map(|r| (r.label.clone(), r.depth, r.has_children))
            .collect::<Vec<_>>()
    };
    let row = |l: &str, d: usize, c: bool| (l.to_string(), d, c);
    assert_eq!(rows(&BTreeSet::new()), [row("All", 0, false), row("Last 7 days", 0, false), row("a", 0, true)]);
    let open = BTreeSet::from(["dir:a".to_string()]);
    assert_eq!(rows(&open)[3..], [row("sub", 1, false)]);
}

const OLD: &str = "#+TITLE: Old Title\n#+FILETAGS: :work:home:\n* Heading\nbanana text\n";

/// The cards view over `new.org` (no title, no tags) and the older `old.org`.
fn cards_fx(cx: &mut TestAppContext) -> (Fx, VisualTestContext) {
    let fx = open_with(cx, &[("old.org", OLD, 1_000), ("new.org", "plain body\n", 2_000)]);
    let mut vcx = fx.vcx(cx);
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    (fx, vcx)
}

#[gpui_kit::test]
fn cards_show_title_excerpt_and_tags_newest_first(cx: &mut TestAppContext) {
    let (fx, mut vcx) = cards_fx(cx);
    let cards: Vec<Card> = fx.ws.read_with(&vcx, |w, _| (0..w.place_files().len()).filter_map(|ix| w.card(ix)).collect());
    let card = |rel: &str, title: &str, excerpt: &str, tags: &[&str]| Card {
        rel: rel.into(),
        title: title.into(),
        excerpt: excerpt.into(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
    };
    assert_eq!(cards, [card("new.org", "new", "plain body", &[]), card("old.org", "Old Title", "Heading banana text", &["work", "home"])]);
    assert!(vcx.debug_bounds("card-title-1").is_some() && vcx.debug_bounds("card-excerpt-1").is_some());
    assert!(vcx.debug_bounds("card-tag-1-1").is_some(), "both tags drawn");
    assert!(vcx.debug_bounds("sidebar-counts").is_none(), "no counts button in cards view");
}

#[gpui_kit::test]
fn clicking_a_card_opens_its_file(cx: &mut TestAppContext) {
    let (fx, mut vcx) = cards_fx(cx);
    // Anywhere on the card, here its excerpt.
    click(&mut vcx, "card-excerpt-1");
    let active = fx.ws.read_with(&vcx, |w, cx| w.active_path(cx));
    assert_eq!(active.and_then(|p| p.file_name().map(|n| n.to_owned())), Some("old.org".into()));
}

#[gpui_kit::test]
fn filter_box_filters_cards_by_title_excerpt_and_tag(cx: &mut TestAppContext) {
    let (fx, mut vcx) = cards_fx(cx);
    assert!(vcx.debug_bounds("sidebar-filter").is_some(), "the box is drawn in cards view");
    let input = fx.ws.read_with(&vcx, |w, _| w.filter_input().clone());
    for (typed, want) in [("BANANA", "old.org"), ("home", "old.org"), ("old ti", "old.org"), ("new", "new.org")] {
        vcx.update(|window, cx| {
            input.update(cx, |i, cx| i.set_value("", window, cx));
            input.read(cx).focus_handle(cx).focus(window, cx);
        });
        vcx.simulate_input(typed);
        vcx.run_until_parked();
        assert_eq!(fx.files(&vcx), [want], "{typed}");
    }
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(fx.files(&vcx).len(), 2, "escape clears");
}

#[gpui_kit::test]
fn the_open_files_card_is_selected(cx: &mut TestAppContext) {
    let (fx, mut vcx) = cards_fx(cx);
    let selected = |vcx: &VisualTestContext| fx.ws.read_with(vcx, |w, cx| w.selected_card(cx));
    assert_eq!(selected(&vcx), None);
    for (file, ix) in [("old.org", 1), ("new.org", 0)] {
        fx.ws.update_in(&mut vcx, |w, window, cx| w.open_file(Path::new(file), window, cx));
        vcx.run_until_parked();
        assert_eq!(selected(&vcx), Some(ix), "{file}");
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

#[gpui_kit::test]
fn last_seven_days_drops_a_file_as_time_passes(cx: &mut TestAppContext) {
    let now = unix_now();
    let day = WEEK_SECS / 7;
    let fx = open_with(cx, &[("fresh.org", "* H\n", now - day), ("aging.org", "* H\n", now - 6 * day)]);
    let mut vcx = fx.vcx(cx);
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    click(&mut vcx, "library-row-1");
    assert_eq!(fx.files(&vcx), ["fresh.org", "aging.org"]);
    // Nothing changed but the clock: two days on, aging.org is eight days old.
    let changed = fx.ws.update(&mut vcx, |w, cx| w.tick_library(now + 2 * day, cx));
    assert!(changed);
    assert_eq!(fx.files(&vcx), ["fresh.org"]);
}

#[gpui_kit::test]
fn a_tick_with_the_same_members_changes_nothing(cx: &mut TestAppContext) {
    let now = unix_now();
    let fx = open_with(cx, &[("fresh.org", "* H\n", now - 100)]);
    let mut vcx = fx.vcx(cx);
    fx.run(&mut vcx, "app::toggle_sidebar_view");
    click(&mut vcx, "library-row-1");
    let before = fx.files(&vcx);
    assert!(!fx.ws.update(&mut vcx, |w, cx| w.tick_library(now + 60, cx)));
    assert_eq!(fx.files(&vcx), before);
}
