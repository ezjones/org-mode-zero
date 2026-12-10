use en_app::assets::assets;
use en_app::folder_styles::{FolderStyles, Stored};
use en_app::item_style::{
    icon_by_id, parse_color, resolve_color, style_of, ItemColor, Swatch, ICONS, SWATCHES,
};
use en_app::{doom, theme};
use gpui_kit::{rgb, AssetSource, Hsla};
use std::collections::HashSet;
use std::path::Path;

fn col(v: u32) -> Hsla {
    rgb(v).into()
}

#[test]
fn every_icon_loads() {
    assert_eq!(ICONS.len(), 40);
    let ids: HashSet<_> = ICONS.iter().map(|d| d.id).collect();
    assert_eq!(ids.len(), 40);
    for def in ICONS {
        assert_eq!(icon_by_id(def.id), Some(def));
        let bytes = assets().load(&def.icon.path()).unwrap().unwrap_or_else(|| panic!("{}", def.id));
        assert!(bytes.starts_with(b"<svg"), "{}", def.id);
    }
}

#[test]
fn unknown_values_fall_back() {
    assert_eq!(style_of(Some("nope"), Some("chartreuse")), None);
    assert_eq!(style_of(Some("scroll"), Some("#12345g")).unwrap().color, None);
    assert_eq!(parse_color("#1A2b3C"), Some(ItemColor::Hex(0x1a2b3c)));
    assert_eq!(parse_color("Red"), Some(ItemColor::Swatch(Swatch::Red)));
    assert_eq!(parse_color("#abc"), None);
}

#[test]
fn swatches_follow_theme() {
    assert_eq!(SWATCHES.len(), 9);
    for id in ["doom-one-light", "doom-molokai"] {
        let t = doom::theme(id).unwrap();
        let p = theme::palette_of(t);
        let pal = &t.pal;
        let want = [
            (Swatch::Red, pal.red),
            (Swatch::Orange, pal.orange),
            (Swatch::Yellow, pal.yellow),
            (Swatch::Green, pal.green),
            (Swatch::Teal, pal.teal),
            (Swatch::Blue, pal.blue),
            (Swatch::Purple, pal.violet),
            (Swatch::Pink, pal.magenta),
            (Swatch::Gray, pal.fg_alt),
        ];
        for (s, v) in want {
            assert_eq!(resolve_color(ItemColor::Swatch(s), &p), col(v), "{id} {}", s.name());
        }
        assert_eq!(resolve_color(ItemColor::Hex(0x112233), &p), col(0x112233));
    }
}

fn stored(icon: &str) -> Stored {
    Stored { icon: Some(icon.into()), color: None }
}

#[test]
fn folder_styles_roundtrip() {
    let mut s = FolderStyles::default();
    s.set(Path::new("/r"), Path::new("notes/sub"), Some(stored("star")));
    s.set(Path::new("/r"), Path::new("x"), Some(Stored { icon: None, color: Some("red".into()) }));
    assert_eq!(FolderStyles::from_json(&s.to_json()), s);
    assert_eq!(FolderStyles::from_json("{bad"), FolderStyles::default());
}

#[test]
fn folder_styles_keyed_per_root() {
    let mut s = FolderStyles::default();
    s.set(Path::new("/a"), Path::new("notes"), Some(stored("star")));
    assert!(s.get(Path::new("/a"), Path::new("notes")).is_some());
    assert_eq!(s.get(Path::new("/b"), Path::new("notes")), None);
    s.set(Path::new("/a"), Path::new("notes"), Some(Stored { icon: None, color: None }));
    assert_eq!(s.get(Path::new("/a"), Path::new("notes")), None);
}

#[test]
fn folder_styles_retarget_carries_descendants() {
    let r = Path::new("/r");
    let mut s = FolderStyles::default();
    for p in ["notes", "notes/sub", "notesy"] {
        s.set(r, Path::new(p), Some(stored("star")));
    }
    s.retarget(r, Path::new("notes"), Path::new("work/notes"));
    assert!(s.get(r, Path::new("work/notes")).is_some());
    assert!(s.get(r, Path::new("work/notes/sub")).is_some());
    assert_eq!(s.get(r, Path::new("notes")), None);
    assert_eq!(s.get(r, Path::new("notes/sub")), None);
    assert!(s.get(r, Path::new("notesy")).is_some());
}

mod display {
    use en_app::folder_styles::{FolderStyles, Stored, FOLDER_STYLES_FILE};
    use en_app::item_style::{ItemColor, Swatch};
    use en_app::sidebar_rows::RowKind;
    use en_app::workspace::{Args, Workspace};
    use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
    use std::path::Path;

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
        std::fs::write(path, text).unwrap(); // gate: allowed
    }

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, tempfile::TempDir, tempfile::TempDir) {
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        put(&root.path().join("a.org"), ":PROPERTIES:\n:ICON: scroll\n:COLOR: blue\n:END:\n* H\n:PROPERTIES:\n:ICON: star\n:END:\n** H2\n");
        put(&root.path().join("b.org"), "* H\n");
        put(&root.path().join("proj/c.org"), "* C\n");
        let mut fs = FolderStyles::default();
        fs.set(root.path(), Path::new("proj"), Some(Stored { icon: Some("star".into()), color: None }));
        put(&data.path().join(FOLDER_STYLES_FILE), &fs.to_json());
        cx.update(|cx| {
            en_app::init(cx);
            en_app::bind_keys(cx);
        });
        let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), files: vec![], ..Default::default() };
        let (win, ws) = cx
            .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
            .expect("open window");
        cx.run_until_parked();
        (win, ws, root, data)
    }

    #[gpui_kit::test]
    fn sidebar_row_shows_style(cx: &mut TestAppContext) {
        let (_win, ws, _r, _d) = open(cx);
        ws.update(cx, |w, cx| w.expand_all(cx));
        cx.executor().advance_clock(std::time::Duration::from_millis(en_app::fold_anim::DURATION_MS + 50));
        cx.run_until_parked();
        let rows = ws.read_with(cx, |w, _| w.sidebar_rows().to_vec());
        let by = |label: &str| rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("{label}")).style;
        let a = by("a.org").expect("a styled");
        assert_eq!(a.icon.unwrap().id, "scroll");
        assert_eq!(a.color, Some(ItemColor::Swatch(Swatch::Blue)));
        assert_eq!(by("b.org"), None);
        assert_eq!(by("proj").expect("proj styled").icon.unwrap().id, "star");
        // Headings carry their own style only: `H` has an icon, its child `H2` inherits nothing.
        let heads: Vec<_> = rows.iter().filter(|r| matches!(r.kind, RowKind::Heading { .. })).collect();
        assert!(heads.iter().filter(|r| r.label != "H").all(|r| r.style.is_none()));
        let h = heads.iter().find(|r| r.label == "H").expect("H row");
        assert_eq!(h.style.unwrap().icon.unwrap().id, "star");
    }

    #[gpui_kit::test]
    fn tab_shows_style(cx: &mut TestAppContext) {
        let (win, ws, root, _d) = open(cx);
        let a = root.path().join("a.org");
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&a, window, cx))).unwrap();
        cx.run_until_parked();
        let (ts, row) = ws.read_with(cx, |w, _| {
            (w.tab_style(&a), w.sidebar_rows().iter().find(|r| r.label == "a.org").unwrap().style)
        });
        assert_eq!(ts, row);
        assert_eq!(ts.unwrap().icon.unwrap().id, "scroll");
        assert_eq!(ws.read_with(cx, |w, _| w.tab_style(&root.path().join("b.org"))), None);
    }
}
