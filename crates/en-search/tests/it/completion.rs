use en_search::completion::*;
use en_search::sort::{History, SortMode};
use std::sync::Arc;

fn mk(groups: Vec<Group>, cands: Vec<Cand>, h: History, req: bool) -> Completion {
    Completion::new(groups, Arc::new(cands), SortMode::History, h, 15, req)
}

fn c(texts: &[&str]) -> Completion {
    let cands = texts
        .iter()
        .map(|t| Cand {
            text: t.to_string(),
            group: 0,
        })
        .collect();
    mk(
        vec![Group {
            name: String::new(),
            narrow: None,
        }],
        cands,
        History::default(),
        false,
    )
}

fn texts(c: &Completion) -> Vec<String> {
    c.matches()
        .iter()
        .map(|m| c.cands()[m.index as usize].text.clone())
        .collect()
}

fn typed(c: &mut Completion, s: &str) {
    c.set_input(s);
    c.filter_now();
}

fn numbered(n: usize) -> Completion {
    let v: Vec<String> = (0..n).map(|i| format!("c{i:02}")).collect();
    let r: Vec<&str> = v.iter().map(String::as_str).collect();
    let mut k = c(&r);
    typed(&mut k, "c");
    k
}

#[test]
fn filters_and_counts() {
    let mut k = c(&["narrow-to-subtree", "widen", "next-line"]);
    typed(&mut k, "n");
    assert_eq!(texts(&k), ["widen", "next-line", "narrow-to-subtree"]);
    assert_eq!(k.count_label(), "1/3");
    typed(&mut k, "nar");
    assert_eq!(k.matches().len(), 1);
    assert_eq!(k.count_label(), "1/1");
    typed(&mut k, "zzz");
    assert_eq!(k.count_label(), "0/0");
    assert_eq!(k.accept(), Accept::Input("zzz".into()));
    let mut r = mk(
        vec![Group {
            name: String::new(),
            narrow: None,
        }],
        vec![Cand {
            text: "a".into(),
            group: 0,
        }],
        History::default(),
        true,
    );
    typed(&mut r, "zzz");
    assert_eq!(r.accept(), Accept::Nothing);
}

#[test]
fn cycle_wraps() {
    let mut k = c(&["aa", "ab", "ac"]);
    typed(&mut k, "a");
    for _ in 0..3 {
        k.next();
    }
    assert_eq!(k.selected(), Some(0));
    k.prev();
    assert_eq!(k.selected(), Some(2));
}

#[test]
fn paging() {
    let mut k = numbered(40);
    k.page_down();
    assert_eq!(k.selected(), Some(15));
    k.page_down();
    assert_eq!(k.selected(), Some(30));
    k.page_down();
    assert_eq!(k.selected(), Some(39));
    k.page_up();
    assert_eq!(k.selected(), Some(24));
    k.first();
    assert_eq!(k.selected(), Some(0));
    k.last();
    assert_eq!(k.selected(), Some(39));
}

#[test]
fn insert_and_common_prefix() {
    let mut k = c(&["~/org/notes/", "~/org/novel.org", "~/org/now.org"]);
    typed(&mut k, "~/org/n");
    assert_eq!(k.common_prefix(), Some("~/org/no".to_string()));
    let sel = k.selected().unwrap();
    assert_eq!(
        k.insert_text(),
        Some(k.cands()[k.matches()[sel].index as usize].text.clone())
    );
    typed(&mut k, "~/org/no");
    assert_eq!(k.common_prefix(), None);
}

#[test]
fn narrowing() {
    let g = |n: &str, k: char| Group {
        name: n.into(),
        narrow: Some(k),
    };
    let cand = |t: &str, group| Cand {
        text: t.into(),
        group,
    };
    let mut k = mk(
        vec![g("Tabs", 't'), g("Recent files", 'r'), g("Files", 'f')],
        vec![cand("one", 0), cand("two", 1), cand("three", 2)],
        History::default(),
        false,
    );
    let q = k.set_input("r ");
    assert_eq!(q.narrowed, Some(1));
    k.filter_now();
    assert_eq!(k.narrowed(), Some(1));
    assert_eq!(k.input(), "");
    assert_eq!(texts(&k), ["two"]);
    assert!(k.widen());
    assert_eq!(texts(&k), ["one", "two", "three"]);
    assert!(!k.widen());
    k.set_input("<");
    assert!(k.showing_narrow_help());
    assert_eq!(
        k.narrow_keys(),
        [
            ('t', "Tabs".to_string()),
            ('r', "Recent files".to_string()),
            ('f', "Files".to_string())
        ]
    );
}

#[test]
fn history_walk() {
    let mut h = History::default();
    h.recent = vec!["b".into(), "a".into()];
    let mut k = mk(
        vec![Group {
            name: String::new(),
            narrow: None,
        }],
        vec![],
        h,
        false,
    );
    k.set_input("x");
    assert_eq!(k.history_prev().as_deref(), Some("b"));
    assert_eq!(k.history_prev().as_deref(), Some("a"));
    assert_eq!(k.history_prev().as_deref(), Some("a"));
    assert_eq!(k.history_next().as_deref(), Some("b"));
    assert_eq!(k.history_next().as_deref(), Some("x"));
}

#[test]
fn visible_rows_both_layouts() {
    let g = |n: &str| Group {
        name: n.into(),
        narrow: None,
    };
    let cand = |t: &str, group| Cand {
        text: t.into(),
        group,
    };
    let mut k = mk(
        vec![g("A"), g("B")],
        vec![cand("a1", 0), cand("a2", 0), cand("b1", 1)],
        History::default(),
        false,
    );
    k.filter_now();
    let h = |s: &str| Visible::Header(s.into());
    let r = |m, selected| Visible::Row { m, selected };
    assert_eq!(
        k.visible(false),
        [h("A"), r(0, true), r(1, false), h("B"), r(2, false)]
    );
    assert_eq!(
        k.visible(true),
        [h("B"), r(2, false), h("A"), r(1, false), r(0, true)]
    );
}

#[test]
fn window_follows_selection() {
    let mut k = numbered(40);
    k.last();
    let ms: Vec<usize> = k
        .visible(false)
        .into_iter()
        .filter_map(|v| match v {
            Visible::Row { m, .. } => Some(m),
            _ => None,
        })
        .collect();
    assert_eq!(ms, (25..=39).collect::<Vec<_>>());
}

#[test]
fn stale_apply_ignored() {
    let mut k = c(&["ab", "ac"]);
    let q1 = k.set_input("a");
    let q2 = k.set_input("ab");
    let r1 = Completion::run(&q1, k.cands(), &History::default(), SortMode::History);
    let r2 = Completion::run(&q2, k.cands(), &History::default(), SortMode::History);
    assert!(!k.apply(q1.generation, r1));
    assert!(k.apply(q2.generation, r2));
    assert_eq!(texts(&k), ["ab"]);
}

#[test]
fn select_cand_kept() {
    let mut k = c(&["c0", "c1", "c2", "c3", "c4"]);
    k.filter_now();
    k.select_cand(3);
    let s = k.selected().unwrap();
    assert_eq!(k.matches()[s].index, 3);
}
