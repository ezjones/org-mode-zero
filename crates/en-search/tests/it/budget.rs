//! Release-only budgets: `cargo test --release -p en-search -- --ignored`.
use en_search::text::{Corpus, LIMIT, query};
use std::path::PathBuf;
use std::time::Instant;

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

fn median_ms(mut f: impl FnMut()) -> f64 {
    f();
    let mut v: Vec<f64> = (0..9)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[4]
}

#[test]
#[ignore]
fn text_query_budget_20mb() {
    let texts: Vec<String> = (0..1500)
        .map(|i| org_fixtures::journal(13_400, i))
        .collect();
    let mut c = Corpus::new();
    for (i, t) in texts.iter().enumerate() {
        c.set_file(
            &PathBuf::from(format!("f{i}.org")),
            &format!("f{i}"),
            t.clone(),
        );
    }
    assert!(c.bytes() >= 20_000_000, "{}", c.bytes());
    let mut freq: std::collections::BTreeMap<String, usize> = Default::default();
    for w in words(&texts[0]) {
        *freq.entry(w).or_default() += 1;
    }
    let mut by: Vec<(&String, &usize)> = freq.iter().collect();
    by.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let common = by[0].0.clone();
    let common2 = by[1].0.clone();
    let mut once: std::collections::BTreeMap<String, usize> = Default::default();
    for w in words(&texts[1]) {
        *once.entry(w).or_default() += 1;
    }
    // The rarest word of f1 (the fixture text repeats its sentences, so none occurs exactly once) on a line
    // that also holds `common`, so the query has a hit.
    let rare: String = texts[1]
        .lines()
        .filter(|l| words(l).contains(&common))
        .flat_map(|l| words(l))
        .filter(|w| w.chars().count() >= 4 && w.chars().all(char::is_alphabetic))
        .min_by_key(|w| (once[w], w.clone()))
        .map(|w| w.chars().take(4).collect())
        .expect("a rare word beside the common one in f1");
    for q in [format!("{common} {rare}"), format!("{common} {common2}")] {
        assert!(!query(&c, &q, LIMIT).is_empty(), "{q}");
        let m = median_ms(|| {
            std::hint::black_box(query(&c, &q, LIMIT));
        });
        eprintln!("{q:?}: median {m:.2} ms");
        if !cfg!(debug_assertions) {
            assert!(m < 50.0, "{q}: {m} ms");
        }
    }
}

#[test]
#[ignore]
fn corpus_build_budget() {
    let texts: Vec<String> = (0..1500)
        .map(|i| org_fixtures::journal(13_400, i))
        .collect();
    let t = Instant::now();
    let mut c = Corpus::new();
    for (i, t) in texts.into_iter().enumerate() {
        c.set_file(&PathBuf::from(format!("f{i}.org")), "t", t);
    }
    let el = t.elapsed();
    eprintln!("build {el:?}");
    assert_eq!(c.len(), 1500);
    if !cfg!(debug_assertions) {
        assert!(el.as_secs_f64() < 3.0, "{el:?}");
    }
}
