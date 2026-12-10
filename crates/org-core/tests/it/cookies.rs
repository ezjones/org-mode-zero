use org_core::*;

/// Text with one `‸` marking the caret: (text without it, caret offset).
fn split(t: &str) -> (String, usize) {
    let at = t.find('‸').expect("caret marker");
    (t.replacen('‸', "", 1), at)
}

fn d(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn show(text: &str, r: &OpResult) -> String {
    let out = apply_splices(text, &r.splices);
    assert!(out.is_char_boundary(r.caret), "caret inside a char");
    format!("{}‸{}", &out[..r.caret], &out[r.caret..])
}

/// `C-c C-c` at the marked caret; the text with the caret after the op.
fn tick(t: &str) -> String {
    let (text, at) = split(t);
    let r = toggle_checkbox(&d(&text), at).expect("op failed");
    show(&text, &r)
}

fn tick_err(t: &str) -> OpError {
    let (text, at) = split(t);
    toggle_checkbox(&d(&text), at).expect_err("op should fail")
}

fn stats(t: &str) -> String {
    let (text, at) = split(t);
    let sp = update_cookies(&d(&text), at);
    let out = apply_splices(&text, &sp);
    let c = at.min(out.len());
    format!("{}‸{}", &out[..c], &out[c..])
}

#[test]
fn tick_updates_all_ancestors() {
    assert_eq!(
        tick("- [ ] a [0/1] [0%]\n  - [ ] b [0/1]\n    ‸- [ ] c [0/2]\n    - [ ] d\n"),
        "- [-] a [0/1] [0%]\n  - [-] b [1/2]\n    ‸- [X] c [0/0]\n    - [ ] d\n"
    );
    // The caret off column 0 takes Org's other branch; the result is the same.
    assert_eq!(
        tick("- [ ] a [0/1]\n  - [ ] b [0/2]\n    -‸ [ ] c\n    - [X] d\n"),
        "- [-] a [0/1]\n  - [-] b [2/2]\n    -‸ [X] c\n    - [X] d\n".replace("[-] b [2/2]", "[X] b [2/2]").replace("[-] a [0/1]", "[X] a [1/1]")
    );
}

#[test]
fn partial_shows_dash() {
    assert_eq!(tick("- [ ] p\n  - [ ] a\n  -‸ [ ] b\n"), "- [-] p\n  - [ ] a\n  -‸ [X] b\n");
    assert_eq!(tick("- [ ] p\n  ‸- [ ] a\n  - [ ] b\n"), "- [-] p\n  ‸- [X] a\n  - [ ] b\n");
}

#[test]
fn last_child_ticks_parent() {
    assert_eq!(tick("- [ ] p\n  - [X] a\n  -‸ [ ] b\n"), "- [X] p\n  - [X] a\n  -‸ [X] b\n");
}

#[test]
fn untick_reverts_parent() {
    assert_eq!(tick("- [X] p\n  - [X] a\n  -‸ [X] b\n"), "- [-] p\n  - [X] a\n  -‸ [ ] b\n");
    assert_eq!(tick("- [-] p\n  -‸ [X] a\n  - [ ] b\n"), "- [ ] p\n  -‸ [ ] a\n  - [ ] b\n");
}

#[test]
fn heading_cookie_counts_checkboxes() {
    assert_eq!(tick("* H [/]\n- [ ] a\n-‸ [ ] b\n"), "* H [1/2]\n- [ ] a\n-‸ [X] b\n");
    // Only the top-level boxes of every list in the entry count, never nested ones or a block's.
    assert_eq!(
        tick("* H [%]\n- [X] a\n  - [ ] n\n- plain\n#+begin_example\n- [X] x\n#+end_example\n\n- [ ] c\n-‸ [ ] d\n"),
        "* H [66%]\n- [X] a\n  - [ ] n\n- plain\n#+begin_example\n- [X] x\n#+end_example\n\n- [ ] c\n-‸ [X] d\n"
    );
    // A heading with TODO children still counts boxes when a box ticks (Emacs 30.2 golden).
    assert_eq!(
        tick("* H [0/3]\n‸- [ ] x\n** TODO a\n** TODO b\n"),
        "* H [1/1]\n‸- [X] x\n** TODO a\n** TODO b\n"
    );
    // Only the owning entry: a parent heading's cookie and a sub-heading's stay.
    assert_eq!(
        tick("* H [0/9]\n- [ ] a\n** S [0/0]\n-‸ [ ] b\n"),
        "* H [0/9]\n- [ ] a\n** S [1/1]\n-‸ [X] b\n"
    );
}

#[test]
fn heading_cookie_counts_todo_children_when_present() {
    let t = "* H [0/2]\n** TODO a\n** DONE b\n";
    let dd = d(t);
    assert_eq!(apply_splices(t, &update_heading_cookie(&dd, 0)), "* H [1/2]\n** TODO a\n** DONE b\n");
    let t = "* H [%]\n** TODO a\n*** TODO deep\n** DONE b\n** plain\n";
    assert_eq!(apply_splices(t, &update_heading_cookie(&d(t), 0)), "* H [50%]\n** TODO a\n*** TODO deep\n** DONE b\n** plain\n");
    // No TODO child: the entry's checkboxes.
    let t = "* H [/]\n- [X] a\n- [ ] b\n";
    assert_eq!(apply_splices(t, &update_heading_cookie(&d(t), 0)), "* H [1/2]\n- [X] a\n- [ ] b\n");
    // Correct already: nothing to do.
    let t = "* H [1/2]\n** TODO a\n** DONE b\n";
    assert!(update_heading_cookie(&d(t), 0).is_empty());
}

#[test]
fn cookie_with_no_children_is_0_0() {
    assert_eq!(tick("- p [3/4] [%]\n-‸ [ ] q\n"), "- p [0/0] [0%]\n-‸ [X] q\n");
    assert_eq!(stats("* H [5/9]\n‸text\n"), "* H [0/0]\n‸text\n");
}

#[test]
fn tick_without_cookie_touches_only_box() {
    let (text, at) = split("* H\n- [ ] a\n-‸ [ ] b\ntext\n");
    let r = toggle_checkbox(&d(&text), at).unwrap();
    assert_eq!(r.splices.len(), 1);
    assert_eq!(r.splices[0].to - r.splices[0].from, 1);
    assert_eq!(apply_splices(&text, &r.splices), "* H\n- [ ] a\n- [X] b\ntext\n");
    assert_eq!(r.caret, at);
}

#[test]
fn tick_item_without_checkbox_is_message() {
    // Emacs 30.2: nothing to tick, nothing changes, no error (the list is only repaired).
    let (text, at) = split("- a\n-‸ b\n");
    let r = toggle_checkbox(&d(&text), at).unwrap();
    assert!(r.splices.is_empty());
    assert_eq!(r.caret, at);
    // The repair still rewrites a stale cookie (Emacs 30.2).
    assert_eq!(tick("‸- p [7/9]\n  - [X] a\n  - [ ] b\n"), "‸- p [1/2]\n  - [X] a\n  - [ ] b\n");
    // Blocked ticks say why.
    assert_eq!(tick_err("- [ ] a\n-‸ [ ] p\n  - [ ] c\n"), OpError::CheckboxUnchecked);
    assert_eq!(tick_err("- [ ] a\n-‸ [X] p\n  - [X] c\n"), OpError::CheckboxAllChecked);
    assert_eq!(OpError::CheckboxUnchecked.message(), "Cannot toggle this checkbox: unchecked subitems");
    assert_eq!(OpError::CheckboxAllChecked.message(), "Cannot toggle this checkbox: all subitems checked");
    // The first item at column 0 is Org's other branch: no error, only the repair.
    let (text, at) = split("‸- [ ] p\n  - [ ] c\n");
    assert!(toggle_checkbox(&d(&text), at).unwrap().splices.is_empty());
}

#[test]
fn level_40_heading_cookie() {
    let stars = "*".repeat(40);
    let t = format!("{stars} H [0/1]\n- ‸[ ] a\n");
    assert_eq!(tick(&t), format!("{stars} H [1/1]\n- ‸[X] a\n"));
}

#[test]
fn crlf_cookie_bytes() {
    assert_eq!(
        tick("- [ ] p [0/2]\r\n  ‸- [ ] a\r\n  - [ ] b\r\n"),
        "- [-] p [1/2]\r\n  ‸- [X] a\r\n  - [ ] b\r\n"
    );
    assert_eq!(
        tick("* H [%]\r\n-‸ [ ] a\r\n"),
        "* H [100%]\r\n-‸ [X] a\r\n"
    );
}

#[test]
fn bom_is_kept() {
    assert_eq!(tick("\u{feff}* H [/]\n‸- [ ] a\n"), "\u{feff}* H [1/1]\n‸- [X] a\n");
    assert_eq!(tick("\u{feff}‸- [ ] a [0/0]\n"), "\u{feff}‸- [X] a [0/0]\n");
}

#[test]
fn percent_rounding_matches_emacs() {
    // floor(100 * done / total), as Emacs: 2/3 is 66, 1/6 is 16.
    assert_eq!(tick("- p [%]\n  - [X] a\n  -‸ [ ] b\n  - [ ] c\n"), "- p [66%]\n  - [X] a\n  -‸ [X] b\n  - [ ] c\n");
    assert_eq!(
        tick("- p [%]\n  ‸- [ ] a\n  - [ ] b\n  - [ ] c\n  - [ ] d\n  - [ ] e\n  - [ ] f\n"),
        "- p [16%]\n  ‸- [X] a\n  - [ ] b\n  - [ ] c\n  - [ ] d\n  - [ ] e\n  - [ ] f\n"
    );
}

#[test]
fn ctrl_c_ctrl_c_on_text_is_message() {
    assert_eq!(tick_err("‸just text\n"), OpError::NothingUseful);
    assert_eq!(tick_err("* ‸H [0/1]\n- [ ] a\n"), OpError::NothingUseful);
    assert_eq!(tick_err("- [ ] a\n  ‸more\n"), OpError::NothingUseful);
    assert_eq!(tick_err("#+begin_example\n‸- [ ] a\n#+end_example\n"), OpError::NothingUseful);
    assert_eq!(OpError::NothingUseful.message(), "`C-c C-c' can do nothing useful here");
}

#[test]
fn tick_rewrites_stale_unrelated_cookie() {
    assert_eq!(
        tick("* P\n- x [5/9]\n  - [ ] y\n- [ ] a [0/1]\n  ‸- [ ] b\n"),
        "* P\n- x [0/1]\n  - [ ] y\n- [X] a [1/1]\n  ‸- [X] b\n"
    );
    // A stale cookie in the entry's body text and a stale box elsewhere in the list.
    assert_eq!(
        tick("* H\nprogress [0/9]\n- [ ] a\n-‸ [ ] b\n- [X] z\n  - [ ] k\n"),
        "* H\nprogress [1/3]\n- [ ] a\n-‸ [X] b\n- [ ] z\n  - [ ] k\n"
    );
}

#[test]
fn update_cookies_without_a_tick() {
    assert_eq!(stats("* H [0/2]\n‸- [X] a\n- [ ] b\n"), "* H [1/2]\n‸- [X] a\n- [ ] b\n");
    let (text, at) = split("* H [1/2]\n‸- [X] a\n- [ ] b\n");
    assert!(update_cookies(&d(&text), at).is_empty());
    // On the heading line the TODO children count when there are any.
    assert_eq!(stats("* H‸ [0/2]\n** TODO a\n** DONE b\n"), "* H‸ [1/2]\n** TODO a\n** DONE b\n");
}

#[test]
fn toggle_checkbox_item_presence() {
    let run = |t: &str, add: bool| {
        let (text, at) = split(t);
        let r = toggle_checkbox_item(&d(&text), at, add).unwrap();
        show(&text, &r)
    };
    assert_eq!(run("‸- a\n- b\n", true), "‸- [ ] a\n- b\n");
    assert_eq!(run("‸- a\n- b\n", false), "‸- a\n- b\n");
    assert_eq!(run("‸- [X]   a [1/2]\n  - [ ] b\n", true), "‸-   a [0/1]\n  - [ ] b\n");
    assert_eq!(run("‸1. [@3] a\n", true), "‸1. [@3][ ] a\n");
    assert_eq!(run("‸-\n- b\n", true), "‸- [ ] \n- b\n");
    assert_eq!(run("- [X] p\n  ‸- [X] a\n  - [X] b\n", false), "- [-] p\n  ‸- [ ] a\n  - [X] b\n");
    assert_eq!(run("- [ ] p\n  - [ ] a\n- [ ] q\n  ‸- b\n", true), "- [ ] p\n  - [ ] a\n- [ ] q\n  ‸- [ ] b\n");
    assert_eq!(
        toggle_checkbox_item(&d("text\n"), 0, false).unwrap_err(),
        OpError::NotAtItem
    );
}

/// Tiny deterministic generator, no dependencies.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

fn random_doc(r: &mut Rng) -> String {
    let nl = if r.next(4) == 0 { "\r\n" } else { "\n" };
    let mut s = String::new();
    if r.next(8) == 0 {
        s.push('\u{feff}');
    }
    let pieces = [
        "* H [/]", "** TODO K [%]", "*** DONE é [1/2]", "- [ ] a [0/1]", "  - [X] b", "    - [-] c [%]", "- p [2/3]", "  - [ ] ü",
        "1. [ ] n", "   2) [X] m", "text [3/4] ünï", "", "#+begin_example", "- [X] in block", "#+end_example", ":LOGBOOK:", ":END:", "| [1/2] |",
        "+ [ ] plus", "  continued [x/y] line", "- ", "[%]", "    * [ ] star",
    ];
    for _ in 0..(3 + r.next(14)) {
        s.push_str(pieces[r.next(pieces.len())]);
        s.push_str(nl);
    }
    if r.next(3) == 0 {
        s.truncate(s.len() - nl.len());
    }
    s
}

#[test]
fn splices_stay_within_the_sections_lines() {
    let mut rng = Rng(7);
    let (mut ticks, mut with_cookie) = (0, 0);
    for _ in 0..400 {
        let text = random_doc(&mut rng);
        let doc = d(&text);
        for at in 0..=text.len() {
            if !text.is_char_boundary(at) {
                continue;
            }
            let hs = &doc.outline.headlines;
            // The ops clamp the caret to just after a BOM.
            let eff = at.max(if text.starts_with('\u{feff}') { 3 } else { 0 });
            let owner = hs.iter().rposition(|h| h.line_start <= eff);
            let on_heading = owner.is_some_and(|i| eff < hs[i].next_line || (hs[i].next_line == text.len() && !text.ends_with('\n')));
            let sec_start = owner.map_or(0, |i| hs[i].line_start);
            let sec_end = owner.map_or(0, |i| i + 1).min(hs.len());
            let sec_end = hs.get(sec_end).map_or(text.len(), |h| h.line_start);
            let sec_end = if owner.is_none() { hs.first().map_or(text.len(), |h| h.line_start) } else { sec_end };
            let mut all: Vec<Vec<Splice>> = vec![update_cookies(&doc, at)];
            for res in [toggle_checkbox(&doc, at), toggle_checkbox_item(&doc, at, false), toggle_checkbox_item(&doc, at, true)] {
                if let Ok(r) = res {
                    assert!(r.caret <= text.len() + 64);
                    all.push(r.splices);
                }
            }
            for sp in all {
                ticks += 1;
                for s in &sp {
                    assert!(s.from <= s.to && s.to <= text.len(), "splice out of the text: {s:?} in {text:?}");
                    assert!(s.from >= sec_start.max(if text.starts_with('\u{feff}') { 3 } else { 0 }), "before the section: {s:?} at {at} in {text:?}");
                    assert!(s.to <= sec_end.max(sec_start), "after the section: {s:?} at {at} in {text:?}");
                    assert!(text.is_char_boundary(s.from) && text.is_char_boundary(s.to));
                    assert!(!s.insert.contains('\n'), "an op must not add a line: {s:?}");
                    if on_heading && s.from < hs[owner.unwrap()].next_line {
                        with_cookie += 1;
                    }
                }
                let out = apply_splices(&text, &sp); // must not panic: no overlaps
                // Only digits, box characters and cookies change: line count is the same.
                assert_eq!(out.matches('\n').count(), text.matches('\n').count());
            }
        }
    }
    assert!(ticks > 1000 && with_cookie > 0, "ticks {ticks}, heading cookies {with_cookie}");
}

#[test]
fn ticking_twice_is_a_roundtrip_for_a_leaf() {
    let (text, at) = split("* H [/]\n- [ ] a\n-‸ [ ] b [0/0]\n");
    let r = toggle_checkbox(&d(&text), at).unwrap();
    let t1 = apply_splices(&text, &r.splices);
    let r2 = toggle_checkbox(&d(&t1), r.caret).unwrap();
    assert_eq!(apply_splices(&t1, &r2.splices), "* H [0/2]\n- [ ] a\n- [ ] b [0/0]\n");
}

#[test]
fn tick_leaves_table_cookies_alone() {
    assert_eq!(
        tick("* H\n| [0/5] |\n- [ ] a\n- [ ‸] b\n"),
        "* H\n| [0/5] |\n- [ ] a\n- [X‸] b\n"
    );
}
