# emacsnext Plan 1 — Org core and index — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A GUI-free Rust core that parses Org files losslessly into an outline, runs outline edits as byte
splices, and indexes a whole Org folder fast (with a cache), proven against the user's real files by a CLI
check and timed on Windows.

**Architecture:** One Cargo workspace. `org-core` (no dependencies) holds in-file settings, the headline
scanner with an offset-based pre-order tree (ezwrite's `outline_ops` design, re-done for Org), property
drawers and pure edit ops returning `Splice`s. `org-index` walks a folder, keeps per-file entries and an
ID map, caches to app data and refreshes by stat. `org-fixtures` generates synthetic files; `en-cli`
runs the corpus check, benchmarks and index timing.

**Tech Stack:** Rust 1.99 (edition 2024), `walkdir 2`, `notify 8`, `serde`/`serde_json 1`, `dirs 6`,
`blake3 1`, `tempfile 3` (dev). Windows builds with `cargo.exe` from WSL.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md` (roadmap:
`docs/superpowers/plans/2026-11-17-emacsnext-roadmap.md`; this is plan 1, spec milestones 1–2).

## Global Constraints

- No GPUI or UI code in this plan. `org-core` has zero dependencies.
- The source text is the truth: nothing is ever re-emitted from the tree. All offsets are byte offsets
  into a `&str`. Ops return `Splice`s; untouched bytes stay exactly as they were.
- No heading depth cap (Org has none; ezwrite's cap of 6 must not be copied).
- Line endings: a file's own style is kept. Any newline an op adds is `"\r\n"` if the file's first line
  ending is CRLF, else `"\n"`.
- A UTF-8 BOM is preserved and never moved; the first line counts as starting after it.
- Never write into `~/org` or the Windows Documents\org folder. Both may be read by anyone, including
  agents, and quoted in failure output. Corpus content is never committed.
- File writes happen only in `crates/org-index/src/cache.rs` (app data) and in fixture generation
  (`crates/en-cli/src/gen.rs`, `// gate: allowed`). Test code writing into a tempdir marks each such
  line `// gate: allowed`. The gate greps for this.
- Org source and tests in `reference/` are behaviour reference only: no code or test text copied.
  Grammar per `reference/worg/org-syntax.org`.
- `RUSTFLAGS=-D warnings`; every crate `publish = false`; no LICENSE file (the user chooses later).
- Default TODO keywords: `TODO | DONE`. Default index root: `~/org`. Cache dir default:
  `dirs::data_local_dir()/emacsnext/`.
- **Sibling rule (Org's, not ezwrite's):** `next_sibling`/`prev_sibling` link adjacent children of the
  same parent **only when they have the same level**. In `* A\n*** deep\n** mid\n`, `deep` and `mid`
  are both children of `A` but not siblings; moving `deep` down is `NoSibling` (Org: "Cannot move past
  superior level"). Plan 4's sidebar drag inherits this rule.
- Public types derive `Debug, Clone, PartialEq, Eq` (plus `Copy` for `OpError` and `RefileTarget`,
  `Default` for `Defaults`); `org-fixtures` is a dev-dependency of `org-core`, `org-index` and `en-cli`
  (`org-core`'s zero-dependency rule is for normal dependencies).
- `apply_splices` sorts by `(from, to)`, so a zero-width insert at a removal's start is legal; it panics
  only on a real overlap.
- Levels are `usize` everywhere, including `HeadingEntry.level` (no truncation on deep files).
- `IndexOptions.cache_dir: None` means no cache. `en-cli` fills in the default folder unless `--no-cache`.
- `en-cli` refuses a `--cache-dir` or `gen-fixtures` out-dir inside `~/org`,
  `/mnt/c/Users/<user>/Documents/org` or the root being indexed, and refuses a non-empty `gen-fixtures`
  out-dir (the cache dir is reused across runs). Lines calling `create_dir_all` in tests and `gen.rs` are
  marked `// gate: allowed` too.
- Index ignores: any path component starting with `.`; file names starting with `.#`; `#…#`; ending in
  `~`; ending in `.emacsnext-tmp`; anything not ending in `.org`.

## Review Focus

1. **CRLF files.** Titles and tags exclude the `\r`; a headline line ending `:tag:\r\n` still has its tags;
   ops that add a newline add `\r\n`. → tests in Tasks 4 and 6.
2. **A BOM at the start.** `\u{FEFF}* Heading` is a level-1 headline at offset 3; ops on it never move or
   drop the BOM. → Tasks 4 and 6.
3. **Last subtree without a trailing newline.** Moving it up, refiling it, or inserting after it must not
   glue two lines together. → Tasks 6 and 7.
4. **Lines that look like headlines but aren't.** `*bold* text`, `***` alone, ` * indented`, `*\tTab`,
   `,* escaped` inside a block. → Task 4.
5. **A corrupt or stale cache, and files deleted or turned non-UTF-8 between runs.** The index rebuilds or
   skips, never panics. → Task 10a.

---

### Task 1: Workspace, gate, dev notes

**Files:**
- Create: `Cargo.toml`, `crates/org-core/Cargo.toml`, `crates/org-core/src/lib.rs`, `CLAUDE.md`
- Check: `tools/gate.sh` (already written at loop setup with Step 2's stages; `.gitignore` already
  ignores `.superpowers/`). Fix it only if it differs from Step 2.

**Interfaces:**
- Produces: workspace `members = ["crates/*"]`, `resolver = "3"`, `[workspace.package] edition = "2024"`,
  `[profile.dev.package."*"] opt-level = 3`, `[profile.release] debug = "line-tables-only"`.
  `tools/gate.sh [--full]` exits 0 on pass.

- [ ] **Step 1:** Create the workspace and an empty `org-core` lib with one test `smoke() { assert_eq!(2 + 2, 4) }`.
- [ ] **Step 2:** Check `tools/gate.sh` (already present) against this: modelled on `~/gitrepos/ezwrite/tools/gate.sh` (stage logging,
  stop at first failure), with `CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/emacsnext/target}"`
  and `RUSTFLAGS="-D warnings"`. Quick tier stages: `cargo-build` (`cargo build --workspace --all-targets`),
  `cargo-test` (`cargo test --workspace`), `fs-write-grep`:
  `! grep -rnE "fs::write|File::create|File::options|OpenOptions|fs::rename|\\brename\\(|hard_link|create_dir_all|remove_file|remove_dir|fs::copy" crates --include=*.rs | grep -v "^crates/org-index/src/cache.rs" | grep -v "// gate: allowed"`.
  `--full` adds `perf` (`cargo test --release --workspace -- --ignored`), `corpus` (runs
  `en-cli check` on each of `~/org` and `/mnt/c/Users/<user>/Documents/org` that exists; added as a no-op
  until Task 8b), `windows-build` (`tools/run-windows.sh --build`, skipped until Task 11 creates it).
- [ ] **Step 3:** Write `CLAUDE.md`: what the repo is, the spec/roadmap/plan paths, the Global
  Constraints above as rules, how to run the gate.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `chore: workspace, gate, dev notes`.

### Task 2: org-fixtures — edge cases and the synthetic journal

**Files:**
- Create: `crates/org-fixtures/Cargo.toml`, `crates/org-fixtures/src/lib.rs`, `crates/org-fixtures/tests/shape.rs`

**Interfaces:**
- Produces: `pub fn journal(target_bytes: usize, seed: u64) -> String`;
  `pub fn edge_cases() -> Vec<(&'static str, String)>` (name, content).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn journal_is_deterministic_and_sized() {
    let a = org_fixtures::journal(3_500_000, 7);
    assert_eq!(a, org_fixtures::journal(3_500_000, 7));
    assert!((3_400_000..3_700_000).contains(&a.len()));
}
#[test] fn journal_has_dia_shape() {
    let j = org_fixtures::journal(3_500_000, 7);
    let count = |stars: &str| j.lines().filter(|l| l.starts_with(stars) && l[stars.len()..].starts_with(' ')).count();
    assert!(count("*") >= 14 && count("**") >= 700 && count("***") >= 600 && count("****") >= 600 && count("*****") >= 20);
    assert!(j.contains(":PROPERTIES:") && j.contains(":ID:") && j.contains("[[id:"));
    assert!(j.contains("#+begin_src") && j.contains("| ") && j.contains(":important:"));
    assert!(j.contains('é') && j.contains('ñ'));
}
#[test] fn edge_cases_cover_review_focus() {
    let names: Vec<_> = org_fixtures::edge_cases().into_iter().map(|(n, _)| n).collect();
    for n in ["crlf", "bom", "no-final-newline", "lookalikes", "deep", "custom-todo", "empty", "preamble-only"] {
        assert!(names.contains(&n), "missing {n}");
    }
}
```

- [ ] **Step 2:** Run `cargo test -p org-fixtures`. Expected: FAIL (crate has no functions).
- [ ] **Step 3:** Implement. `journal`: a seeded LCG (no `rand`), level-1 years, level-2 dated entries
  (`** March 3, 2015` style, some with `:important:` tags), levels 3–5 below, Spanish and English
  paragraphs with accents, some entries with a property drawer holding `:ID:` (UUID-shaped from the LCG)
  and `[[id:…][…]]` links to earlier IDs, occasional tables and `#+begin_src` blocks. Stop at the first
  entry boundary past `target_bytes`. `edge_cases`: `crlf` (CRLF throughout, tags on headlines), `bom`
  (BOM then `* Heading`), `no-final-newline` (last line a level-2 headline body with no `\n`),
  `lookalikes` (the Review Focus 4 lines plus a real headline after each), `deep` (levels 1..=40),
  `custom-todo` (`#+TODO: NEXT WAIT(w@) | DONE(d) CANCELLED` and `#+TODO: BUG | FIXED`), `empty` (`""`),
  `preamble-only` (keywords and text, no headline).
- [ ] **Step 4:** Run `cargo test -p org-fixtures`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(fixtures): synthetic journal and edge cases`.

### Task 3: In-file settings

**Files:**
- Create: `crates/org-core/src/settings.rs`, `crates/org-core/tests/settings.rs`
- Modify: `crates/org-core/src/lib.rs` (pub mod + re-exports)

**Interfaces:**
- Produces:
  - `pub struct TodoSeq { pub active: Vec<String>, pub done: Vec<String> }`
  - `pub enum Startup { Overview, Content, ShowAll, ShowEverything, ShowLevels(u8) }`
  - `pub struct Defaults { pub todo: Vec<TodoSeq> }` with `impl Default` = one seq `TODO | DONE`
  - `pub struct FileSettings { pub todo: Vec<TodoSeq>, pub startup: Option<Startup>, pub title: Option<String>, pub filetags: Vec<String>, pub tags: Vec<String>, pub properties: Vec<(String, String)> }`
  - `pub fn file_settings(text: &str, defaults: &Defaults) -> FileSettings`
  - `impl FileSettings { pub fn is_keyword(&self, w: &str) -> bool; pub fn is_done(&self, w: &str) -> bool; pub fn seq_of(&self, w: &str) -> Option<&TodoSeq> }`

- [ ] **Step 1: Write the failing tests** (in `tests/settings.rs`)

```rust
use org_core::*;
fn fs(t: &str) -> FileSettings { file_settings(t, &Defaults::default()) }
#[test] fn defaults_apply_without_todo_lines() {
    let s = fs("* TODO x\n");
    assert!(s.is_keyword("TODO") && s.is_done("DONE") && !s.is_keyword("NEXT"));
}
#[test] fn todo_lines_replace_defaults_and_strip_fast_keys() {
    let s = fs("#+TODO: NEXT WAIT(w@) | DONE(d) CANCELLED\n#+todo: BUG | FIXED\n");
    assert_eq!(s.todo.len(), 2);
    assert_eq!(s.todo[0].active, ["NEXT", "WAIT"]); assert_eq!(s.todo[0].done, ["DONE", "CANCELLED"]);
    assert!(!s.is_keyword("TODO") && s.is_done("FIXED"));
}
#[test] fn no_bar_means_last_is_done() { let s = fs("#+SEQ_TODO: A B C\n"); assert_eq!(s.todo[0].done, ["C"]); }
#[test] fn startup_last_word_wins() {
    assert_eq!(fs("#+STARTUP: indent overview\n#+STARTUP: show3levels\n").startup, Some(Startup::ShowLevels(3)));
    assert_eq!(fs("#+startup: showeverything\n").startup, Some(Startup::ShowEverything));
    assert_eq!(fs("#+STARTUP: fold\n").startup, Some(Startup::Overview));
    assert_eq!(fs("#+STARTUP: nofold\n").startup, Some(Startup::ShowAll));
}
#[test] fn title_filetags_tags_property() {
    let s = fs("#+TITLE: The Garden\n#+title: Journal\n#+FILETAGS: :plants:beds:\n#+TAGS: work home\n#+PROPERTY: header-args :results output\n");
    assert_eq!(s.title.as_deref(), Some("The Garden Journal"));
    assert_eq!(s.filetags, ["plants", "beds"]); assert_eq!(s.tags, ["work", "home"]);
    assert_eq!(fs("#+TAGS: work(w) home(h) { @a(a) @b }\n").tags, ["work", "home", "@a", "@b"]);
    assert_eq!(s.properties, [("header-args".to_string(), ":results output".to_string())]);
}
#[test] fn keywords_inside_blocks_are_ignored() {
    assert!(fs("#+begin_example\n#+TODO: X | Y\n#+end_example\n").is_keyword("TODO"));
}
```

- [ ] **Step 2:** Run `cargo test -p org-core --test settings`. Expected: FAIL (unresolved names).
- [ ] **Step 3:** Implement in `settings.rs`. Keyword lines are `^[ \t]*#\+KEY:[ \t]*value` with KEY
  case-insensitive; skip lines between `#+begin_*` and the matching `#+end_*` (case-insensitive). TODO
  keys: `TODO`, `SEQ_TODO`, `TYP_TODO`; strip a trailing `(...)` from each word. STARTUP words:
  `overview`/`fold`, `content`, `showall`/`nofold`, `showeverything`, `show2levels`..`show5levels`;
  other words ignored. FILETAGS splits on `:` and whitespace. TAGS splits on whitespace, strips `(k)`
  fast keys and drops `{`, `}` and `:` group markers.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): in-file settings`.

### Task 4: Headline scanner and outline tree

**Files:**
- Create: `crates/org-core/src/outline.rs`, `crates/org-core/src/scan.rs`, `crates/org-core/tests/scan.rs`
- Modify: `crates/org-core/src/lib.rs`

**Interfaces:**
- Consumes: `FileSettings` (Task 3).
- Produces (all ranges `std::ops::Range<usize>`, byte offsets):
  - `pub struct Headline { pub level: usize, pub line_start: usize, pub line_end: usize /* before \r\n or \n */, pub next_line: usize, pub keyword: Option<Range<usize>>, pub priority: Option<Range<usize>> /* "[#A]" */, pub commented: bool, pub title: Range<usize>, pub tags: Option<Range<usize>> /* ":a:b:" */, pub planning: Option<Range<usize>>, pub properties: Option<PropertyDrawer>, pub subtree_end: usize, pub subtree_end_idx: usize /* exclusive; == headlines.len() for the last subtree */, pub parent: Option<usize>, pub first_child: Option<usize>, pub next_sibling: Option<usize>, pub prev_sibling: Option<usize> }`
    (`planning` and `properties` are filled by Task 5; this task leaves them `None`.)
  - `pub struct Property { pub key: String, pub value: String, pub line: Range<usize> }` and
    `pub struct PropertyDrawer { pub range: Range<usize> /* start of :PROPERTIES: line .. after :END: line */, pub entries: Vec<Property> }`
    are defined here in `outline.rs`; Task 5 fills them.
  - `pub trait HeadingScanner { fn scan(&self, text: &str) -> Outline; }` and
    `pub struct OrgScanner<'a> { pub settings: &'a FileSettings }` implementing it via `parse_outline`
    (the spec's seam for a later Markdown scanner; ops depend only on `Outline`, never on Org syntax
    beyond the star run).
  - `pub struct Outline { pub headlines: Vec<Headline>, pub preamble_end: usize, pub file_properties: Option<PropertyDrawer>, pub bom: bool, pub crlf: bool }`
  - `pub fn parse_outline(text: &str, settings: &FileSettings) -> Outline`
  - `impl Headline { pub fn tag_list<'a>(&self, text: &'a str) -> Vec<&'a str> }`
  - In `outline.rs`: `pub fn heading_index_at(o: &Outline, offset: usize) -> Option<usize>`,
    `pub fn subtree_range(o: &Outline, idx: usize) -> Range<usize>`,
    `pub fn is_descendant(o: &Outline, ancestor: usize, candidate: usize) -> bool`,
    `pub fn outline_path<'a>(o: &Outline, text: &'a str, idx: usize) -> Vec<&'a str>` (titles, root first).

- [ ] **Step 1: Write the failing tests** (`tests/scan.rs`; helper `p(t) -> Outline` with default settings)

```rust
#[test] fn full_headline() {
    let t = "**** TODO [#A] COMMENT Title words :tag:a2%:\n";
    let h = &p(t).headlines[0];
    assert_eq!(h.level, 4); assert_eq!(&t[h.keyword.clone().unwrap()], "TODO");
    assert_eq!(&t[h.priority.clone().unwrap()], "[#A]"); assert!(h.commented);
    assert_eq!(&t[h.title.clone()], "Title words"); assert_eq!(h.tag_list(t), ["tag", "a2%"]);
}
#[test] fn numeric_priority_and_unknown_keyword() {
    let t = "* NEXT [#27] x\n"; let h = &p(t).headlines[0];
    assert!(h.keyword.is_none()); assert_eq!(&t[h.title.clone()], "NEXT [#27] x");
    let t2 = "* [#27] x\n"; assert_eq!(&t2[p(t2).headlines[0].priority.clone().unwrap()], "[#27]");
}
#[test] fn keyword_only_and_empty_title() {
    let t = "** DONE\n* \n"; let o = p(t);
    assert_eq!(&t[o.headlines[0].keyword.clone().unwrap()], "DONE"); assert!(o.headlines[0].title.is_empty());
    assert_eq!(o.headlines[1].level, 1);
}
#[test] fn unicode_title_and_tags_are_on_char_boundaries() {
    let t = "** March 3, 2015 El paseo hasta llegar al Faro                :important:\n** Año nuevo :viaje_ñ:\n";
    let o = p(t);
    assert_eq!(&t[o.headlines[0].title.clone()], "March 3, 2015 El paseo hasta llegar al Faro");
    assert_eq!(o.headlines[1].tag_list(t), ["viaje_ñ"]);
}
#[test] fn tree_links_and_subtrees() {
    let t = "pre\n* A\n** A1\n*** A1a\n** A2\n* B\n";
    let o = p(t);
    assert_eq!(o.preamble_end, 4);
    assert_eq!(o.headlines[0].first_child, Some(1)); assert_eq!(o.headlines[1].next_sibling, Some(3));
    assert_eq!(o.headlines[3].prev_sibling, Some(1)); assert_eq!(o.headlines[2].parent, Some(1));
    assert_eq!(subtree_range(&o, 0), 4..t.find("* B").unwrap()); assert_eq!(o.headlines[4].subtree_end, t.len());
    assert_eq!(o.headlines[0].subtree_end_idx, 4);
    assert_eq!(outline_path(&o, t, 2), ["A", "A1", "A1a"]);
    assert_eq!(heading_index_at(&o, 0), None); assert_eq!(heading_index_at(&o, t.len()), Some(4));
}
#[test] fn level_jump_and_deep() {
    let t = "* A\n*** deep\n** mid\n"; let o = p(t);
    assert_eq!(o.headlines[1].parent, Some(0)); assert_eq!(o.headlines[2].parent, Some(0));
    assert_eq!(o.headlines[1].next_sibling, None); assert_eq!(o.headlines[2].prev_sibling, None);
    assert_eq!(o.headlines[0].first_child, Some(1));
    let (_, d) = org_fixtures::edge_cases().into_iter().find(|(n, _)| *n == "deep").unwrap();
    assert_eq!(p(&d).headlines.iter().map(|h| h.level).max(), Some(40));
}
// Review Focus 1
#[test] fn crlf() {
    let t = "* TODO A :x:\r\nbody\r\n** B\r\n"; let o = p(t);
    assert!(o.crlf); let h = &o.headlines[0];
    assert_eq!(&t[h.title.clone()], "A"); assert_eq!(h.tag_list(t), ["x"]);
    assert_eq!(&t[h.line_end..h.next_line], "\r\n");
}
// Review Focus 2
#[test] fn bom() {
    let t = "\u{FEFF}* Heading\n"; let o = p(t);
    assert!(o.bom); assert_eq!(o.headlines[0].line_start, 3); assert_eq!(o.preamble_end, 3);
}
// Review Focus 4
#[test] fn lookalikes_are_not_headlines() {
    let t = "*bold* text\n***\n * indented\n*\tTab\n#+begin_src org\n,* escaped\n#+end_src\n* Real\n";
    let o = p(t); assert_eq!(o.headlines.len(), 1); assert_eq!(&t[o.headlines[0].title.clone()], "Real");
}
#[test] fn extra_whitespace_around_parts() {
    let t = "*   TODO  A   :x:  \t\n"; let h = &p(t).headlines[0];
    assert_eq!(&t[h.keyword.clone().unwrap()], "TODO"); assert_eq!(&t[h.title.clone()], "A"); assert_eq!(h.tag_list(t), ["x"]);
}
#[test] fn no_final_newline() { let t = "* A\n** B"; let o = p(t); assert_eq!(o.headlines[1].next_line, t.len()); }
```

- [ ] **Step 2:** Run `cargo test -p org-core --test scan`. Expected: FAIL.
- [ ] **Step 3:** Implement `parse_outline` as one pass over lines (`memchr`-style byte search for `\n`
  is fine with std `find`). A headline is a line (after the BOM on line 1) matching `^\*+ ` — stars then a
  space, nothing before the stars. After the stars: optional keyword (a word in `settings`, followed by
  space or end of line), optional priority `[#X]` with X in `A..=Z` or `0..=64`, optional `COMMENT`
  word, title, optional tags `:tag:…:` at the end preceded by whitespace (tag chars: Unicode alphanumerics
  and `_@#%`), which may be followed by trailing spaces/tabs. Runs of spaces/tabs between the parts are
  allowed. Title is trimmed of surrounding spaces/tabs. Tree links via a stack of open ancestors, with
  siblings per the Sibling rule in Global Constraints;
  `subtree_end` = `line_start` of the next headline with `level <= this.level`, else `text.len()`.
  `crlf` = first line ending is `\r\n`.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): headline scanner and outline tree`.

### Task 5: Planning lines, property drawers, Document

**Files:**
- Create: `crates/org-core/src/drawer.rs`, `crates/org-core/src/document.rs`, `crates/org-core/tests/drawer.rs`
- Modify: `crates/org-core/src/scan.rs`, `crates/org-core/src/lib.rs`

**Interfaces:**
- Consumes: Task 3, Task 4.
- Produces (fills `Property`/`PropertyDrawer` from Task 4):
  - `pub struct Document { pub text: String, pub settings: FileSettings, pub outline: Outline }`
  - `impl Document { pub fn parse(text: String, defaults: &Defaults) -> Document; pub fn property(&self, idx: Option<usize>, key: &str) -> Option<&str> /* None idx = file-level drawer */; pub fn id(&self, idx: Option<usize>) -> Option<&str>; pub fn newline(&self) -> &'static str }`
  - `pub fn properties_with_file_level<'a>(doc: &'a Document, idx: usize) -> Vec<(&'a str, &'a str, bool /* from #+PROPERTY or file drawer */)>`

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn planning_then_drawer() {
    let t = "* TODO A\nSCHEDULED: <2026-11-17 Tue> DEADLINE: <2026-11-20 Fri>\n:PROPERTIES:\n:ID:       abc-123\n:CUSTOM_ID: a\n:END:\nbody\n";
    let d = Document::parse(t.into(), &Defaults::default()); let h = &d.outline.headlines[0];
    assert!(t[h.planning.clone().unwrap()].starts_with("SCHEDULED:"));
    let pd = h.properties.as_ref().unwrap();
    assert_eq!(&t[pd.range.clone()], ":PROPERTIES:\n:ID:       abc-123\n:CUSTOM_ID: a\n:END:\n");
    assert_eq!(d.id(Some(0)), Some("abc-123")); assert_eq!(d.property(Some(0), "custom_id"), Some("a"));
}
#[test] fn drawer_not_directly_after_headline_is_not_properties() {
    let d = Document::parse("* A\ntext\n:PROPERTIES:\n:ID: x\n:END:\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].properties.is_none());
}
#[test] fn file_level_drawer_is_an_org_roam_file_node() {
    let d = Document::parse("# comment\n:PROPERTIES:\n:ID: file-1\n:END:\n#+title: Note\n* H\n".into(), &Defaults::default());
    assert_eq!(d.id(None), Some("file-1"));
}
#[test] fn plus_keys_and_empty_values() {
    let d = Document::parse("* A\n:PROPERTIES:\n:VAR: a\n:VAR+: b\n:EMPTY:\n:END:\n".into(), &Defaults::default());
    assert_eq!(d.property(Some(0), "VAR"), Some("a b")); assert_eq!(d.property(Some(0), "EMPTY"), Some(""));
}
#[test] fn planning_with_trailing_text_still_counts() {
    let d = Document::parse("* A\nSCHEDULED: <2026-11-17 Tue> some note\n:PROPERTIES:\n:ID: x\n:END:\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].planning.is_some()); assert_eq!(d.id(Some(0)), Some("x"));
}
#[test] fn drawer_with_a_non_property_line_is_rejected_and_markers_ignore_case() {
    let d = Document::parse("* A\n:PROPERTIES:\nnot a property\n:END:\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].properties.is_none());
    let d2 = Document::parse("* A\n:properties:\n:ID: y\n:end:\n".into(), &Defaults::default());
    assert_eq!(d2.id(Some(0)), Some("y"));
}
#[test] fn keyword_before_file_drawer_means_none() {
    let d = Document::parse("#+title: T\n:PROPERTIES:\n:ID: f\n:END:\n".into(), &Defaults::default());
    assert_eq!(d.id(None), None);
}
#[test] fn unterminated_drawer_is_ignored() {
    let d = Document::parse("* A\n:PROPERTIES:\n:ID: x\n* B\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].properties.is_none()); assert_eq!(d.outline.headlines.len(), 2);
}
#[test] fn file_level_values_are_marked() {
    let d = Document::parse("#+PROPERTY: Effort 1:00\n* A\n:PROPERTIES:\n:ID: x\n:END:\n".into(), &Defaults::default());
    let ps = properties_with_file_level(&d, 0);
    assert!(ps.contains(&("ID", "x", false)) && ps.contains(&("Effort", "1:00", true)));
}
#[test] fn crlf_newline() { assert_eq!(Document::parse("* A\r\n".into(), &Defaults::default()).newline(), "\r\n"); }
```

- [ ] **Step 2:** Run `cargo test -p org-core --test drawer`. Expected: FAIL.
- [ ] **Step 3:** Implement. Planning: the line right after the headline, if (after optional
  whitespace) it starts with `SCHEDULED:`, `DEADLINE:` or `CLOSED:`. Property drawer: the line right
  after the headline or the planning line is `:PROPERTIES:` (case-insensitive, optional surrounding
  whitespace); every line until `:END:` (case-insensitive) must be a node property `:KEY: value`,
  `:KEY+: value` or `:KEY:`; it must close before the next headline; otherwise there is no property
  drawer. File-level drawer: the first line of the preamble that is neither blank nor a comment (`#`
  followed by a space or end of line) is `:PROPERTIES:`; a `#+…` keyword line before it means none. Key lookup is case-insensitive; `KEY+` appends with a space.
- [ ] **Step 4:** Run the tests and the Task 4 tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): planning, property drawers, Document`.

### Task 6: Outline ops — relevel, move, insert, delete

**Files:**
- Create: `crates/org-core/src/ops/mod.rs`, `ops/splice.rs`, `ops/relevel.rs`, `ops/move_sibling.rs`,
  `ops/edit.rs`, `crates/org-core/tests/ops.rs`
- Modify: `crates/org-core/src/lib.rs`

Port the shape of `~/gitrepos/ezwrite/.worktrees/native-windows/native/crates/ezw-core/src/outline_ops/`
(`types.rs`, `splice.rs`, `ops/`), not its Markdown details: no depth cap, no seam whitespace
normalisation (ezwrite's `whitespace.rs` is not ported), stars instead of `#`.

**Interfaces:**
- Consumes: `Document` (Task 5).
- Produces:
  - `pub struct Splice { pub from: usize, pub to: usize, pub insert: String }`
  - `pub enum OpError { AlreadyTopLevel, NoSibling, NotOnHeading, InvalidTarget, NoTodoKeywords }` with `pub fn message(self) -> &'static str`
  - `pub struct OpResult { pub splices: Vec<Splice>, pub caret: usize }`
  - `pub fn apply_splices(text: &str, splices: &[Splice]) -> String` (sorted, panics on overlap)
  - `pub fn promote(doc: &Document, caret: usize) -> Result<OpResult, OpError>`; `demote`,
    `promote_subtree`, `demote_subtree` (same signature)
  - `pub fn move_up(doc: &Document, caret: usize) -> Result<OpResult, OpError>`; `move_down`
  - `pub fn insert_heading(doc: &Document, caret: usize) -> OpResult` (new sibling after the current
    subtree at the same level, empty title, caret after `"* "`; in the preamble: level 1 at `preamble_end`)
  - `pub fn delete_subtree(doc: &Document, caret: usize) -> Result<OpResult, OpError>`

- [ ] **Step 1: Write the failing tests.** Helpers in `crates/org-core/tests/common/mod.rs`, shared
  with Task 7: `pub fn run(t: &str, f: impl Fn(&Document) -> Result<OpResult, OpError>) -> String`
  (parse with defaults, run, `apply_splices`; panics on `Err`) and
  `pub fn err(t: &str, f: impl Fn(&Document) -> Result<OpResult, OpError>) -> OpError`.

```rust
#[test] fn demote_subtree_touches_only_stars() {
    let t = "* A\n** B\ntext * not\n* C\n";
    assert_eq!(run(t, |d| demote_subtree(d, 0)), "** A\n*** B\ntext * not\n* C\n");
}
#[test] fn promote_top_level_errors() { assert_eq!(err("* A\n", |d| promote(d, 0)), OpError::AlreadyTopLevel); }
#[test] fn demote_has_no_cap() { let t = format!("{} x\n", "*".repeat(40)); assert!(run(&t, |d| demote(d, 0)).starts_with(&"*".repeat(41))); }
#[test] fn move_swaps_whole_subtrees_with_their_blank_lines() {
    let t = "* A\na\n\n* B\nb\n";
    assert_eq!(run(t, |d| move_down(d, 0)), "* B\nb\n* A\na\n\n");
}
#[test] fn move_past_superior_level_is_no_sibling() {
    assert_eq!(err("* A\n*** deep\n** mid\n", |d| move_down(d, 4)), OpError::NoSibling);
}
#[test] fn move_up_first_sibling_errors() { assert_eq!(err("* A\n* B\n", |d| move_up(d, 0)), OpError::NoSibling); }
// Review Focus 3
#[test] fn move_up_last_subtree_without_final_newline() {
    assert_eq!(run("* A\n* B", |d| move_up(d, 4)), "* B\n* A\n");
}
// Review Focus 1
#[test] fn insert_heading_uses_crlf() {
    assert_eq!(run("* A\r\nx\r\n", |d| Ok(insert_heading(d, 0))), "* A\r\nx\r\n* \r\n");
}
// Review Focus 2
#[test] fn bom_stays_first() {
    assert_eq!(run("\u{FEFF}* A\n* B\n", |d| move_up(d, 7)), "\u{FEFF}* B\n* A\n");
}
// Review Focus 3
#[test] fn insert_heading_after_last_line_without_newline() {
    assert_eq!(run("* A\nx", |d| Ok(insert_heading(d, 0))), "* A\nx\n* ");
    assert_eq!(run("text", |d| Ok(insert_heading(d, 0))), "text\n* ");
}
#[test] fn delete_subtree_removes_children() { assert_eq!(run("* A\n** a\n* B\n", |d| delete_subtree(d, 0)), "* B\n"); }
#[test] fn caret_off_heading_errors() { assert_eq!(err("pre\n* A\n", |d| demote(d, 0)), OpError::NotOnHeading); }
#[test] fn demote_then_promote_is_identity_on_the_journal() {
    let j = org_fixtures::journal(300_000, 3);
    let d = Document::parse(j.clone(), &Defaults::default());
    for h in d.outline.headlines.iter().step_by(17) {
        let once = run(&j, |d| demote_subtree(d, h.line_start));
        assert_eq!(run(&once, |d| promote_subtree(d, h.line_start)), j);
    }
}
```

- [ ] **Step 2:** Run `cargo test -p org-core --test ops`. Expected: FAIL.
- [ ] **Step 3:** Implement. Relevel = one splice per headline line in range, replacing only the star run.
  Move = one splice covering both sibling subtrees, swapped; if the block that ends at EOF lacks a final
  newline, append `doc.newline()` to it when it moves away from EOF (the file gains one trailing newline;
  nothing else changes). Moves use the Sibling rule (Global Constraints): never ezwrite's
  group-by-parent siblings. `insert_heading` inserts `"* "` (stars for the level) followed by
  `doc.newline()` at the insert point; if the insert point is EOF and the text doesn't end in a newline,
  it inserts `doc.newline()` first and no newline after. It matches Org's C-RET (after the subtree); plan
  4 binds M-RET with Org's before-when-at-line-start rule. The caret follows the moved heading.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): outline ops`.

### Task 7: Refile and TODO cycling

**Files:**
- Create: `crates/org-core/src/ops/refile.rs`, `ops/todo.rs`, `crates/org-core/tests/refile.rs`
- Modify: `crates/org-core/src/ops/mod.rs`

**Interfaces:**
- Consumes: Task 6.
- Produces:
  - `pub enum RefileTarget { Heading(usize), FileTop }`
  - `pub fn refile(doc: &Document, caret: usize, target: RefileTarget) -> Result<OpResult, OpError>` (same file)
  - `pub struct Extracted { pub removal: Splice, pub subtree: String, pub level: usize }`
  - `pub fn extract_subtree(doc: &Document, caret: usize) -> Result<Extracted, OpError>`
  - `pub fn insert_subtree(doc: &Document, target: RefileTarget, subtree: &str, level: usize) -> Result<OpResult, OpError>`
    (re-levels so the root becomes `target level + 1`, or 1 for `FileTop`; appended at the end of the
    target's subtree or of the file; converts the subtree's newlines to `doc.newline()`)
  - `pub fn cycle_todo(doc: &Document, caret: usize) -> Result<OpResult, OpError>`

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn refile_into_heading_becomes_last_child() {
    let t = "* Inbox\n** note\nn\n* Projects\n** P1\n";
    assert_eq!(run(t, |d| refile(d, 8, RefileTarget::Heading(2))), "* Inbox\n* Projects\n** P1\n** note\nn\n");
}
#[test] fn refile_relevels_children() {
    let t = "* T\n** U\n* S\n** s1\n";
    assert_eq!(run(t, |d| refile(d, t.find("* S").unwrap(), RefileTarget::Heading(1))), "* T\n** U\n*** S\n**** s1\n");
}
#[test] fn refile_to_file_top_is_level_one_at_end() {
    assert_eq!(run("* A\n** a\n* B\n", |d| refile(d, 4, RefileTarget::FileTop)), "* A\n* B\n* a\n");
}
#[test] fn refile_into_own_subtree_is_invalid() {
    assert_eq!(err("* A\n** B\n", |d| refile(d, 0, RefileTarget::Heading(1))), OpError::InvalidTarget);
}
// Review Focus 3
#[test] fn refile_after_last_line_without_newline() {
    assert_eq!(run("* A\n** a\n* B", |d| refile(d, 4, RefileTarget::Heading(2))), "* A\n* B\n** a\n");
}
// Review Focus 3
#[test] fn refile_source_at_eof_without_newline() {
    assert_eq!(run("* A\n* B\n** b", |d| refile(d, 8, RefileTarget::Heading(0))), "* A\n** b\n* B\n");
}
#[test] fn refile_onto_itself_is_invalid() {
    assert_eq!(err("* A\n* B\n", |d| refile(d, 0, RefileTarget::Heading(0))), OpError::InvalidTarget);
}
#[test] fn extract_then_insert_across_documents_converts_newlines() {
    let src = Document::parse("* A\n** a\nx\n".into(), &Defaults::default());
    let e = extract_subtree(&src, 4).unwrap();
    assert_eq!(apply_splices(&src.text, &[e.removal.clone()]), "* A\n");
    let dst = Document::parse("* T\r\n".into(), &Defaults::default());
    let r = insert_subtree(&dst, RefileTarget::Heading(0), &e.subtree, e.level).unwrap();
    assert_eq!(apply_splices(&dst.text, &r.splices), "* T\r\n** a\r\nx\r\n");
}
#[test] fn cycle_todo_default_and_custom() {
    assert_eq!(run("* A\n", |d| cycle_todo(d, 0)), "* TODO A\n");
    assert_eq!(run("* TODO A\n", |d| cycle_todo(d, 0)), "* DONE A\n");
    assert_eq!(run("* DONE A\n", |d| cycle_todo(d, 0)), "* A\n");
    let t = "#+TODO: NEXT WAIT | DONE\n#+TODO: BUG | FIXED\n* BUG [#A] x :t:\n";
    assert_eq!(run(t, |d| cycle_todo(d, t.find("* BUG").unwrap())), t.replace("BUG [#A]", "FIXED [#A]"));
}
```

- [ ] **Step 2:** Run `cargo test -p org-core --test refile`. Expected: FAIL.
- [ ] **Step 3:** Implement. Same-file `refile` = `extract_subtree` + `insert_subtree` folded into one
  non-overlapping splice set (adjust the insert point when it lies after the removal); it never converts
  line endings (a mixed-ending file keeps its bytes). Only `insert_subtree` across documents converts
  newlines. A subtree without a final newline gets `doc.newline()` appended when inserted before other
  text. The target may not be the subtree's root or inside it (inclusive check) → `InvalidTarget`. Cycle order within a
  sequence: active then done, then none; from none to the first keyword of the first sequence. No
  CLOSED/LOGBOOK writing (Org's defaults log nothing).
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): refile and TODO cycling`.

### Task 8a: en-cli — check, bench, gen-fixtures; parse budget

**Files:**
- Create: `crates/en-cli/Cargo.toml` (bin `en-cli`), `crates/en-cli/src/main.rs`, `src/check.rs`,
  `src/bench.rs`, `src/gen.rs`, `crates/en-cli/tests/check.rs`, `crates/org-core/tests/perf.rs`
**Interfaces:**
- Consumes: org-core, org-fixtures.
- Produces: `en-cli check <dir>...` (exit 0 = no failures; each failure line `path:offset: message`;
  last line `checked N files, H headlines, F failures, S skipped (non-UTF-8)`), `en-cli bench <file>`
  (prints `parse median X.XX ms over 20 runs`), `en-cli gen-fixtures <out-dir>` (writes `journal.org` and
  each edge case as `<name>.org`). `pub fn check_text(path: &str, text: &str) -> Vec<String>` in
  `check.rs` (failure lines) for tests.

- [ ] **Step 1: Write the failing tests**

```rust
// crates/en-cli/tests/check.rs
#[test] fn fixtures_check_clean() {
    for (name, t) in org_fixtures::edge_cases() { assert!(en_cli::check::check_text(name, &t).is_empty(), "{name}"); }
    assert!(en_cli::check::check_text("journal", &org_fixtures::journal(500_000, 1)).is_empty());
}
// crates/org-core/tests/perf.rs
#[test] #[ignore] fn parse_journal_within_budget() {
    let j = org_fixtures::journal(3_500_000, 7);
    let mut ms: Vec<f64> = (0..20).map(|_| { let t = std::time::Instant::now();
        std::hint::black_box(org_core::Document::parse(j.clone(), &Default::default())); t.elapsed().as_secs_f64() * 1e3 }).collect();
    ms.sort_by(f64::total_cmp); eprintln!("parse median {:.2} ms (includes the clone and drop)", ms[10]);
    assert!(ms[10] < 20.0, "median {:.2} ms over budget 20 ms", ms[10]);
}
```
  (Make `en-cli` a lib + bin so `en_cli::check` is importable.)

- [ ] **Step 2:** Run `cargo test -p en-cli` and `cargo test --release -p org-core --test perf -- --ignored`. Expected: FAIL.
- [ ] **Step 3:** Implement `check_text`: parse inside `catch_unwind`; check every range is in bounds and
  on char boundaries; `line_start < next_line <= subtree_end`; headlines sorted; subtrees nest; a naive
  independent line test (`^\*+ ` after the BOM) agrees with the headline set; for up to 200 evenly spaced
  headlines, `demote_subtree` then `promote_subtree` restores the text, and when a previous sibling exists
  `move_up` then `move_down` restores the text (allowing only the documented EOF trailing newline; per
  the Sibling rule, "previous sibling" means same parent and same level). `check`
  walks dirs with the index's ignore rules (inline copy until Task 9, then call `org_index::is_indexed_path`),
  reads bytes, reports non-UTF-8 as skipped. (The open-and-save byte check arrives with saving in plan 3.)
  `gen.rs` writes with `std::fs::write` marked `// gate: allowed`.
- [ ] **Step 4:** Run the tests. Expected: PASS; perf prints the median. If over 20 ms, profile and fix
  before moving on (the 16 ms typing budget in plan 2 depends on it).
- [ ] **Step 5:** Commit `feat(cli): check, bench, fixtures; parse budget`.

### Task 8b: The corpus run

**Files:**
- Modify: `tools/gate.sh` (enable the `corpus` stage); test files of Tasks 3–7 for any distilled cases;
  the scanner/ops source they point at.

**Interfaces:**
- Consumes: `en-cli check` (Task 8a).

- [ ] **Step 1:** Run `en-cli check ~/org /mnt/c/Users/<user>/Documents/org` (release). Expected: `0 failures`.
- [ ] **Step 2:** For each distinct failure, add a minimal unit test reproducing it to the owning task's
  test file (scan/drawer/ops/refile), see it fail, fix, see it pass. Quote corpus lines only as far as
  needed. If a failure is a disagreement about Org's behaviour, check `reference/org-mode/lisp/` and
  follow Org. Stop and report if more than ~5 distinct causes appear (the brief would be too big).
- [ ] **Step 3:** Enable the gate's `corpus` stage; run `tools/gate.sh --full`. Expected: passed.
- [ ] **Step 4:** Commit `fix(core): corpus findings` (or `chore: corpus stage` if none).

### Task 9: org-index — scan, entries, IDs

**Files:**
- Create: `crates/org-index/Cargo.toml`, `src/lib.rs`, `src/entry.rs`, `src/scan.rs`, `tests/index.rs`

**Interfaces:**
- Consumes: org-core `Document`, `outline_path`, `Defaults`.
- Produces:
  - `pub fn is_indexed_path(rel: &Path) -> bool` (rules in Global Constraints)
  - `pub struct HeadingEntry { pub level: u16, pub title: String, pub olpath: Vec<String>, pub todo: Option<String>, pub tags: Vec<String>, pub offset: usize, pub id: Option<String> }`
  - `pub struct FileEntry { pub rel_path: PathBuf, pub size: u64, pub mtime: (u64, u32), pub title: Option<String>, pub filetags: Vec<String>, pub file_id: Option<String>, pub headings: Vec<HeadingEntry> }`
  - `pub fn file_entry(rel: &Path, text: &str, size: u64, mtime: (u64, u32), defaults: &Defaults) -> FileEntry`
  - `pub struct Location { pub rel_path: PathBuf, pub offset: Option<usize> }`
  - `pub enum Skipped { NotUtf8, Io(String) }`
  - `pub struct IndexOptions { pub root: PathBuf, pub cache_dir: Option<PathBuf>, pub defaults: Defaults }`
  - `pub struct Index { pub root: PathBuf, pub files: BTreeMap<PathBuf, FileEntry>, pub skipped: BTreeMap<PathBuf, Skipped>, pub duplicate_ids: BTreeMap<String, Vec<Location>> /* + private id map */ }`
  - `pub struct OpenStats { pub files: usize, pub parsed: usize, pub from_cache: usize, pub elapsed: Duration }`
  - `impl Index { pub fn build(opts: &IndexOptions) -> io::Result<(Index, OpenStats)>; pub fn resolve_id(&self, id: &str) -> Option<&Location>; pub fn refile_targets(&self) -> Vec<(&Path, Option<&HeadingEntry>)> /* None = file top */ }`
  - Serde `Serialize`/`Deserialize` on `FileEntry`, `HeadingEntry`.

- [ ] **Step 1: Write the failing tests** (build a tempdir tree with `std::fs::write` in the test, which the gate grep excludes only if marked `// gate: allowed` — mark each)

```rust
#[test] fn ignore_rules() {
    for p in ["a.org", "notes/b.org"] { assert!(is_indexed_path(Path::new(p))); }
    for p in [".claude/x.org", "notes/.#b.org", "#b.org#", "b.org~", ".b.org.1-2.emacsnext-tmp", "b.md"] { assert!(!is_indexed_path(Path::new(p))); }
}
#[test] fn entries_ids_and_paths() {
    let e = file_entry(Path::new("n.org"), ":PROPERTIES:\n:ID: f1\n:END:\n#+title: Note\n#+filetags: :plants:\n* TODO A :x:\n:PROPERTIES:\n:ID: h1\n:END:\n** B\n", 0, (0, 0), &Defaults::default());
    assert_eq!(e.file_id.as_deref(), Some("f1")); assert_eq!(e.title.as_deref(), Some("Note"));
    assert_eq!(e.headings[0].todo.as_deref(), Some("TODO")); assert_eq!(e.headings[0].id.as_deref(), Some("h1"));
    assert_eq!(e.headings[1].olpath, ["A", "B"]);
}
#[test] fn build_resolves_ids_records_duplicates_and_skips_non_utf8() {
    // tempdir: a.org (:ID: x on a heading), b.org (:ID: x again, file-level :ID: y), bad.org (bytes [0xff, 0xfe]), .hidden/c.org
    let (idx, stats) = Index::build(&opts(dir.path())).unwrap();
    assert_eq!(stats.files, 2); /* entries; bad.org is in skipped */ assert!(matches!(idx.skipped.get(Path::new("bad.org")), Some(Skipped::NotUtf8)));
    assert_eq!(idx.resolve_id("y").unwrap().offset, None);
    assert_eq!(idx.resolve_id("x").unwrap().rel_path, Path::new("a.org")); // first in path order wins
    assert_eq!(idx.duplicate_ids["x"].len(), 2);
}
#[test] fn refile_targets_include_file_tops() { /* one file, two headings → 3 targets, first is (path, None) */ }
```

- [ ] **Step 2:** Run `cargo test -p org-index`. Expected: FAIL.
- [ ] **Step 3:** Implement with `walkdir` (follow no symlinks). A file whose path is not valid UTF-8
  goes to `skipped` as `Skipped::Io("non-UTF-8 path")` (serde can't store it; never panic). Relative paths
  with `/`-independent
  `PathBuf`s; parse files in parallel with `std::thread::scope` over `available_parallelism()` chunks.
  Switch `en-cli check` to `is_indexed_path`.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit `feat(index): folder scan, entries, IDs`.

### Task 10a: Index cache and refresh

**Files:**
- Create: `crates/org-index/src/cache.rs`, `src/refresh.rs`, `tests/cache.rs`
- Modify: `crates/org-index/src/lib.rs`, `crates/en-cli/src/main.rs` (add `index` subcommand)

**Interfaces:**
- Consumes: Task 9.
- Produces:
  - `impl Index { pub fn open(opts: &IndexOptions) -> io::Result<(Index, OpenStats)> /* cache + stat, parse only changed */; pub fn save_cache(&self) -> io::Result<()>; pub fn refresh_stale(&mut self) -> RefreshStats; pub fn update_file(&mut self, rel: &Path) }`
  - `pub struct RefreshStats { pub changed: usize, pub added: usize, pub removed: usize }`
  - Cache file `<cache_dir>/index-<first 16 hex of blake3(root path)>.json`, `{"version": 1, "root": …, "files": [...]}`; written via temp file + rename in `cache_dir`.
  - `en-cli index <dir> [--cache-dir D] [--no-cache]` prints `files N parsed P cached C in X ms`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn second_open_uses_cache() { /* build tree, open → parsed == files; save_cache; open again → from_cache == files, parsed == 0 */ }
#[test] fn changed_file_is_reparsed() { /* after save_cache, rewrite one file with different size; open → parsed == 1 */ }
#[test] fn refresh_stale_sees_add_change_remove() { /* change the file's size as well as its content (mtime granularity); RefreshStats { changed: 1, added: 1, removed: 1 } and resolve_id follows the change */ }
// Review Focus 5
#[test] fn corrupt_or_old_cache_rebuilds() { /* write "{" and then {"version":0,...} as the cache file; open → Ok, parsed == files */ }
#[test] fn file_turned_non_utf8_moves_to_skipped() { /* refresh_stale after overwriting with [0xff]; entry gone, skipped has it, no panic */ }
```

- [ ] **Step 2:** Run `cargo test -p org-index --test cache`. Expected: FAIL.
- [ ] **Step 3:** Implement. `open`: load cache if version and root match, stat every indexed path, reuse
  entries whose `(size, mtime)` match, parse the rest in parallel, drop missing. IDs rebuilt from entries.
  `save_cache` returns any error; it never panics.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Run `en-cli index ~/org` twice (release). Expected: second run `parsed 0`; note both
  timings for Task 11.
- [ ] **Step 6:** Commit `feat(index): cache and refresh`.

### Task 10b: Watcher

**Files:**
- Create: `crates/org-index/src/watch.rs`, `crates/org-index/tests/watch.rs`
- Modify: `crates/org-index/src/lib.rs`

**Interfaces:**
- Consumes: `is_indexed_path` (Task 9).
- Produces: `pub struct Watcher` with
  `pub fn start(root: &Path) -> notify::Result<(Watcher, std::sync::mpsc::Receiver<PathBuf>)>`
  (relative, indexed paths only; dropping `Watcher` stops it).

- [ ] **Step 1: Write the failing test**

```rust
#[test] fn watcher_reports_a_write_and_filters_ignored_names() {
    // tempdir; start; write ".#a.org" then "a.org" (each // gate: allowed)
    // recv_timeout(5 s) == Path::new("a.org"); no ".#a.org" ever arrives within 1 s after
}
```

- [ ] **Step 2:** Run `cargo test -p org-index --test watch`. Expected: FAIL.
- [ ] **Step 3:** Implement on `notify::RecommendedWatcher`, recursive, collapsing duplicate events per
  path. It is a hint only: the spec's focus and before-write checks are the guarantee.
- [ ] **Step 4:** Run the test. Expected: PASS.
- [ ] **Step 5:** Commit `feat(index): watcher`.

### Task 11: Windows build and timing

**Files:**
- Create: `tools/run-windows.sh`, `docs/perf.md`
- Modify: `tools/gate.sh` (enable `windows-build`)

**Interfaces:**
- Consumes: `en-cli` (Tasks 8a, 10a).
- Produces: `tools/run-windows.sh --build | <en-cli args>`: builds `-p en-cli` with
  `/mnt/c/Users/<user>/.cargo/bin/cargo.exe --target x86_64-pc-windows-msvc --target-dir 'C:\Users\<user>\emacsnext-target' --release`
  from this WSL tree, then runs the exe with the args. Adapted from ezwrite's `native/run-windows.sh`
  minus the GPUI `fxc` lookup and the Session 1 probe (a console tool needs neither).

- [ ] **Step 1:** Write `tools/run-windows.sh`; run `tools/run-windows.sh --build`. Expected: build succeeds.
- [ ] **Step 2:** Run, each with `--no-cache` then cached, against `\\wsl.localhost\<distro>\home\<user>\org`
  and `C:\Users\<user>\Documents\org`; plus `bench` on the largest file of each and on a generated
  `journal.org`. Record all numbers in `docs/perf.md` with date and machine.
- [ ] **Step 3:** Check against the spec target "index ready under 2 s after start": the cached run on the
  WSL path must be under 2 s. If it isn't, record by how much and which phase (stat vs parse) dominates in
  `docs/perf.md`, and raise it with the user before plan 2 — do not change the spec's targets.
- [ ] **Step 4:** Enable the gate's `windows-build` stage; run `tools/gate.sh --full`. Expected: passed.
- [ ] **Step 5:** Commit `chore: windows build and index timing`.

### After Task 11

One Opus review of the whole branch (parser of external bytes, per the user's CLAUDE.md), with the
bar stated up front: blocking = breaks behaviour, tests, or the safety boundary (no byte outside a
splice changes; nothing writes outside `cache.rs`/fixtures). One fix round if needed, checked by the same
reviewer. Then plan 2 is written from the landed code.
