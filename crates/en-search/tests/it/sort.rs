use en_search::orderless::Match;
use en_search::sort::*;

fn m(index: u32, score: u32) -> Match {
    Match {
        index,
        score,
        marks: vec![],
    }
}

fn order(texts: &[&str], h: Option<&History>) -> Vec<String> {
    let mut ms: Vec<Match> = (0..texts.len() as u32).map(|i| m(i, 0)).collect();
    sort(&mut ms, texts, h, SortMode::History);
    ms.iter()
        .map(|x| texts[x.index as usize].to_string())
        .collect()
}

#[test]
fn record_moves_to_front_and_caps() {
    let mut h = History::default();
    for s in ["a", "b", "a"] {
        h.record(s);
    }
    assert_eq!(h.recent, ["a", "b"]);
    let mut h = History::default();
    for i in 0..150 {
        h.record(&format!("s{i}"));
    }
    assert_eq!(h.recent.len(), 100);
    assert_eq!(h.recent[0], "s149");
}

#[test]
fn frequency_decays() {
    let mut h = History::default();
    for s in ["a", "a", "a", "b"] {
        h.record(s);
    }
    assert_eq!(
        h.freq,
        [("a".to_string(), 243), ("b".to_string(), 100)]
            .into_iter()
            .collect()
    );
}

#[test]
fn history_sort_recent_then_freq_then_length() {
    let mut h = History::default();
    for s in ["alpha", "alpha", "alpha", "r1", "r2", "r3", "r4", "r5"] {
        h.record(s);
    }
    assert_eq!(
        order(&["zeta", "alpha", "r1", "r5", "be"], Some(&h)),
        ["r5", "r1", "alpha", "be", "zeta"]
    );
}

#[test]
fn history_sort_without_history() {
    assert_eq!(
        order(&["zeta", "alpha", "be", "gamma"], None),
        ["be", "zeta", "alpha", "gamma"]
    );
}

#[test]
fn score_sort() {
    let mut ms = vec![m(0, 5), m(1, 9), m(2, 9)];
    sort(&mut ms, &["aa", "bbb", "b"], None, SortMode::Score);
    assert_eq!(ms.iter().map(|x| x.index).collect::<Vec<_>>(), [2, 1, 0]);
}

#[test]
fn keep_sort() {
    let mut ms = vec![m(2, 1), m(0, 9), m(1, 5)];
    sort(&mut ms, &["a", "b", "c"], None, SortMode::Keep);
    assert_eq!(ms.iter().map(|x| x.index).collect::<Vec<_>>(), [0, 1, 2]);
}

#[test]
fn json_round_trip_and_bad_input() {
    let mut hs = Histories::default();
    hs.record("M-x", "widen");
    hs.record("M-x", "narrow");
    hs.record("file", "/r/a.org");
    let back = Histories::from_json(&hs.to_json());
    assert_eq!(back, hs);
    assert_eq!(back.get("M-x").unwrap().recent, ["narrow", "widen"]);
    assert_eq!(Histories::from_json("nope"), Histories::default());
    assert_eq!(
        Histories::from_json("{\"version\":2}"),
        Histories::default()
    );
    let recent: Vec<String> = (0..300).map(|i| format!("\"s{i}\"")).collect();
    let big = format!(
        "{{\"version\":1,\"prompts\":{{\"k\":{{\"recent\":[{}],\"freq\":{{}}}}}}}}",
        recent.join(",")
    );
    assert_eq!(
        Histories::from_json(&big).get("k").unwrap().recent.len(),
        100
    );
}
