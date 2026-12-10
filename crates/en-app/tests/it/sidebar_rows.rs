use en_app::filter::Filter;
use en_app::sidebar_rows::{Counts, collapse_all, diff, display_label, expand_all, prune, reveal, rows, selected, toggle, Open, RowKind};
use org_index::{Index, IndexOptions};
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

const A: &str = "#+TITLE: Alpha\n* A\n** A1\n*** A1a\n** A2\n* B\n";

fn keys(k: &[&str]) -> Open {
    k.iter().map(|s| s.to_string()).collect()
}

fn labels(open: &Open, index: &Index) -> Vec<String> {
    rows(index, open, &Filter::default(), Counts::Off).into_iter().map(|r| r.label).collect()
}

#[test]
fn headings_nest_under_their_file() {
    let (_r, ix) = index(&[("notes/a.org", A)]);
    let off = A.find("* A\n").unwrap();
    let open = keys(&["dir:notes", "file:notes/a.org", &format!("h:notes/a.org:{off}")]);
    let r = rows(&ix, &open, &Filter::default(), Counts::Off);
    assert_eq!(r.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["notes", "Alpha", "A", "A1", "A2", "B"]);
    assert_eq!(r.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 3, 3, 2]);
    assert!(matches!(r[0].kind, RowKind::Folder { top: true, .. }));
    assert!(matches!(r[1].kind, RowKind::File { .. }));
    assert!(matches!(&r[3].kind, RowKind::Heading { level: 2, offset, .. } if *offset == A.find("** A1\n").unwrap()));
    assert!(r[3].has_children && !r[3].open, "A1 has A1a under it and is closed");
    assert!(r[2].has_children && r[2].open);
    assert!(!r[4].has_children);
    assert_eq!(r[3].key, format!("h:notes/a.org:{}", A.find("** A1\n").unwrap()));
    assert_eq!(r[0].key, "dir:notes");
    assert_eq!(r[1].key, "file:notes/a.org");
}

#[test]
fn skipped_level_is_one_step() {
    let text = "* A\n*** deep\n** mid\n";
    let (_r, ix) = index(&[("a.org", text)]);
    let open = expand_all(&ix);
    let r = rows(&ix, &open, &Filter::default(), Counts::Off);
    assert_eq!(r.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["a.org", "A", "deep", "mid"]);
    assert_eq!(r.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 2]);
}

#[test]
fn folders_first_then_files_by_name() {
    let (_r, ix) = index(&[("b.org", "* x\n"), ("a.org", "#+TITLE: Zed\n* x\n"), ("d/c.org", "* y\n")]);
    let open = keys(&["dir:d"]);
    assert_eq!(labels(&open, &ix), ["d", "c.org", "Zed", "b.org"]);
}

#[test]
fn closed_rows_hide_descendants_only() {
    let (_r, ix) = index(&[("notes/a.org", A), ("z.org", "* Z\n")]);
    let all = expand_all(&ix);
    assert_eq!(rows(&ix, &all, &Filter::default(), Counts::Off).len(), 1 + 1 + 5 + 1 + 1);
    let mut open = all.clone();
    toggle(&mut open, "dir:notes");
    assert_eq!(labels(&open, &ix), ["notes", "z.org", "Z"]);
    // Reopening the folder shows the file's headings as they were left.
    toggle(&mut open, "dir:notes");
    assert_eq!(rows(&ix, &open, &Filter::default(), Counts::Off).len(), rows(&ix, &all, &Filter::default(), Counts::Off).len());
    // Closing a heading hides its descendants and nothing else.
    let a = format!("h:notes/a.org:{}", A.find("* A\n").unwrap());
    toggle(&mut open, &a);
    assert_eq!(labels(&open, &ix), ["notes", "Alpha", "A", "B", "z.org", "Z"]);
}

#[test]
fn toggle_flips() {
    let mut open = Open::new();
    toggle(&mut open, "dir:x");
    assert!(open.contains("dir:x"));
    toggle(&mut open, "dir:x");
    assert!(open.is_empty());
}

#[test]
fn collapse_all_then_expand_all() {
    let (_r, ix) = index(&[("notes/a.org", A), ("z.org", "no headings\n")]);
    assert_eq!(collapse_all(), Open::new());
    assert_eq!(labels(&collapse_all(), &ix), ["notes", "z.org"]);
    let all = expand_all(&ix);
    assert!(all.contains("dir:notes") && all.contains("file:notes/a.org"));
    assert!(!all.contains("file:z.org"), "a file without headings has no children");
    assert!(all.contains(&format!("h:notes/a.org:{}", A.find("* A\n").unwrap())));
    assert!(!all.contains(&format!("h:notes/a.org:{}", A.find("* B\n").unwrap())), "B is a leaf");
    assert_eq!(labels(&all, &ix).len(), 1 + 1 + 5 + 1);
}

#[test]
fn reveal_opens_ancestors_only() {
    let (_r, ix) = index(&[("notes/deep/a.org", A)]);
    let mut open = Open::new();
    reveal(&mut open, &ix, Path::new("notes/deep/a.org"), None);
    assert_eq!(open, keys(&["dir:notes", "dir:notes/deep"]));
    let mut open = Open::new();
    let a1a = A.find("*** A1a").unwrap();
    reveal(&mut open, &ix, Path::new("notes/deep/a.org"), Some(a1a));
    let want = keys(&[
        "dir:notes",
        "dir:notes/deep",
        "file:notes/deep/a.org",
        &format!("h:notes/deep/a.org:{}", A.find("* A\n").unwrap()),
        &format!("h:notes/deep/a.org:{}", A.find("** A1\n").unwrap()),
    ]);
    assert_eq!(open, want, "the row itself stays as it was");
}

#[test]
fn display_label_swaps_space_likes_one_for_one() {
    let raw = "a\u{00A0}b\u{202F}c\u{2009}d\u{2007}e";
    let shown = display_label(raw);
    assert_eq!(shown, "a b c d e");
    assert_eq!(shown.chars().count(), raw.chars().count());
    // Other characters (dashes, quotes, ellipsis) are untouched.
    let keep = "x \u{2013} y \u{2014} \u{2018}z\u{2019} \u{201C}w\u{201D}\u{2026}";
    assert_eq!(display_label(keep), keep);
}

#[test]
fn prune_drops_stale_keys() {
    let (_r, ix) = index(&[("notes/a.org", A)]);
    let a = format!("h:notes/a.org:{}", A.find("* A\n").unwrap());
    let open = keys(&["dir:notes", "dir:gone", "file:notes/a.org", &a, "h:notes/a.org:9999", "file:x.org"]);
    assert_eq!(prune(&open, &ix), keys(&["dir:notes", "file:notes/a.org", &a]));
}

#[test]
fn diff_keeps_common_prefix_and_suffix() {
    let (_r, ix) = index(&[("notes/a.org", A)]);
    let all = rows(&ix, &expand_all(&ix), &Filter::default(), Counts::Off);
    let mut open = expand_all(&ix);
    toggle(&mut open, &format!("h:notes/a.org:{}", A.find("* A\n").unwrap()));
    let less = rows(&ix, &open, &Filter::default(), Counts::Off);
    // Row `A` changes its chevron; A1, A1a and A2 go; `B` stays.
    let (range, n) = diff(&all, &less);
    assert_eq!((range, n), (2..6, 1));
    assert_eq!(diff(&all, &all), (all.len()..all.len(), 0));
}

#[test]
fn selected_falls_back_to_the_nearest_visible_ancestor() {
    let (_r, ix) = index(&[("notes/a.org", A)]);
    let rel = Path::new("notes/a.org");
    let a1a = A.find("*** A1a").unwrap();
    let all = rows(&ix, &expand_all(&ix), &Filter::default(), Counts::Off);
    assert_eq!(all[selected(&all, &ix, rel, a1a).unwrap()].label, "A1a");
    let mut open = expand_all(&ix);
    toggle(&mut open, &format!("h:notes/a.org:{}", A.find("* A\n").unwrap()));
    let r = rows(&ix, &open, &Filter::default(), Counts::Off);
    assert_eq!(r[selected(&r, &ix, rel, a1a).unwrap()].label, "A");
    toggle(&mut open, "file:notes/a.org");
    let r = rows(&ix, &open, &Filter::default(), Counts::Off);
    assert_eq!(r[selected(&r, &ix, rel, a1a).unwrap()].label, "Alpha");
    assert_eq!(r[selected(&r, &ix, rel, 0).unwrap()].label, "Alpha", "preamble: the file row");
}

#[test]
fn counts_sum_into_folders() {
    let (_r, ix) = index(&[("d/x.org", "one two\nthree\n* h1\n* h2\n"), ("d/e/y.org", "* h3\n"), ("z.org", "* h4\n** h5\n* h6\n")]);
    let count = |counts: Counts| -> Vec<(String, Option<usize>)> {
        rows(&ix, &expand_all(&ix), &Filter::default(), counts).into_iter().map(|r| (r.label, r.count)).collect()
    };
    let get = |v: &[(String, Option<usize>)], l: &str| v.iter().find(|(n, _)| n == l).unwrap().1;
    assert!(count(Counts::Off).iter().all(|(_, c)| c.is_none()));
    let h = count(Counts::Headings);
    assert_eq!(get(&h, "d"), Some(3), "x.org 2 + e/y.org 1");
    assert_eq!(get(&h, "e"), Some(1));
    assert_eq!(get(&h, "x.org"), Some(2));
    assert_eq!(get(&h, "z.org"), Some(3));
    for l in ["h1", "h2", "h3", "h4", "h5", "h6"] {
        assert_eq!(get(&h, l), None, "heading rows show no count");
    }
    // Whitespace-separated words: x.org 3 + 4, y.org 2, z.org 6.
    let w = count(Counts::Words);
    assert_eq!(get(&w, "x.org"), Some(7));
    assert_eq!(get(&w, "e"), Some(2));
    assert_eq!(get(&w, "d"), Some(9));
    assert_eq!(get(&w, "z.org"), Some(6));
    assert_eq!(get(&w, "h1"), None);
}
