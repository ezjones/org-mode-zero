use en_app::nav::{History, Place};
use std::path::PathBuf;

fn p(name: &str) -> Place {
    Place { rel: PathBuf::from(name), offset: None }
}

fn at(name: &str, offset: usize) -> Place {
    Place { rel: PathBuf::from(name), offset: Some(offset) }
}

#[test]
fn empty_history_goes_nowhere() {
    let mut h = History::default();
    assert!(!h.can_go_back() && !h.can_go_forward());
    assert_eq!(h.back(), None);
    assert_eq!(h.forward(), None);
}

#[test]
fn one_visit_has_nowhere_to_go() {
    let mut h = History::default();
    h.visit(p("a"));
    assert!(!h.can_go_back() && !h.can_go_forward());
    assert_eq!(h.back(), None);
}

#[test]
fn back_and_forward_walk_the_visits() {
    let mut h = History::default();
    h.visit(p("a"));
    h.visit(p("b"));
    h.visit(at("b", 7));
    assert!(h.can_go_back() && !h.can_go_forward());
    assert_eq!(h.back(), Some(&p("b")));
    assert_eq!(h.back(), Some(&p("a")));
    assert!(!h.can_go_back() && h.can_go_forward());
    assert_eq!(h.back(), None);
    assert_eq!(h.forward(), Some(&p("b")));
    assert_eq!(h.forward(), Some(&at("b", 7)));
    assert_eq!(h.forward(), None);
    assert!(h.can_go_back() && !h.can_go_forward());
}

#[test]
fn visiting_the_current_place_records_nothing() {
    let mut h = History::default();
    h.visit(p("a"));
    h.visit(p("a"));
    assert!(!h.can_go_back());
    h.visit(p("b"));
    h.visit(p("b"));
    assert_eq!(h.back(), Some(&p("a")));
    assert_eq!(h.back(), None);
    // The same file at another offset is another place.
    h.visit(at("a", 3));
    assert!(h.can_go_back());
}

#[test]
fn a_visit_after_back_drops_the_forward_entries() {
    let mut h = History::default();
    for n in ["a", "b", "c"] {
        h.visit(p(n));
    }
    h.back();
    h.back();
    h.visit(p("d"));
    assert!(!h.can_go_forward());
    assert_eq!(h.back(), Some(&p("a")));
    assert_eq!(h.forward(), Some(&p("d")));
    assert_eq!(h.forward(), None);
}

#[test]
fn visiting_the_current_place_after_back_keeps_forward() {
    let mut h = History::default();
    h.visit(p("a"));
    h.visit(p("b"));
    h.back();
    h.visit(p("a"));
    assert!(h.can_go_forward());
}

#[test]
fn history_is_capped_at_fifty() {
    let mut h = History::default();
    for i in 0..60 {
        h.visit(p(&format!("f{i}")));
    }
    let mut seen = Vec::new();
    while let Some(x) = h.back() {
        seen.push(x.clone());
    }
    assert_eq!(seen.len(), 49, "50 entries: the current one and 49 behind it");
    assert_eq!(seen.last(), Some(&p("f10")), "the oldest ten were dropped");
    assert!(!h.can_go_back());
}
