use org_core::Defaults;
use org_index::*;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(p, bytes).unwrap(); // gate: allowed
}

fn entry(rel: &str, text: &str, plain: bool) -> FileEntry {
    file_entry(Path::new(rel), text, text.len() as u64, (1, 0), &Defaults::default(), plain)
}

fn opts(root: &Path, cache: Option<&Path>, plain_stamps: bool) -> IndexOptions {
    IndexOptions {
        root: root.to_path_buf(),
        cache_dir: cache.map(|c| c.to_path_buf()),
        defaults: Defaults::default(),
        plain_stamps,
    }
}

#[test]
fn entry_has_planning() {
    let e = entry(
        "a.org",
        "* TODO a\nSCHEDULED: <2026-11-23 Mon 09:30 +1w -2d> DEADLINE: <2026-11-30 Mon> CLOSED: [2026-11-20 Fri 10:00]\n* b\n",
        false,
    );
    let h = &e.headings[0];
    let s = h.scheduled.as_ref().expect("scheduled");
    assert_eq!((s.date, s.time, s.active), ((2026, 11, 23), Some((9, 30)), true));
    assert_eq!(s.repeater, Some((0, 1, 2)));
    assert_eq!(s.warning, Some((false, 2, 1)));
    assert_eq!(h.deadline.as_ref().unwrap().date, (2026, 11, 30));
    let c = h.closed.as_ref().unwrap();
    assert_eq!((c.date, c.active), ((2026, 11, 20), false));
    let b = &e.headings[1];
    assert!(b.scheduled.is_none() && b.deadline.is_none() && b.closed.is_none());
}

#[test]
fn entry_priority_and_done() {
    let e = entry("a.org", "* TODO [#A] x\n* DONE y\n* z\n", false);
    assert_eq!((e.headings[0].priority, e.headings[0].done), (Some('A'), false));
    assert_eq!((e.headings[1].priority, e.headings[1].done), (None, true));
    assert_eq!((e.headings[2].priority, e.headings[2].done), (None, false));
    assert_eq!(e.done_words, ["DONE"]);
    assert_eq!(e.todo_words, ["TODO"]);

    let e = entry("a.org", "#+TODO: TODO NEXT | DONE CANCELLED\n* NEXT n\n* CANCELLED c\n* TODO t\n", false);
    assert!(!e.headings[0].done);
    assert!(e.headings[1].done);
    assert!(!e.headings[2].done);
    assert_eq!(e.done_words, ["DONE", "CANCELLED"]);
    assert_eq!(e.todo_words, ["TODO", "NEXT"]);
}

#[test]
fn entry_category() {
    let e = entry("sub/notes.org", "#+CATEGORY: home\n* a\n", false);
    assert_eq!(e.category, "home");
    let e = entry("sub/notes.org", "* a\n", false);
    assert_eq!(e.category, "notes");
}

fn dates(v: &[IxStamp]) -> Vec<(i32, u8, u8)> {
    v.iter().map(|s| s.date).collect()
}

#[test]
fn plain_stamps_found_in_section_only() {
    let text = "* TODO a <2026-11-22 Sun> title\nSCHEDULED: <2026-11-23 Mon>\nbody <2026-11-24 Tue>\n** child\nchild text <2026-11-25 Wed>\n";
    let e = entry("a.org", text, true);
    assert_eq!(dates(&e.headings[0].plain_stamps), [(2026, 11, 22), (2026, 11, 24)]);
    assert_eq!(dates(&e.headings[1].plain_stamps), [(2026, 11, 25)]);
    assert_eq!(e.headings[0].scheduled.as_ref().unwrap().date, (2026, 11, 23));
    // The offset is the stamp's byte offset in the document.
    let s = &e.headings[1].plain_stamps[0];
    assert_eq!(&text[s.offset..s.offset + 1], "<");
    assert_eq!(s.offset, text.find("<2026-11-25").unwrap());

    let e = entry("a.org", text, false);
    assert!(e.headings.iter().all(|h| h.plain_stamps.is_empty()));
    assert_eq!(e.headings[0].scheduled.as_ref().unwrap().date, (2026, 11, 23));
}

#[test]
fn ix_stamp_round_trips() {
    let t = org_core::parse_timestamp("<2026-11-23 Mon 09:30-10:45 .+2w -3d>", 7).unwrap();
    let ix = IxStamp::from(&t);
    assert_eq!(ix.offset, 7);
    assert_eq!(ix.repeater, Some((2, 2, 2)));
    assert_eq!(ix.warning, Some((false, 3, 1)));
    let back = ix.to_timestamp();
    assert_eq!((back.date, back.time, back.end_time, back.repeat, back.warn), (t.date, t.time, t.end_time, t.repeat, t.warn));
    assert_eq!(back.range.start, 7);
    let json = serde_json::to_string(&ix).unwrap();
    assert_eq!(serde_json::from_str::<IxStamp>(&json).unwrap(), ix);
}

#[test]
fn old_cache_rebuilt() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    put(root.path(), "a.org", b"* One\n");
    put(root.path(), "b.org", b"* Two\n");
    let o = opts(root.path(), Some(cache.path()), true);
    let (idx, _) = Index::open(&o).unwrap();
    idx.save_cache().unwrap();
    let (_, s) = Index::open(&o).unwrap();
    assert_eq!((s.parsed, s.from_cache), (0, 2), "a current cache is read");
    // Rewrite the cache with the previous version number.
    let f = std::fs::read_dir(cache.path()).unwrap().next().unwrap().unwrap().path();
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    let ver = v["version"].as_u64().unwrap();
    v["version"] = (ver - 1).into();
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap(); // gate: allowed
    let (_, s) = Index::open(&o).unwrap();
    assert_eq!((s.parsed, s.from_cache), (2, 0));
    // A cache with no "plain_stamps" in its header is not read either.
    idx.save_cache().unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert!(v.as_object_mut().unwrap().remove("plain_stamps").is_some(), "the header records plain_stamps");
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap(); // gate: allowed
    let (_, s) = Index::open(&o).unwrap();
    assert_eq!((s.parsed, s.from_cache), (2, 0));
}

#[test]
fn plain_stamps_toggle_rebuilds() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    put(root.path(), "a.org", b"* One <2026-11-22 Sun>\n");
    put(root.path(), "b.org", b"* Two\nbody <2026-11-23 Mon>\n");
    let off = opts(root.path(), Some(cache.path()), false);
    let on = opts(root.path(), Some(cache.path()), true);

    let (idx, _) = Index::open(&off).unwrap();
    assert!(!idx.plain_stamps);
    idx.save_cache().unwrap();
    let (idx, s) = Index::open(&on).unwrap();
    assert!(idx.plain_stamps);
    assert_eq!((s.parsed, s.from_cache), (2, 0), "off -> on is not reused");
    assert_eq!(dates(&idx.files[Path::new("a.org")].headings[0].plain_stamps), [(2026, 11, 22)]);
    assert_eq!(dates(&idx.files[Path::new("b.org")].headings[0].plain_stamps), [(2026, 11, 23)]);
    idx.save_cache().unwrap();
    let (_, s) = Index::open(&on).unwrap();
    assert_eq!((s.parsed, s.from_cache), (0, 2), "same setting is reused");

    let (idx, s) = Index::open(&off).unwrap();
    assert_eq!((s.parsed, s.from_cache), (2, 0), "on -> off is not reused");
    assert!(idx.files.values().all(|f| f.headings.iter().all(|h| h.plain_stamps.is_empty())));
}

#[test]
fn entry_round_trips_cache() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    put(
        root.path(),
        "a.org",
        b"#+CATEGORY: c\n#+TODO: TODO NEXT | DONE\n* NEXT [#B] a <2026-11-22 Sun +1d>\nSCHEDULED: <2026-11-23 Mon 09:00-10:00 ++1w -2d> DEADLINE: <2026-11-30 Mon>\n* DONE b\nCLOSED: [2026-11-20 Fri 10:00]\n",
    );
    let o = opts(root.path(), Some(cache.path()), true);
    let (idx, _) = Index::open(&o).unwrap();
    idx.save_cache().unwrap();
    let (idx2, s) = Index::open(&o).unwrap();
    assert_eq!(s.from_cache, 1);
    assert_eq!(idx2.files, idx.files);
    let e = &idx2.files[Path::new("a.org")];
    assert_eq!(e.category, "c");
    assert_eq!(e.headings[0].priority, Some('B'));
    assert!(e.headings[0].scheduled.is_some() && e.headings[0].deadline.is_some());
    assert_eq!(e.headings[0].plain_stamps.len(), 1);
    assert!(e.headings[1].done && e.headings[1].closed.is_some());
}

#[test]
fn source_tracks_index() {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "a.org", b"#+FILETAGS: :ft:\n#+CATEGORY: cat\n* TODO [#A] A :x:\nSCHEDULED: <2026-11-23 Mon>\n** B :y:\n*** C\n* D\n");
    put(root.path(), "b.org", b"* E <2026-11-24 Tue>\n* F\n");
    let (idx, _) = Index::build(&opts(root.path(), None, true)).unwrap();
    let src = AgendaSource::build(&idx);
    assert_eq!(src.files.len(), 2);
    let a = &src.files[Path::new("a.org")];
    assert_eq!((a.category.as_str(), a.headings.len()), ("cat", 4));
    let tags = |i: usize| a.headings[i].tags.clone();
    assert_eq!(tags(0), ["ft", "x"]);
    assert_eq!(tags(1), ["ft", "x", "y"]);
    assert_eq!(tags(2), ["ft", "x", "y"]);
    assert_eq!(tags(3), ["ft"]);
    assert_eq!(a.headings[0].olpath.to_vec(), ["A"]);
    assert_eq!(a.headings[2].olpath.to_vec(), ["A", "B", "C"]);
    assert_eq!((a.headings[0].keyword.as_deref(), a.headings[0].priority, a.headings[0].level), (Some("TODO"), Some('A'), 1));
    assert_eq!(a.planned.to_vec(), [0]);
    let b = &src.files[Path::new("b.org")];
    assert_eq!(b.planned.to_vec(), [0], "a plain stamp counts as planned");
    assert_eq!(src.planned, 2);

    // One file edited: only its Arc changes.
    let edited = entry("a.org", "* TODO changed\n", true);
    let src2 = src.with_file(&edited);
    assert!(!Arc::ptr_eq(&src.files[Path::new("a.org")], &src2.files[Path::new("a.org")]));
    assert!(Arc::ptr_eq(&src.files[Path::new("b.org")], &src2.files[Path::new("b.org")]));
    assert_eq!(src2.files[Path::new("a.org")].headings.len(), 1);
    assert_eq!(src2.planned, 1);
    assert_eq!(src.planned, 2, "the old snapshot is untouched");

    let src3 = src2.without(Path::new("b.org"));
    assert_eq!(src3.files.len(), 1);
    assert_eq!(src3.planned, 0);
    assert_eq!(src2.files.len(), 2);
}

#[test]
#[ignore = "release only: cargo test --release -p org-index --test entry_agenda -- --ignored --nocapture"]
fn index_time_budget() {
    let root = tempfile::tempdir().unwrap();
    // Corpus-sized: 300 journal files of ~100 KB, a planning line under every heading and a stamp under every fifth.
    for i in 0..300u64 {
        let mut out = String::new();
        let mut n = 0;
        for line in org_fixtures::journal(100_000, i).lines() {
            out.push_str(line);
            out.push('\n');
            if line.starts_with('*') {
                n += 1;
                out.push_str("SCHEDULED: <2026-11-23 Mon +1w>\n");
                if n % 5 == 0 {
                    out.push_str("see <2026-11-24 Tue> here\n");
                }
            }
        }
        put(root.path(), &format!("f{i:03}.org"), out.as_bytes());
    }
    let best = |plain: bool| {
        (0..3)
            .map(|_| {
                let t = Instant::now();
                let (idx, _) = Index::build(&opts(root.path(), None, plain)).unwrap();
                let d = t.elapsed();
                assert_eq!(idx.plain_stamps, plain);
                d
            })
            .min()
            .unwrap()
    };
    let _ = best(false); // warm the page cache
    let without = best(false);
    let with = best(true);
    let ratio = with.as_secs_f64() / without.as_secs_f64();
    println!("index_time_budget: without plain_stamps {without:?}, with {with:?}, ratio {ratio:.3}");
    assert!(ratio < 1.25, "plain_stamps costs {:.1}%", (ratio - 1.0) * 100.0);
}
