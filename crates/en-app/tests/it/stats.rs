//! Writing stats: the pure counter and goal parsing (#265), and the per-section cache (#266).
use en_app::stats::{count_range, goal, reading_time, ring_text, section_counts, Counts, Goal, SelectionStats};
use en_app::workspace::{Args, Workspace};
use en_editor::{EditKind, OrgEditor};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::{Defaults, Document, Splice};
use std::path::Path;

fn doc(text: &str) -> Document {
    Document::parse(text.to_string(), &Defaults::default())
}

fn all(d: &Document) -> Counts {
    count_range(d, 0, d.text.len())
}

fn words(text: &str) -> usize {
    all(&doc(text)).words
}

#[test]
fn counts_prose_not_markup() {
    let text = "* TODO [#A] Alpha beta :tag:\nOne two -- three.\n- [ ] four\n1. [@3] five\n\
                | six | seven eight |\n|-----+-------------|\n#+begin_quote\nnine\n#+end_quote\n\
                #+begin_verse\nten\n#+end_verse\n#+begin_example\n- eleven\n#+end_example\n";
    let c = all(&doc(text));
    // Alpha beta / One two three / four / five / six seven eight / nine / ten / eleven
    assert_eq!(c.words, 13);
    assert_eq!(all(&doc("  ab  cd \n| e | f |\n")), Counts { words: 4, chars: 8, chars_no_space: 6 });
    assert_eq!(all(&doc(&text.replace('\n', "\r\n"))), c);
    assert_eq!(all(&doc(&format!("\u{FEFF}{text}"))), c);
    // A selection starting mid-title.
    let d = doc(text);
    let from = text.find("pha").unwrap();
    assert_eq!(count_range(&d, from, text.find("two").unwrap()), Counts { words: 3, chars: 12, chars_no_space: 10 });
    assert_eq!((reading_time(0), reading_time(230), reading_time(231)), (0, 1, 2));
}

#[test]
fn skips_keywords_drawers_planning_src() {
    let text = ":PROPERTIES:\n:ID: abc\n:END:\n#+title: Not counted\n# a comment\n* Head\n\
                SCHEDULED: <2026-11-25 Wed>\n:PROPERTIES:\n:WORD_GOAL: 10\n:END:\n:LOGBOOK:\nhidden words\n:END:\n\
                #+begin_src rust\nlet x = 1;\n#+end_src\n#+begin_export html\n<p>no</p>\n#+end_export\n\
                #+begin_comment\nno\n#+end_comment\n  #+CAPTION: no\nkept\n";
    assert_eq!(words(text), 2);
    // Unclosed drawers and blocks (closed only past the next headline) are plain text.
    assert_eq!(words(":NOTE:\nalpha beta\n* H\n:END:\n"), 5); // NOTE alpha beta H END
    assert_eq!(words("#+begin_src\ngamma\n"), 2);
}

#[test]
fn link_counts_label_only() {
    let c = all(&doc("[[https://example.com/a-b][the docs]].\n"));
    assert_eq!(c, Counts { words: 2, chars: 9, chars_no_space: 8 });
    // No label: Org shows the target.
    assert_eq!(all(&doc("[[target]]\n")).chars, 6);
    // A filled label broken over two lines.
    assert_eq!(words("see [[https://example.com/x][a long\nlabel]] now\n"), 5);
    let text = "* [[id:123][Title words]]\n";
    let d = doc(text);
    assert_eq!(all(&d).words, 2);
    assert_eq!(count_range(&d, 0, text.find("words").unwrap()).words, 1);
}

#[test]
fn section_counts_sum_to_file_count() {
    let d = doc("pre amble\n* One\nbody [[x][y]]\n** Two\n- item\n* Three\n");
    let sections = section_counts(&d);
    assert_eq!(sections.len(), d.outline.headlines.len() + 1);
    assert_eq!(sections.iter().map(|c| c.words).collect::<Vec<_>>(), [2, 3, 2, 1]);
    let total = all(&d);
    assert_eq!(total.words, 8);
    assert_eq!(sections.iter().map(|c| c.chars).sum::<usize>(), total.chars);
    assert_eq!(sections.iter().map(|c| c.chars_no_space).sum::<usize>(), total.chars_no_space);
}

#[test]
fn goal_from_keyword_and_property() {
    let d = doc("#+begin_example\n#+WORD_GOAL: 1\n#+end_example\n#+word_goal: 5,000\n\
                 * A\n:PROPERTIES:\n:word_goal: 5_000\n:END:\n** B\n");
    assert_eq!(goal(&d, None), Goal::Words(5000));
    assert_eq!(goal(&d, Some(0)), Goal::Words(5000));
    assert_eq!(goal(&d, Some(1)), Goal::None);
    assert_eq!(goal(&d, Some(9)), Goal::None);
    assert_eq!(goal(&doc("#+WORD_GOAL: 250\n"), None), Goal::Words(250));
    assert_eq!(goal(&doc("text\n"), None), Goal::None);
    assert_eq!(ring_text(3180, 5000), "3,180 words of at least 5,000");
    assert_eq!(ring_text(5412, 5000), "5,412 words, goal 5,000 reached");
    assert_eq!(ring_text(5000, 5000), "5,000 words, goal 5,000 reached");
}

#[test]
fn invalid_goal_no_panic() {
    for raw in ["0", "-5", "lots", "", "5,00", ",500", "99999999999999999999999", "５０００"] {
        let d = doc(&format!("#+WORD_GOAL: {raw}\n"));
        assert_eq!(goal(&d, None), Goal::Invalid(raw.to_string()));
    }
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    ed: Entity<OrgEditor>,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

/// A workspace with `text` open as `a.org`.
fn open(cx: &mut TestAppContext, text: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), text).unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    let ed = ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    Fx { win, ws, ed, _dirs: (root, data) }
}

impl Fx {
    /// The cache agrees with a full count of the editor's text; the sections the last update counted.
    fn check(&self, cx: &mut TestAppContext, step: &str) -> usize {
        cx.run_until_parked();
        let d = self.ed.read_with(cx, |e, cx| doc(e.text(cx)));
        let (sections, total, file_goal, recounted) = self.ws.read_with(cx, |w, _| {
            let c = w.writing_stats().expect("stats");
            (c.sections(), c.total(), c.goal(), c.recounted())
        });
        assert_eq!(sections, section_counts(&d), "{step}");
        assert_eq!(total, all(&d), "{step}");
        assert_eq!(file_goal, goal(&d, None), "{step}");
        recounted
    }

    /// Replaces the first `old` with `new` as one command.
    fn replace(&self, cx: &mut TestAppContext, old: &str, new: &str) {
        self.ed.update(cx, |e, cx| replace(e, old, new, cx));
    }
}

fn replace(e: &mut OrgEditor, old: &str, new: &str, cx: &mut gpui_kit::Context<OrgEditor>) {
    let from = e.text(cx).find(old).expect(old);
    let splice = Splice { from, to: from + old.len(), insert: new.to_string() };
    assert!(e.apply(vec![splice], from + new.len(), EditKind::Op, cx));
}

const SECTIONS: &str = "#+STARTUP: showall\nintro words\n* One\nalpha beta\n* Two\ngamma delta\n* Three\nepsilon\n";

#[gpui_kit::test]
fn typing_recounts_one_section(cx: &mut TestAppContext) {
    let fx = open(cx, SECTIONS);
    assert_eq!(fx.check(cx, "open"), 4);
    for key in ["x", "y", " "] {
        fx.ed.update(cx, |e, cx| {
            e.set_point(e.text(cx).find("delta").unwrap(), cx);
            assert!(e.insert_at_point(key, cx));
        });
        assert_eq!(fx.check(cx, key), 1, "only the typed section is counted");
    }
}

#[gpui_kit::test]
fn cache_matches_full_count_after_edits(cx: &mut TestAppContext) {
    let fx = open(cx, SECTIONS);
    fx.replace(cx, "beta\n", "beta\n** New heading here\nbody of new\n");
    fx.check(cx, "insert a headline");
    fx.replace(cx, "** New", "New");
    fx.check(cx, "delete its stars");
    fx.replace(cx, "intro", "a longer intro");
    fx.check(cx, "edit the preamble");
    fx.replace(cx, "gamma", "#+WORD_GOAL: 50\ngamma");
    fx.check(cx, "add a goal");
    fx.replace(cx, "GOAL: 50", "GOAL: 75");
    fx.check(cx, "change the goal");
    // Two applies in one update: both sections are counted, not the whole file.
    fx.ed.update(cx, |e, cx| {
        replace(e, "alpha", "alpha and more", cx);
        replace(e, "epsilon", "epsilon zeta", cx);
    });
    assert_eq!(fx.check(cx, "two applies"), 2);
    fx.ed.update(cx, |e, cx| e.undo(cx));
    fx.check(cx, "undo");
    // A reload emits no `Edited`.
    fx.ed.update(cx, |e, cx| {
        e.reload_document(doc("* Reloaded\nnew text\n"), false, cx);
    });
    fx.check(cx, "reload");
}

#[gpui_kit::test]
fn large_selection_counted_off_thread(cx: &mut TestAppContext) {
    let fx = open(cx, &format!("#+STARTUP: showall\n* A\n{}", "alpha beta\n".repeat(30_000)));
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("editor::select_all", window, cx)))
        .unwrap()
        .unwrap();
    // The window update has flushed its effects; the background executor has not run yet.
    let pending = fx.ws.read_with(cx, |w, _| w.selection_stats());
    assert_eq!(pending, SelectionStats::Pending);
    assert_eq!(pending.words_text().as_deref(), Some("\u{2026}"));
    cx.run_until_parked();
    let d = fx.ed.read_with(cx, |e, cx| doc(e.text(cx)));
    let done = fx.ws.read_with(cx, |w, _| w.selection_stats());
    assert_eq!(done, SelectionStats::Done(all(&d)));
    assert_eq!(done.words_text().as_deref(), Some("60,001"));
}
