use org_core::Defaults;
use org_index::*;
use std::path::Path;

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(p, bytes).unwrap(); // gate: allowed
}

fn setup() -> (tempfile::TempDir, tempfile::TempDir, IndexOptions) {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    put(root.path(), "a.org", b"* One\n:PROPERTIES:\n:ID: a1\n:END:\n");
    put(root.path(), "b.org", b"* Two\n");
    put(root.path(), "sub/c.org", b"* Three\n");
    let opts = IndexOptions {
        root: root.path().to_path_buf(),
        cache_dir: Some(cache.path().to_path_buf()),
        defaults: Defaults::default(),
        plain_stamps: false,
    };
    (root, cache, opts)
}

fn cache_file(cache: &Path) -> std::path::PathBuf {
    let mut it = std::fs::read_dir(cache).unwrap().map(|e| e.unwrap().path());
    let f = it.next().expect("a cache file");
    assert!(it.next().is_none(), "exactly one cache file, no temp leftovers");
    let name = f.file_name().unwrap().to_string_lossy().to_string();
    assert!(name.starts_with("index-") && name.ends_with(".json"), "{name}");
    f
}

#[test]
fn second_open_uses_cache() {
    let (_r, cache, opts) = setup();
    let (idx, s) = Index::open(&opts).unwrap();
    assert_eq!((s.files, s.parsed, s.from_cache), (3, 3, 0));
    idx.save_cache().unwrap();
    cache_file(cache.path());
    let (idx2, s2) = Index::open(&opts).unwrap();
    assert_eq!((s2.files, s2.parsed, s2.from_cache), (3, 0, 3));
    assert_eq!(idx2.files, idx.files);
    assert_eq!(idx2.resolve_id("a1").unwrap().rel_path, Path::new("a.org"));
}

#[test]
fn changed_file_is_reparsed() {
    let (r, _c, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    put(r.path(), "b.org", b"* Two changed\n** more\n");
    let (idx2, s) = Index::open(&opts).unwrap();
    assert_eq!((s.parsed, s.from_cache), (1, 2));
    assert_eq!(idx2.files[Path::new("b.org")].headings.len(), 2);
}

#[test]
fn refresh_stale_sees_add_change_remove() {
    let (r, _c, opts) = setup();
    let (mut idx, _) = Index::open(&opts).unwrap();
    // Size changes too (mtime granularity).
    put(r.path(), "a.org", b"* One\n:PROPERTIES:\n:ID: a2-new\n:END:\n** extra\n");
    put(r.path(), "new.org", b"* New\n");
    std::fs::remove_file(r.path().join("b.org")).unwrap(); // gate: allowed
    let st = idx.refresh_stale();
    assert_eq!(st, RefreshStats { changed: 1, added: 1, removed: 1 });
    assert!(idx.resolve_id("a1").is_none());
    assert_eq!(idx.resolve_id("a2-new").unwrap().rel_path, Path::new("a.org"));
    assert!(idx.files.contains_key(Path::new("new.org")));
    assert!(!idx.files.contains_key(Path::new("b.org")));
    assert_eq!(idx.refresh_stale(), RefreshStats { changed: 0, added: 0, removed: 0 });
}

#[test]
fn update_file_follows_one_path() {
    let (r, _c, opts) = setup();
    let (mut idx, _) = Index::open(&opts).unwrap();
    put(r.path(), "b.org", b"* Two\n:PROPERTIES:\n:ID: b9\n:END:\n");
    idx.update_file(Path::new("b.org"));
    assert_eq!(idx.resolve_id("b9").unwrap().rel_path, Path::new("b.org"));
    std::fs::remove_file(r.path().join("b.org")).unwrap(); // gate: allowed
    idx.update_file(Path::new("b.org"));
    assert!(idx.resolve_id("b9").is_none());
    assert!(!idx.files.contains_key(Path::new("b.org")));
}

// Review Focus 5
#[test]
fn corrupt_or_old_cache_rebuilds() {
    let (_r, cache, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    let f = cache_file(cache.path());
    for bad in [
        &b"{"[..],
        &b""[..],
        &[0xff, 0xfe, 0x00][..],
        &br#"{"version":0,"root":"x","files":[]}"#[..],
        &br#"{"version":2,"root":"x","files":[{"nonsense":1}]}"#[..],
    ] {
        std::fs::write(&f, bad).unwrap(); // gate: allowed
        let (idx2, s) = Index::open(&opts).unwrap();
        assert_eq!((s.files, s.parsed, s.from_cache), (3, 3, 0));
        assert_eq!(idx2.files, idx.files);
    }
}

#[test]
fn cache_for_another_root_is_ignored() {
    let (r, cache, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    let f = cache_file(cache.path());
    let text = std::fs::read_to_string(&f).unwrap();
    let swapped = text.replacen(&r.path().to_string_lossy().to_string(), "/elsewhere", 1);
    assert_ne!(text, swapped);
    std::fs::write(&f, swapped).unwrap(); // gate: allowed
    let (_, s) = Index::open(&opts).unwrap();
    assert_eq!((s.parsed, s.from_cache), (3, 0));
}

#[test]
fn file_turned_non_utf8_moves_to_skipped() {
    let (r, _c, opts) = setup();
    let (mut idx, _) = Index::open(&opts).unwrap();
    put(r.path(), "b.org", &[0xff]);
    idx.refresh_stale();
    assert!(!idx.files.contains_key(Path::new("b.org")));
    assert!(matches!(idx.skipped.get(Path::new("b.org")), Some(Skipped::NotUtf8)));
}

#[test]
fn non_utf8_file_on_open_with_cache_is_skipped() {
    let (r, _c, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    put(r.path(), "b.org", &[0xff, 0xfe, 0xfd]);
    let (idx2, s) = Index::open(&opts).unwrap();
    assert_eq!(s.files, 2);
    assert!(matches!(idx2.skipped.get(Path::new("b.org")), Some(Skipped::NotUtf8)));
}

#[test]
fn no_cache_dir_means_no_cache() {
    let (_r, _c, mut opts) = setup();
    opts.cache_dir = None;
    let (idx, s) = Index::open(&opts).unwrap();
    assert_eq!(s.from_cache, 0);
    idx.save_cache().unwrap(); // no-op, not an error
}

#[test]
fn words_counted() {
    let root = tempfile::tempdir().unwrap();
    put(root.path(), "w.org", b"one two\nthree\n");
    let opts = IndexOptions { root: root.path().to_path_buf(), cache_dir: None, defaults: Defaults::default(), plain_stamps: false };
    let (idx, _) = Index::open(&opts).unwrap();
    assert_eq!(idx.files[Path::new("w.org")].words, 3);
}

#[test]
fn old_cache_version_is_rebuilt() {
    let (_r, cache, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    let f = cache_file(cache.path());
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["version"] = serde_json::json!(1);
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap(); // gate: allowed
    let (idx2, s) = Index::open(&opts).unwrap();
    assert_eq!((s.files, s.parsed, s.from_cache), (3, 3, 0));
    assert_eq!(idx2.files, idx.files);
}

#[test]
fn cache_v2_discarded() {
    let (_r, cache, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    let f = cache_file(cache.path());
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["version"] = serde_json::json!(2);
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap(); // gate: allowed
    let (idx2, s) = Index::open(&opts).unwrap();
    assert_eq!((s.files, s.parsed, s.from_cache), (3, 3, 0));
    idx2.save_cache().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(v["version"], 6);
}

#[test]
fn cache_v4_discarded() {
    let (_r, cache, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    let f = cache_file(cache.path());
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["version"] = serde_json::json!(4);
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap(); // gate: allowed
    let (idx2, s) = Index::open(&opts).unwrap();
    assert_eq!((s.files, s.parsed, s.from_cache), (3, 3, 0));
    idx2.save_cache().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(v["version"], 6);
}

#[test]
fn cache_v5_discarded() {
    let (_r, cache, opts) = setup();
    let (idx, _) = Index::open(&opts).unwrap();
    idx.save_cache().unwrap();
    let f = cache_file(cache.path());
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["version"] = serde_json::json!(5);
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap(); // gate: allowed
    let (idx2, s) = Index::open(&opts).unwrap();
    assert_eq!((s.files, s.parsed, s.from_cache), (3, 3, 0));
    idx2.save_cache().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(v["version"], 6);
}
