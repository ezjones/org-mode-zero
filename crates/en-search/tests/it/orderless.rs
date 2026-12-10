use en_search::orderless::{Kind, Mark, Matcher, Pattern, filter};
use std::time::Instant;

fn m(p: &str, t: &str) -> Option<(u32, Vec<Mark>)> {
    Matcher::new().matches(&Pattern::parse(p), t)
}

fn ranges(r: Option<(u32, Vec<Mark>)>) -> Vec<std::ops::Range<usize>> {
    r.expect("expected a match")
        .1
        .into_iter()
        .map(|m| m.range)
        .collect()
}

const T: &str = "narrow-to-subtree";

#[test]
fn parse_dispatchers() {
    let p = Pattern::parse("foo !bar =baz ^qu ux$ ~fz %cafe !");
    assert_eq!(p.components.len(), 7);
    let kinds: Vec<Kind> = p.components.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Any,
            Kind::Any,
            Kind::Literal,
            Kind::Start,
            Kind::End,
            Kind::Flex,
            Kind::Any
        ]
    );
    let needles: Vec<&str> = p.components.iter().map(|c| c.needle.as_str()).collect();
    assert_eq!(needles, ["foo", "bar", "baz", "qu", "ux", "fz", "cafe"]);
    let ex: Vec<bool> = p.components.iter().map(|c| c.exclude).collect();
    assert_eq!(ex, [false, true, false, false, false, false, false]);
    let fo: Vec<bool> = p.components.iter().map(|c| c.fold).collect();
    assert_eq!(fo, [false, false, false, false, false, false, true]);
    assert!(!p.is_empty());
    assert!(Pattern::parse("  ! ").is_empty());
}

#[test]
fn components_in_any_order() {
    assert!(m("narrow sub", T).is_some());
    assert!(m("sub narrow", T).is_some());
    assert!(m("narrow xyz", T).is_none());
}

#[test]
fn styles() {
    assert_eq!(ranges(m("row", T)), [3..6]);
    assert_eq!(ranges(m("na-to-su", T)), [0..2, 7..9, 10..12]);
    assert_eq!(ranges(m("nts", T)), [0..1, 7..8, 10..11]);
    assert!(m("nrwsbt", T).is_some());
}

#[test]
fn exclusion() {
    assert!(m("!sub", T).is_none());
    let (_, marks) = m("!sub", "widen").expect("match");
    assert!(marks.is_empty());
}

#[test]
fn anchors() {
    assert!(m("^nar", T).is_some());
    assert!(m("^sub", T).is_none());
    assert!(m("tree$", T).is_some());
    assert!(m("row$", T).is_none());
}

#[test]
fn smart_case() {
    assert!(m("Narrow", T).is_none());
    assert!(m("narrow", "Narrow").is_some());
}

#[test]
fn fold_only_with_percent() {
    assert!(m("cafe", "Café").is_none());
    assert_eq!(ranges(m("%cafe", "Café")), [0..5]);
    assert_eq!(ranges(m("%strasse", "Straße")), [0..7]);
}

#[test]
fn marks_carry_component() {
    let (_, marks) = m("sub nar", T).expect("match");
    assert_eq!(
        marks,
        [
            Mark {
                range: 0..3,
                component: 1
            },
            Mark {
                range: 10..13,
                component: 0
            }
        ]
    );
}

#[test]
fn scores_order_styles() {
    let texts = ["nxtxs", "new-tab-set", "ants"];
    let mut r = filter(&Pattern::parse("nts"), &texts);
    r.sort_by(|a, b| b.score.cmp(&a.score));
    let got: Vec<&str> = r.iter().map(|x| texts[x.index as usize]).collect();
    assert_eq!(got, ["ants", "new-tab-set", "nxtxs"]);
}

#[test]
fn empty_pattern_keeps_all() {
    let r = filter(&Pattern::parse("  "), &["a", "b", "c"]);
    assert_eq!(r.len(), 3);
    for (i, x) in r.iter().enumerate() {
        assert_eq!(x.index as usize, i);
        assert_eq!(x.score, 0);
        assert!(x.marks.is_empty());
    }
}

#[test]
#[ignore]
fn budget_100k_candidates() {
    let owned: Vec<String> = (0..100_000)
        .map(|i| {
            format!(
                "Projects / Area {} / Meeting notes {i} about roof {}",
                i % 97,
                i % 13
            )
        })
        .collect();
    let texts: Vec<&str> = owned.iter().map(String::as_str).collect();
    for q in ["roof meet", "r", "pamn"] {
        let p = Pattern::parse(q);
        let mut t: Vec<u128> = (0..9)
            .map(|_| {
                let s = Instant::now();
                let r = filter(&p, &texts);
                std::hint::black_box(r);
                s.elapsed().as_millis()
            })
            .collect();
        t.sort();
        assert!(t[4] < 50, "query {q:?} median {} ms", t[4]);
    }
}
