use en_app::filter::{chips, Chip, Filter};
use en_app::sidebar_rows::{Counts, expand_all, rows, Open, Row};
use en_app::status_ring::{ring_fill, tick_points, RingFill};
use org_index::{Index, IndexOptions};
use std::collections::BTreeSet;
use std::path::Path;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

fn index(files: &[(&str, &str)]) -> (tempfile::TempDir, Index) {
    let root = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        put(&root.path().join(rel), text);
    }
    let opts = IndexOptions { root: root.path().to_path_buf(), cache_dir: None, defaults: Default::default(), plain_stamps: false };
    let (index, _) = Index::build(&opts).unwrap();
    (root, index)
}

fn f(text: &str, chips: &[&str]) -> Filter {
    Filter { text: text.into(), chips: chips.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>() }
}

fn labels(r: &[Row]) -> Vec<&str> {
    r.iter().map(|r| r.label.as_str()).collect()
}

fn chip(keyword: &str, count: usize, done: bool) -> Chip {
    Chip { keyword: keyword.into(), count, done }
}

#[test]
fn chips_follow_defaults_order_with_counts() {
    let text = "#+TODO: TODO WAIT | DONE\n* WAIT a\n* TODO b\n* DONE c\n* TODO d\n* WAIT e\n* TODO f\n* plain\n";
    let (_r, ix) = index(&[("a.org", text)]);
    assert_eq!(chips(&ix, &Default::default()), [chip("TODO", 3, false), chip("DONE", 1, true), chip("WAIT", 2, false)]);
}

#[test]
fn text_matches_title_and_forces_ancestors_open() {
    let (_r, ix) = index(&[("notes/a.org", "#+TITLE: Zed\n* Alpha\n** Beta needle\n* Other\n"), ("b.org", "* nothing\n")]);
    let r = rows(&ix, &Open::new(), &f("needle", &[]), Counts::Off);
    assert_eq!(labels(&r), ["notes", "Zed", "Alpha", "Beta needle"]);
    assert_eq!(r.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert!(r[..3].iter().all(|r| r.open), "ancestors are open whatever Open says");
    // A match on the file name shows the file alone, closed.
    let r = rows(&ix, &expand_all(&ix), &f("a.org", &[]), Counts::Off);
    assert_eq!(labels(&r), ["notes", "Zed"]);
    assert!(!r[1].open);
    // A match on the folder path shows its files likewise.
    let r = rows(&ix, &Open::new(), &f("notes", &[]), Counts::Off);
    assert_eq!(labels(&r), ["notes", "Zed"]);
    // A match on the file's title.
    assert_eq!(labels(&rows(&ix, &Open::new(), &f("zed", &[]), Counts::Off)), ["notes", "Zed"]);
}

#[test]
fn heading_match_shows_its_file_and_ancestor_headings() {
    let (_r, ix) = index(&[("a.org", "#+TITLE: Zed\n* P\n** Q\n*** R target\n** S\n* T\n")]);
    let r = rows(&ix, &Open::new(), &f("target", &[]), Counts::Off);
    assert_eq!(labels(&r), ["Zed", "P", "Q", "R target"]);
    assert_eq!(r.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 3]);
}

#[test]
fn filter_is_case_blind_and_no_match_is_empty() {
    let (_r, ix) = index(&[("a.org", "* Some Target\n")]);
    assert_eq!(labels(&rows(&ix, &Open::new(), &f("TARGET", &[]), Counts::Off)), ["a.org", "Some Target"]);
    assert_eq!(labels(&rows(&ix, &Open::new(), &f("tArGeT", &[]), Counts::Off)), ["a.org", "Some Target"]);
    assert!(rows(&ix, &Open::new(), &f("zzz", &[]), Counts::Off).is_empty());
}

#[test]
fn chips_are_a_union() {
    let (_r, ix) = index(&[("a.org", "#+TODO: TODO WAIT | DONE\n* TODO one\n* DONE two\n* WAIT three\n* four\n")]);
    let r = rows(&ix, &Open::new(), &f("", &["TODO", "DONE"]), Counts::Off);
    assert_eq!(labels(&r), ["a.org", "one", "two"]);
    assert_eq!(labels(&rows(&ix, &Open::new(), &f("", &["WAIT"]), Counts::Off)), ["a.org", "three"]);
}

#[test]
fn chips_and_text_both_apply() {
    let (_r, ix) = index(&[("a.org", "* TODO fix x\n* TODO other\n* DONE fix y\n* fix z\n")]);
    let r = rows(&ix, &Open::new(), &f("fix", &["TODO"]), Counts::Off);
    assert_eq!(labels(&r), ["a.org", "fix x"]);
}

#[test]
fn is_active_is_text_or_chips() {
    assert!(!Filter::default().is_active());
    assert!(f("x", &[]).is_active());
    assert!(f("", &["TODO"]).is_active());
}

#[test]
fn empty_folders_drop_out() {
    let (_r, ix) = index(&[("d1/a.org", "* needle\n"), ("d2/b.org", "* hay\n"), ("d3/e/c.org", "* hay\n")]);
    let r = rows(&ix, &Open::new(), &f("needle", &[]), Counts::Off);
    assert_eq!(labels(&r), ["d1", "a.org", "needle"]);
}

#[test]
fn chip_on_ignores_name_matches() {
    let (_r, ix) = index(&[("match.org", "* TODO x\n* DONE y\n")]);
    assert!(rows(&ix, &Open::new(), &f("match", &["DONE"]), Counts::Off).is_empty(), "the name alone shows nothing under a chip");
    assert_eq!(labels(&rows(&ix, &Open::new(), &f("", &["DONE"]), Counts::Off)), ["match.org", "y"]);
}

#[test]
fn status_ring_fill_follows_the_done_flag() {
    assert_eq!(ring_fill(true), RingFill::Full);
    assert_eq!(ring_fill(false), RingFill::Empty);
    for p in tick_points(10., 10., 5.) {
        assert!((p.0 - 10.).hypot(p.1 - 10.) < 5., "{p:?} inside the ring");
    }
}

#[test]
#[ignore = "release only: cargo test --release -p en-app --test filter -- --ignored"]
fn filter_rows_budget() {
    let (_r, mut ix) = index(&[("seed.org", "* seed\n")]);
    let seed = ix.files.values().next().unwrap().clone();
    for n in 0..1500 {
        let mut e = seed.clone();
        e.rel_path = format!("d{}/f{n}.org", n % 30).into();
        e.headings = (0..20)
            .map(|h| {
                let mut he = seed.headings[0].clone();
                he.title = format!("heading {n} number {h} lorem");
                he.offset = h * 30;
                he.level = 1 + h % 3;
                he
            })
            .collect();
        ix.files.insert(e.rel_path.clone(), e);
    }
    let filter = f("num", &[]);
    let open = Open::new();
    let mut t: Vec<_> = (0..10)
        .map(|_| {
            let s = std::time::Instant::now();
            let r = rows(&ix, &open, &filter, Counts::Off);
            assert!(!r.is_empty());
            s.elapsed()
        })
        .collect();
    t.sort();
    assert!(t[5] <= std::time::Duration::from_millis(20), "median {:?}", t[5]);
}
