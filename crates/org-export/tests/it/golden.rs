//! Emacs 30.2 goldens for what Org exports (`tools/org-golden-export.sh` writes the `.dump` files).

use org_core::{Defaults, Document};
use org_export::ir::{dump, org_to_ir, Scope};
use std::path::PathBuf;

/// Lines where our export differs from Org's on purpose: case, Org's line, our line (`""` =
/// absent), reason. The rest of the case must match exactly; a listed Org line that does not occur
/// fails.
const KNOWN_DIFFS: &[(&str, &str, &str, &str)] = &[
    ("footnotes", "H1 Footnotes", "", "Org's own section for a pruned definition; backends skip it"),
    ("macros", "P Say hello world now.", "P Say {{{greet(world)}}} now.", "macros are never expanded"),
    ("options", "H1 TODO A task", "H1 A task", "only toc: is read from #+OPTIONS:"),
    ("select_tags", "P PARENT-BODY of an untagged ancestor.", "", "privacy: an untagged ancestor keeps its heading only"),
    ("subtree.subtree", "TITLE The [b:root] heading", "TITLE The root heading", "a subtree's title is plain text"),
];

/// Org's dump of `case` with the `KNOWN_DIFFS` lines replaced by ours.
fn expected(case: &str) -> String {
    let mut want = read(&format!("{case}.dump"));
    for (_, org, ours, why) in KNOWN_DIFFS.iter().filter(|d| d.0 == case) {
        assert!(want.lines().any(|l| l == *org), "{case}: KNOWN_DIFFS line {org:?} ({why}) does not occur");
        want = want
            .split_inclusive('\n')
            .filter_map(|l| match l.strip_suffix('\n') {
                Some(body) if body == *org => (!ours.is_empty()).then(|| format!("{ours}\n")),
                _ => Some(l.to_string()),
            })
            .collect();
    }
    want
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn read(name: &str) -> String {
    let bytes = std::fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    String::from_utf8(bytes).unwrap()
}

/// Compare our dump of `<stem>.org` in `scope` with `<case>.dump`.
fn check(case: &str, stem: &str, scope: impl Fn(&Document) -> Scope) {
    let doc = Document::parse(read(&format!("{stem}.org")), &Defaults::default());
    let got = dump(&org_to_ir(&doc, scope(&doc), stem));
    let want = expected(case);
    if got != want {
        let (mut org, mut ours) = (want.split('\n'), got.split('\n'));
        let mut n = 1;
        loop {
            match (org.next(), ours.next()) {
                (a, b) if a == b && a.is_some() => n += 1,
                (a, b) => panic!(
                    "FIRST-DIFF {case} line {n}\n org:  {}\n ours: {}\n--- ours ---\n{got}",
                    a.unwrap_or("<end>"),
                    b.unwrap_or("<end>")
                ),
            }
        }
    }
}

fn file(case: &str) {
    check(case, case, |_| Scope::File);
}

/// The subtree at the heading on the line `<stem>.cmd` names (`line=<n>`).
fn subtree_at_cmd(stem: &str) {
    check(&format!("{stem}.subtree"), stem, |doc| {
        let line: usize = read(&format!("{stem}.cmd")).trim_end().strip_prefix("line=").unwrap().parse().unwrap();
        let start: usize = doc.text.split_inclusive('\n').take(line - 1).map(str::len).sum();
        Scope::Subtree(doc.outline.headlines.iter().position(|h| h.line_start == start).unwrap())
    });
}

macro_rules! cases {
    ($($(#[$attr:meta])* $name:ident),* $(,)?) => {
        const CASES: &[&str] = &[$(stringify!($name)),*];
        $(
            #[test]
            $(#[$attr])*
            fn $name() {
                file(stringify!($name));
            }
        )*
    };
}

cases!(
    archive,
    blocks,
    crlf_bom,
    deep,
    deep_start,
    footnotes,
    inline,
    links,
    lists,
    macros,
    noexport_and_comment,
    options,
    select_tags,
    src_results,
    subtree,
    tables,
);

#[test]
fn subtree_scope() {
    subtree_at_cmd("subtree");
}

#[test]
fn every_fixture_has_a_case() {
    let mut found: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().unwrap().strip_suffix(".org").map(str::to_string))
        .collect();
    found.sort();
    assert_eq!(found, CASES);
}
