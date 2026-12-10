use org_core::Defaults;
use org_index::*;
use std::path::Path;

fn opts(root: &Path) -> IndexOptions {
    IndexOptions { root: root.to_path_buf(), cache_dir: None, defaults: Defaults::default(), plain_stamps: false }
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(p, bytes).unwrap(); // gate: allowed
}

#[test]
fn ignore_rules() {
    for p in ["a.org", "notes/b.org"] {
        assert!(is_indexed_path(Path::new(p)));
    }
    for p in [".claude/x.org", "notes/.#b.org", "#b.org#", "b.org~", ".b.org.1-2.emacsnext-tmp", "b.md"] {
        assert!(!is_indexed_path(Path::new(p)), "{p}");
    }
}

#[test]
fn entries_ids_and_paths() {
    let e = file_entry(
        Path::new("n.org"),
        ":PROPERTIES:\n:ID: f1\n:END:\n#+title: Note\n#+filetags: :plants:\n* TODO A :x:\n:PROPERTIES:\n:ID: h1\n:END:\n** B\n",
        0,
        (0, 0),
        &Defaults::default(),
        false,
    );
    assert_eq!(e.file_id.as_deref(), Some("f1"));
    assert_eq!(e.title.as_deref(), Some("Note"));
    assert_eq!(e.filetags, ["plants"]);
    assert_eq!(e.headings[0].todo.as_deref(), Some("TODO"));
    assert_eq!(e.headings[0].title, "A");
    assert_eq!(e.headings[0].tags, ["x"]);
    assert_eq!(e.headings[0].id.as_deref(), Some("h1"));
    assert_eq!(e.headings[1].olpath, ["A", "B"]);
    assert_eq!(e.headings[1].level, 2);
    assert!(e.headings[1].offset > e.headings[0].offset);
}

#[test]
fn build_resolves_ids_records_duplicates_and_skips_non_utf8() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a.org", b"* One\n:PROPERTIES:\n:ID: x\n:END:\n");
    put(dir.path(), "b.org", b":PROPERTIES:\n:ID: y\n:END:\n* Two\n:PROPERTIES:\n:ID: x\n:END:\n");
    put(dir.path(), "bad.org", &[0xff, 0xfe]);
    put(dir.path(), ".hidden/c.org", b"* Hidden\n");
    let (idx, stats) = Index::build(&opts(dir.path())).unwrap();
    assert_eq!(stats.files, 2);
    assert_eq!(stats.parsed, 2);
    assert_eq!(stats.from_cache, 0);
    assert!(matches!(idx.skipped.get(Path::new("bad.org")), Some(Skipped::NotUtf8)));
    assert!(!idx.files.contains_key(Path::new(".hidden/c.org")));
    assert_eq!(idx.resolve_id("y").unwrap().offset, None);
    assert_eq!(idx.resolve_id("x").unwrap().rel_path, Path::new("a.org"));
    assert_eq!(idx.duplicate_ids["x"].len(), 2);
    assert!(!idx.duplicate_ids.contains_key("y"));
}

#[test]
fn refile_targets_include_file_tops() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a.org", b"* One\n** Two\n");
    let (idx, _) = Index::build(&opts(dir.path())).unwrap();
    let t = idx.refile_targets();
    assert_eq!(t.len(), 3);
    assert_eq!(t[0].0, Path::new("a.org"));
    assert!(t[0].1.is_none());
    assert_eq!(t[1].1.unwrap().title, "One");
    assert_eq!(t[2].1.unwrap().title, "Two");
}

#[cfg(unix)]
#[test]
fn non_utf8_path_is_skipped_not_panic() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "ok.org", b"* A\n");
    let name = std::ffi::OsStr::from_bytes(b"bad\xff.org");
    std::fs::write(dir.path().join(name), b"* B\n").unwrap(); // gate: allowed
    let (idx, stats) = Index::build(&opts(dir.path())).unwrap();
    assert_eq!(stats.files, 1);
    assert!(idx.skipped.values().any(|s| matches!(s, Skipped::Io(m) if m == "non-UTF-8 path")));
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    put(other.path(), "z.org", b"* Z\n");
    put(dir.path(), "a.org", b"* A\n");
    std::os::unix::fs::symlink(other.path(), dir.path().join("link")).unwrap(); // gate: allowed
    std::os::unix::fs::symlink(other.path().join("z.org"), dir.path().join("zl.org")).unwrap(); // gate: allowed
    let (idx, _) = Index::build(&opts(dir.path())).unwrap();
    assert_eq!(idx.files.keys().collect::<Vec<_>>(), [Path::new("a.org")]);
}

#[test]
fn index_set_entry() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a.org", b"* One
:PROPERTIES:
:ID: old
:END:
");
    let (mut idx, _) = Index::build(&opts(dir.path())).unwrap();
    assert!(idx.resolve_id("old").is_some());
    let text = "* One
* Two
:PROPERTIES:
:ID: new
:END:
";
    let e = file_entry(Path::new("a.org"), text, text.len() as u64, (1, 0), &Defaults::default(), false);
    idx.skipped.insert(Path::new("a.org").to_path_buf(), Skipped::NotUtf8);
    idx.set_entry(e);
    let titles: Vec<_> = idx.files[Path::new("a.org")].headings.iter().map(|h| h.title.as_str()).collect();
    assert_eq!(titles, ["One", "Two"]);
    assert!(idx.resolve_id("old").is_none());
    assert!(idx.resolve_id("new").is_some());
    assert!(!idx.skipped.contains_key(Path::new("a.org")));
    // update_file still re-reads the disk
    idx.update_file(Path::new("a.org"));
    assert_eq!(idx.files[Path::new("a.org")].headings.len(), 1);
    assert!(idx.resolve_id("old").is_some());
}

fn fe(text: &str) -> FileEntry {
    file_entry(Path::new("x.org"), text, 0, (0, 0), &Defaults::default(), true)
}

#[test]
fn file_entry_reads_icon_and_color() {
    let e = fe(":PROPERTIES:\n:ICON: scroll\n:COLOR: red\n:END:\n* H\n");
    assert_eq!((e.icon.as_deref(), e.color.as_deref()), (Some("scroll"), Some("red")));
}

#[test]
fn property_keyword_not_icon() {
    let e = fe("#+PROPERTY: ICON scroll\n* H\n");
    assert_eq!((e.icon, e.color), (None, None));
}

#[test]
fn heading_drawer_not_icon() {
    let e = fe("* H\n:PROPERTIES:\n:ICON: scroll\n:END:\n");
    assert_eq!((e.icon, e.color), (None, None));
}

#[test]
fn excerpt_keeps_prose_and_drops_markup() {
    let text = "#+TITLE: Notes\n:PROPERTIES:\n:ID: f1\n:END:\n# a comment\nIntro   text.\n\n\
        * TODO [#A] Head  line :t:x:\nSCHEDULED: <2026-12-01 Tue>\n:PROPERTIES:\n:ICON: scroll\n:END:\n\
        :LOGBOOK:\n- logged\n:END:\n#+begin_quote\n# kept in block\n#+end_quote\n\
        | a | b |\n|---+---|\n| c | d |\n#\n:FOO:\nlast\tline\n";
    let excerpt = "Intro text. Head line # kept in block | a | b | | c | d | :FOO: last line";
    assert_eq!(fe(text).excerpt, excerpt);
    let crlf = format!("\u{FEFF}{}", text.replace('\n', "\r\n"));
    assert_eq!(fe(&crlf).excerpt, excerpt);
}

#[test]
fn excerpt_cut_at_240_chars() {
    // 60 words and their spaces are 239 chars; the 240th would be a space, which is dropped.
    assert_eq!(fe(&"äöü\n".repeat(100)).excerpt, vec!["äöü"; 60].join(" "));
    assert_eq!(fe(&format!("* {}\n", "é€".repeat(300))).excerpt, "é€".repeat(120));
}

mod heading_style {
    use org_core::Defaults;
    use org_index::file_entry;
    use std::path::Path;

    fn entry(text: &str) -> org_index::FileEntry {
        file_entry(Path::new("a.org"), text, text.len() as u64, (0, 0), &Defaults::default(), false)
    }

    #[test]
    fn heading_entry_reads_icon_and_color() {
        let e = entry("* H\n:PROPERTIES:\n:ICON: star\n:COLOR: red\n:END:\n");
        assert_eq!(e.headings[0].icon.as_deref(), Some("star"));
        assert_eq!(e.headings[0].color.as_deref(), Some("red"));
    }

    #[test]
    fn heading_style_not_inherited() {
        let e = entry("* P\n:PROPERTIES:\n:ICON: star\n:END:\n** C\n");
        assert_eq!(e.headings[0].icon.as_deref(), Some("star"));
        assert_eq!(e.headings[1].icon, None);
        let e = entry(":PROPERTIES:\n:ICON: star\n:COLOR: red\n:END:\n* H\n");
        assert_eq!(e.headings[0].icon, None);
        assert_eq!(e.headings[0].color, None);
        assert_eq!(e.icon.as_deref(), Some("star"));
        let e = entry("* H\n:PROPERTIES:\n:ICON: star\n:END:\n");
        assert_eq!(e.icon, None);
    }
}
