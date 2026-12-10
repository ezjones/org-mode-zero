# emacsnext Plan 2 — Read-only viewer — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Windows GPUI app that opens the user's Org folder and shows any file fast, styled in the spirit of
org-modern, with Org's folding (Tab / Shift+Tab, `#+STARTUP`), narrow/widen, org-appear concealment, a
file tree and outline sidebar and a properties panel. It is read-only: it never writes a user file.

**Architecture:** A new GUI-free crate `org-view` holds everything that can be decided without pixels: a line
table, fold and narrow state with Org's cycling rules, the visible-row list, the point (caret) ↔ row mapping
and, per row, the text to display with faces, hidden markup and a display↔raw byte map. orgize finds the
inline objects (links, emphasis), one paragraph at a time and only near the viewport. `en-editor` is the GPUI
element: a GPUI `list` of rows, each row a custom element painting one `DisplayLine`. `en-app` is the shell,
ported from ezwrite's native app onto gpui-kit 0.9.0. `en-ext` holds the command and key table.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (re-exports GPUI from `gpui-pre =0.3.11`),
`orgize =0.10.0-alpha.10` (in `org-view` only), `blake3 1`, `serde`/`serde_json 1`, `dirs 6`. Plan 1's
`org-core`, `org-index`, `org-fixtures`, `en-cli`.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md` (milestone 3; roadmap
`docs/superpowers/plans/2026-11-17-emacsnext-roadmap.md`, row 2). Plan 1 (landed, main `5dc4244`):
`docs/superpowers/plans/2026-11-17-emacsnext-plan1-core-index.md`; its public API is in the crates' `lib.rs`.

## Global Constraints

- **Read-only.** No edit action, no save. Nothing in this plan writes a user file. The only writers are
  `crates/en-app/src/app_data.rs` (settings, fold memory) and plan 1's `crates/org-index/src/cache.rs` (the index
  cache, through `Index::save_cache`), both into the app data folder. `app_data.rs` writes atomically (temp file
  in the same folder, fsync, rename; the pattern of ezwrite's `crates/ezw-core/src/store/atomic.rs`). The gate's
  `fs-write-grep` allow-list gains `app_data.rs`.
- App data folder: `dirs::data_local_dir()/emacsnext/` (plan 1's index cache lives there too), overridable
  with `--data-dir`. `app_data.rs` refuses any path that `org_index::protect::check_not_protected` refuses
  (Task 8a moves that guard from `en-cli` into `org-index`).
- Never write into `~/org` or the Windows Documents\org folder; tests use tempdirs and `org-fixtures`.
- `org-core` is not changed by this plan. `org-index` changes only by receiving the pure `protect` module.
  `org-core`, `org-index`, `org-view` and `en-ext` have no GPUI.
- `gpui-kit = "=0.9.0"` with default features; `features = ["test-support"]` in dev-dependencies. GPUI is
  imported as `use gpui_kit::*;`. Components come from `gpui_kit::component::…` and `gpui_kit::base::…`. The Org
  view does not use gpui-kit's editor or `Input`.
- **Porting from ezwrite.** Copy from `~/gitrepos/ezwrite/.worktrees/native-windows/native` (same owner; ezwrite
  itself is not changed). That code is on gpui-kit 0.6.6, so this is a port. The 0.9.0 model is rcatalog:
  `~/gitrepos/rcatalog/docs/spikes/gpui-kit-0.9.md` and `crates/rcatalog-desktop/tests/misc/kit_headless.rs`.
  Known breaks:
  - Keys are bound by command id from `en_ext::default_bindings()`: `let action = cx.build_action(id, None)?`, then
    `KeyBinding::load(keys, action, Some(Rc::new(KeyBindingContextPredicate::parse(ctx)?)), false, None, cx)`
    (gpui-pre `keymap/binding.rs:51`), then `cx.bind_keys`. Each action is declared with its table name:
    `actions!(editor, [#[action(name = "cycle_local")] CycleLocal, …])`, so `editor::cycle_local` resolves.
    `build_action` fails for an unregistered name, so each crate binds only its own namespace's rows.
  - gpui-base's `Root` binds `tab`/`shift-tab` in its own context (`gpui-base root.rs:44-45`). The deeper
    `OrgEditor` context wins; key tests open their window through `gpui_kit::open_window` so `Root` is present.
  - Use `component::Theme::update`, not `global_mut`.
  - `Root` is `gpui_base::Root`; open windows with `gpui_kit::open_window`.
  - `Window::text_system()` returns `&Rc<…>`.
- Fonts: iA Writer Quattro S (text) and iA Writer Mono S (blocks, tables, code), copied from ezwrite's
  `crates/ezw-desktop/fonts/` with `OFL-iAWriter.txt`. Family names are constants in `en-app/src/fonts.rs`.
- **orgize rules** (all in `org-view/src/inline.rs`):
  - `ParseConfig::parse(self, …)` consumes its config: build one `ParseConfig` per document and call
    `cfg.clone().parse(chunk)` inside `std::panic::catch_unwind`. A panic means "no inline objects" for that
    chunk. orgize's tree is `Rc`-based, so inline parsing runs on the thread that styles.
  - Set `use_sub_superscript: UseSubSuperscript::Nil`.
  - Flatten every `TodoSeq` into its one `(active, done)` pair. This is a guard only: chunks never contain a
    headline's stars or keyword.
  - Never pass a BOM or a property drawer. Only paragraph chunks go to orgize (see Task 4).
  - Detect bare `http(s)://` and angle `<http…>` links yourself; orgize leaves them as text. A bare URL ends at
    whitespace, `>`, `]` or end of line, minus trailing `.,;:!?)`. An angle link is `<http…>` on one line.
  - Add the chunk's start offset to every `TextRange`.
- **Big-file rules** (spec, Performance targets):
  - Work per keystroke or scroll is proportional to the viewport. Styling and inline parsing run only for rows
    being drawn, and are cached per line.
  - The one O(lines) step is the row rebuild after a fold, narrow or global cycle. It is budgeted (Task 5).
  - The index is opened off the UI thread.
- `RUSTFLAGS=-D warnings`; every crate `publish = false`. Linux runs and tests set `WAYLAND_DISPLAY=` (the gate
  exports it), because GPUI panics on WSLg Wayland.
- Headless tests use `#[gpui_kit::test]` and GPUI's test text system (`NoopTextSystem`): every UTF-16 unit
  advances 0.6 × font size (gpui-pre `platform.rs:1639-1683`). Tests assert on rows, offsets and display text,
  never on real font metrics. A test file that glob-imports `gpui_kit::*` also imports GPUI's `test` macro, so
  plain tests there are written `#[::core::prelude::v1::test]` (or import Kit names explicitly).
- **Org's cycling, read from `reference/org-mode/lisp/org-cycle.el:500-600`** (behaviour reference, no code
  copied):
  - **Tab on a heading:**
    - If nothing below its line is visible: show CHILDREN (its body plus its direct child headings, folded).
      If it has no child heading, go straight to SUBTREE.
    - If the previous command was Tab on this same heading and it left CHILDREN: SUBTREE (everything below
      it; drawers stay folded).
    - Otherwise: FOLDED.
    - A heading with nothing below it: no change (Org says "EMPTY ENTRY").
  - **Shift+Tab:**
    - If the previous command was Shift+Tab: OVERVIEW → CONTENTS → SHOW ALL → OVERVIEW.
    - Otherwise: OVERVIEW.
    - Let L be the level of the first heading in the narrowed range (or in the file when not narrowed); Org
      does the same (`org-cycle.el:680-695`). OVERVIEW shows headings of level ≤ L. CONTENTS shows every
      heading and no body. SHOW ALL shows everything except drawer contents.
  - The narrowed root heading is always visible.
  - A heading row is `FoldedHeading` (drawn with `" …"`) exactly when the line after it is hidden by a fold,
    within the accessible (narrowed) range.
  - Any other command clears "previous command". Tab on a drawer's first line toggles that drawer.
- **Blocks and drawers** are matched only when their closing line (`#+end_NAME`, `:END:`) comes before the next
  headline or EOF; an unclosed one is plain `Text` (Org parses an incomplete block as a paragraph,
  `org-element.el:1227`).
- **Not UTF-8** (spec: "opens read-only with a notice"): such a file opens from `String::from_utf8_lossy`, with a
  bar "Not UTF-8: <name> (shown read-only; � marks bad bytes)". Plan 3 must never save a lossy tab.
- `#+STARTUP` (plan 1's `Startup`):
  - `Overview` → OVERVIEW; `Content` → CONTENTS; `ShowAll` → SHOW ALL.
  - `ShowEverything` → SHOW ALL with every drawer open.
  - `ShowLevels(n)` → headings of level ≤ L + n − 1 shown (L as above, 1 in most files), bodies hidden.
  - No `#+STARTUP` → the setting `default_fold` (default OVERVIEW).
  - Precedence (spec): remembered fold state, if the file's blake3 hash is unchanged; then `#+STARTUP`; then
    the setting.

## Review Focus

1. **A 655 KB section with no heading inside** (the user has three sections over 400 KB). Drawing a screen
   of it and moving the caret stay within the frame budget; orgize never parses the whole section.
   → Task 5 `huge_section_viewport_budget`.
2. **Text that makes orgize panic or misparse**: unclosed `[[`, a lone `*`, an unclosed `#+begin_src`, CRLF,
   a BOM. The line shows plain, and the app never panics. → Task 4 `inline_never_panics_on_edge_cases`, and
   the corpus test in Task 5.
3. **The caret inside text that a fold hides** (caret in a body, then Shift+Tab to OVERVIEW). The caret moves
   to the visible heading line that hides it, as Org does. → Task 3 `caret_lifts_out_of_fold`.
4. **Narrowed view, then cycling.** Shift+Tab inside a narrowing acts on the narrowed subtree only, counting
   levels from the narrowed root, which stays visible. Widen keeps the folds changed inside the narrowing (as
   Org does). Rows outside the narrowing are never shown. → Task 3 `global_cycle_respects_narrowing`,
   `overview_inside_deep_narrowing`.
5. **Root missing, index not ready, a non-UTF-8 file.**
   - The window opens at once and the sidebar says "Indexing…".
   - A missing root shows "Folder not found: <path>".
   - Opening a non-UTF-8 file opens a read-only tab with the "Not UTF-8" bar; the status says `Not UTF-8: <name>`.
   - → Task 9a `missing_root_and_bad_file`.

---

### Task 1: GPUI workspace, app skeleton, gate and Windows launcher

**Files:**
- Modify: `Cargo.toml` (`[workspace.dependencies] gpui-kit = "=0.9.0"`); `tools/gate.sh`; `tools/run-windows.sh`;
  `tools/loop.conf` (`GATE_MINUTES='up to 15 (the first GPUI build is slow)'`; `PROJECT_RULES`: the writers are
  `crates/org-index/src/cache.rs`, `crates/en-cli/src/gen.rs`, `crates/en-app/src/app_data.rs` and test lines
  marked `// gate: allowed`); `CLAUDE.md` (plan 2 rules:
  the Global Constraints above, one line each)
- Create: `crates/en-app/Cargo.toml`, `crates/en-app/src/main.rs`, `crates/en-app/src/lib.rs`,
  `crates/en-app/tests/window.rs`

**Interfaces:**
- Produces:
  - Bin `en-app`, with `pub fn en_app::init(cx: &mut App)` (gpui-kit init; later tasks add theme, fonts and keys).
  - `pub struct EmptyRoot` view (replaced in Task 9a).
  - `tools/run-windows.sh --build` builds `en-cli` and `en-app` (release).
  - `tools/run-windows.sh app [args]` launches `en-app.exe` in Session 1.

- [ ] **Step 1:** Write `tests/window.rs::opens_a_window`. It calls `#[gpui_kit::test]` with `cx.update(en_app::init)`,
  opens `EmptyRoot` through `gpui_kit::open_window`, runs `cx.run_until_parked()`, and asserts
  `cx.windows().len() == 1`.
- [ ] **Step 2:** Run `WAYLAND_DISPLAY= cargo test -p en-app`. Expected: FAIL (crate missing). If, once the crate
  exists, the build fails inside `taffy` or `unicode-properties`, pin them as rcatalog does:
  `cargo update -p taffy --precise 0.15.0 && cargo update -p unicode-properties --precise 0.1.3`.
- [ ] **Step 3:** Create the crate and `main.rs`: `application().with_assets(gpui_kit::assets::Assets).run(...)`
  opens one 1200×800 window, min 760×480, titled "emacsnext". Follow ezwrite's `main.rs:46-108` shape, without
  books.
- [ ] **Step 4:** Gate changes:
  - `export WAYLAND_DISPLAY=` at the top.
  - Add `crates/en-app/src/app_data.rs` to fs-write-grep's allow-list as a second `grep -v` (the file does not
    exist yet; that is fine).
- [ ] **Step 5:** `run-windows.sh`:
  - Port ezwrite's Session 1 interop-socket finder (`native/run-windows.sh:15-45`) and `GPUI_FXC_PATH`
    (`:60-64`).
  - `--build` builds `-p en-cli -p en-app`. `app` runs `en-app.exe "$@"`. Any other first argument runs
    `en-cli.exe` as today, so plan 1's gate stage keeps working.
- [ ] **Step 6:** Run `tools/gate.sh` (expected `gate: passed`), then `tools/run-windows.sh --build` (expected
  `==> built`).
- [ ] **Step 7:** Commit `chore: GPUI workspace, en-app skeleton, Windows launcher`.

### Task 2: org-view — the line table

**Files:**
- Create: `crates/org-view/Cargo.toml` (deps: `org-core`; dev: `org-fixtures`), `src/lib.rs`, `src/lines.rs`,
  `tests/lines.rs`

**Interfaces:**
- Consumes: `org_core::{Document, Outline, Headline, PropertyDrawer}`.
- Produces:
  ```rust
  pub enum BlockKind { Src, Example, Quote, Verse, Center, Comment, Export, Other }
  pub enum LineKind {
      Heading(usize),                 // headline index
      Planning(usize),
      PropertiesBegin(Option<usize>), // owner headline; None = file-level drawer
      Property, DrawerBegin, DrawerEnd, DrawerBody,  // DrawerEnd also closes a property drawer
      Keyword,                        // #+KEY: value outside blocks
      BlockBegin(BlockKind), BlockBody(BlockKind), BlockEnd(BlockKind),
      Table, Comment /* "# " or "#" alone */, FixedWidth /* ": " */, Blank, Text,
  }
  pub struct LineInfo { pub start: usize, pub end: usize /* before "\r\n" or "\n" */, pub next: usize, pub kind: LineKind, pub owner: Option<usize> /* innermost headline whose section holds it */ }
  pub struct Lines { pub lines: Vec<LineInfo> }
  pub fn classify(doc: &Document) -> Lines
  impl Lines {
      pub fn line_at(&self, offset: usize) -> usize;              // binary search
      pub fn body_start(&self, doc: &Document, h: usize) -> usize; // byte offset of the first line after headline, planning and property drawer
  }
  ```

- [ ] **Step 1: Write the failing tests** (`tests/lines.rs`), each on a literal document:
  - `kinds_of_a_full_entry`: `"#+TITLE: t\n* TODO A :x:\nSCHEDULED: <2026-01-01>\n:PROPERTIES:\n:ID: 1\n:END:\n:LOGBOOK:\n- n\n:END:\n#+begin_src rust\nfn\n#+end_src\n| a |\n# c\n: fw\n\ntext\n"`
    gives, in order:
    - `Keyword, Heading(0), Planning(0), PropertiesBegin(Some(0)), Property, DrawerEnd, DrawerBegin, DrawerBody, DrawerEnd,`
    - `BlockBegin(Src), BlockBody(Src), BlockEnd(Src), Table, Comment, FixedWidth, Blank, Text`.
  - `file_level_drawer`: `":PROPERTIES:\n:ID: f\n:END:\n#+title: x\n"` begins with `PropertiesBegin(None)`.
  - `crlf_and_bom`: on `org_fixtures::edge_cases()` "crlf" and "bom":
    - no `LineInfo` range contains `\r`;
    - line 0 of "bom" starts at 3;
    - `start..end` never contains `\n`.
  - `unclosed_block_is_text`: `"* A\n#+begin_quote\nx\n* B\n"`. Lines 1 and 2 are `Text`, line 3 is `Heading(1)`
    (the block has no `#+end_quote` before the next headline).
  - `unclosed_drawer_is_text`: `"* A\n:LOGBOOK:\nx\n"`. Line 1 is `Text` (no `:END:` before the next heading or EOF).
  - `body_start_skips_planning_and_drawer`, on the first test's document: `body_start(doc, 0)` is the offset of
    `:LOGBOOK:`.
  - `owner_is_innermost_section`: in `"p\n* A\n** B\nb\n"`, line `p` has `owner == None`; line `b` has `Some(1)`.
- [ ] **Step 2:** Run `cargo test -p org-view`. Expected: FAIL.
- [ ] **Step 3:** Implement `classify` as one forward pass over lines.
  - Headline, planning and property-drawer lines come from `doc.outline` (`Headline.line_start`, `planning`,
    `properties.range`, `file_properties`).
  - Blocks: `#+begin_NAME` / `#+end_NAME` (case-insensitive, same NAME). Drawers: `:NAME:` alone / `:END:`,
    outside blocks. Both are matched only when the closing line exists before the next headline or EOF;
    otherwise the opening line is `Text`.
  - Keyword: `#+KEY:` outside blocks. Table: first non-space char `|`.
  - Trim one trailing `\r` from `end`. This also covers plan 1's open minor of a bare `\r` before EOF.
- [ ] **Step 4:** Run `cargo test -p org-view`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(view): line table`.

### Task 3: org-view — folds, narrowing, rows and the point

**Files:**
- Create: `crates/org-view/src/fold.rs`, `src/rows.rs`, `tests/fold.rs`

**Interfaces:**
- Consumes: Task 2's `Lines`, `LineKind`; `org_core::{Startup, subtree_range, heading_index_at}`.
- Produces:
  ```rust
  pub enum Local { Folded, Children, Subtree, HeadingsOnly }   // HeadingsOnly: child headings shown, body hidden
  pub enum Global { Overview, Contents, ShowAll }
  pub enum InitialFold { Startup(org_core::Startup), Remembered(Remembered) }
  pub struct Remembered { pub locals: Vec<Local>, pub open_drawers: Vec<usize> /* line indices */ }
  pub enum RowKind { Line, FoldedHeading, FoldedDrawer { entries: usize } }
  pub struct Row { pub line: usize, pub kind: RowKind }
  pub struct RowsChange { pub old: std::ops::Range<usize>, pub new_len: usize }
  pub struct View { /* doc-independent state + rows */ }
  impl View {
      pub fn new(doc: &Document, lines: &Lines, initial: InitialFold) -> View;
      pub fn rows(&self) -> &[Row];
      pub fn cycle_local(&mut self, doc: &Document, lines: &Lines, point: usize) -> Option<RowsChange>; // heading or drawer line at point
      pub fn cycle_global(&mut self, doc: &Document, lines: &Lines) -> RowsChange;
      pub fn note_other_command(&mut self);                 // clears "previous command"
      pub fn narrow_to_subtree(&mut self, doc: &Document, lines: &Lines, point: usize) -> Option<RowsChange>;
      pub fn widen(&mut self, doc: &Document, lines: &Lines) -> Option<RowsChange>;
      pub fn narrowed(&self) -> Option<std::ops::Range<usize>>;   // byte range
      pub fn row_of_point(&self, lines: &Lines, point: usize) -> usize;   // a hidden point maps to the row that hides it
      pub fn visible_point(&self, lines: &Lines, point: usize) -> usize;  // the point lifted onto that row's line start if hidden
      pub fn reveal(&mut self, doc: &Document, lines: &Lines, point: usize) -> Option<RowsChange>; // unfold ancestors (and open the drawer holding point) so point is visible
      pub fn remember(&self) -> Remembered;
  }
  ```
  `RowsChange` is in row indices of the list before the change, so the editor can call
  `ListState::splice(old, new_len)`. A global cycle, narrow or widen returns `0..old_len`.

- [ ] **Step 1: Write the failing tests** (`tests/fold.rs`).
  A helper `shown(doc, view) -> Vec<&str>` returns each row's line text, with `" …"` appended for
  `FoldedHeading` rows and `" [n]"` for `FoldedDrawer` rows. The document `D` is
  `"pre\n* A\na body\n:LOGBOOK:\nx\n:END:\n** A1\na1 body\n*** A1a\n** A2\n* B\nb body\n"`.

  | Test | Action | Expected `shown` |
  |---|---|---|
  | `overview_initial` | `Startup(Overview)` | `["pre", "* A …", "* B …"]` |
  | `tab_children` | then `cycle_local` at `* A` | `["pre", "* A", "a body", ":LOGBOOK: [1]", "** A1 …", "** A2", "* B …"]` |
  | `tab_subtree_on_repeat` | then `cycle_local` again | the row `":LOGBOOK: [1]"` stays folded; `a1 body` and `*** A1a` show |
  | `tab_folds_when_not_repeated` | after `tab_children`: `note_other_command`, then `cycle_local` at `* A` | `* A …` folded |
  | `no_children_goes_to_subtree` | `cycle_local` at folded `* B` | `["* B", "b body"]` shown |
  | `empty_entry_no_change` | `"* A\n* B\n"`, `cycle_local` at `* A` | `None` |
  | `global_cycle` | `Startup(ShowAll)`, four `cycle_global` calls | OVERVIEW (the first press is never a repeat); CONTENTS `["pre", "* A …", "** A1 …", "*** A1a", "** A2", "* B …"]`; SHOW ALL (all lines, drawer folded); OVERVIEW |
  | `global_restarts_after_other_command` | `Startup(ShowAll)`, two `cycle_global` (CONTENTS), `note_other_command`, `cycle_global` | OVERVIEW |
  | `startup_variants` | `ShowLevels(2)`; `ShowEverything`; `Content` | `ShowLevels(2)` shows `** A1 …` and `** A2`, with no `*** A1a` and no bodies; `ShowEverything` shows `x`; `Content` shows all headings |
  | `drawer_toggle` | `cycle_local` on the `:LOGBOOK:` line after `tab_children` | shows `x` and `:END:` |
  | `caret_lifts_out_of_fold` | point inside `a1 body` with SHOW ALL, then one `cycle_global` (OVERVIEW) | `visible_point` = start of `* A`; `row_of_point` = 1 |
  | `narrow_and_widen` | `Startup(ShowAll)`, `narrow_to_subtree` at `a1 body` | `["** A1", "a1 body", "*** A1a"]`; `widen` restores the SHOW ALL rows exactly |
  | `global_cycle_respects_narrowing` | `Startup(ShowAll)`, narrowed at `* A`, `cycle_global` | `["* A …"]` |
  | `overview_inside_deep_narrowing` | `Startup(ShowAll)`, narrowed at `a1 body`, `cycle_global` | `["** A1 …"]` |
  | `folds_inside_narrowing_survive_widen` | `Startup(ShowAll)`, narrowed at `* A`, `cycle_global` (OVERVIEW), `widen` | `["pre", "* A …", "* B", "b body"]` |
  | `reveal_opens_drawer` | `reveal` at `x` (inside `:LOGBOOK:`) | `x` is shown |
  | `rows_change_is_local` | `tab_children` | `RowsChange { old: 1..2, new_len: 5 }` |
  | `reveal_unfolds_ancestors` | `Startup(Overview)`, `reveal` at `*** A1a` | that line is in `shown`, with its ancestors in CHILDREN |
  | `remember_round_trip` | a view built with `InitialFold::Remembered(view.remember())` | same rows |
- [ ] **Step 2:** Run `cargo test -p org-view --test fold`. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - Each headline has a `Local`.
  - A heading line is visible iff its parent is visible and the parent's `Local` is not `Folded`.
  - A body line (owner `h`) is visible iff `h` is visible and `h`'s `Local` is `Children` or `Subtree`.
  - Drawer body and end lines, and `Property` lines, are visible only when the drawer is open. A closed drawer
    (property drawers included) is one `FoldedDrawer { entries }` row on its first line.
  - Preamble lines are always visible. Narrowing filters to the byte range; the narrowed root heading is always
    visible; OVERVIEW, CONTENTS and `ShowLevels` count from L (Global Constraints).
  - Narrow and widen do not change any `Local`; widen only drops the range. Folds changed while narrowed stay.
  - SUBTREE sets the heading and all its descendants to `Subtree`. CHILDREN sets its children to `Folded`.
  - A heading row is `FoldedHeading` exactly when the line after it is hidden by a fold, within the accessible
    range; a heading with nothing below it is a plain `Line` (no ellipsis).
  - `cycle_local` rebuilds only the rows of that heading's subtree, which is how it returns a local
    `RowsChange`.
- [ ] **Step 4:** Run `cargo test -p org-view`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(view): folds, narrowing, rows`.

### Task 4: org-view — inline objects and display lines

**Files:**
- Modify: `crates/org-view/Cargo.toml` (add `orgize = "=0.10.0-alpha.10"`)
- Create: `crates/org-view/src/inline.rs`, `src/display.rs`, `tests/display.rs`

**Interfaces:**
- Consumes: Tasks 2-3; `Headline.{keyword, priority, tags, title}` ranges; `FileSettings::is_done`.
- Produces:
  ```rust
  pub enum Face { Stars, Heading(usize /* level */), Todo, Done, Priority, Tag, Planning, Timestamp,
                  KeywordKey, KeywordValue, Title, DrawerName, PropertyKey, PropertyValue,
                  BlockDelim, Block, Table, Comment, Link, Bold, Italic, Underline, Strike, Code, Verbatim,
                  Ellipsis, Plain }
  pub struct Span { pub range: Range<usize> /* display bytes */, pub face: Face, pub chip: bool }
  pub struct DisplayLine { pub text: String, pub spans: Vec<Span>, pub segs: Vec<(usize, usize, usize)> /* (display start, raw start, len) of each shown run */ }
  impl DisplayLine {
      pub fn raw_of(&self, display: usize) -> usize;   // display byte → raw byte; synthetic bytes (" …", "PROPERTIES (n)") → the row's line start
      pub fn display_of(&self, raw: usize) -> usize;   // raw byte → display byte (hidden raw → next shown byte)
  }
  pub struct InlineObject { pub raw: Range<usize>, pub kind: Face, pub hidden: Vec<Range<usize>>, pub shown_text: Option<String>,
                           pub target: Option<Range<usize>> /* raw bytes of a link's path; plan 4 follows it */ }
  pub struct Styler { /* per-line DisplayLine cache; per-chunk inline cache */ }
  impl Styler {
      pub fn new() -> Styler;
      pub fn line(&mut self, doc: &Document, lines: &Lines, row: &Row, point: Option<usize>) -> std::rc::Rc<DisplayLine>;
      pub fn invalidate_lines(&mut self, lines: Range<usize>);  // plan 2 calls it for the old and new caret lines; plan 3 adds splice_lines(old, new_len) for edits
  }
  pub fn inline_objects(doc: &Document, chunk: Range<usize>) -> Vec<InlineObject>; // orgize + own bare/angle links
  ```
  - A **chunk** is a run of consecutive `Text` and `Table` lines; each heading title is its own chunk. A run ends
    at a `Blank` line or any other kind of line. A run longer than 16 KB is split at the first line boundary at or
    past each 16 KB from the run's start (deterministic, so the cache key is stable); a single line over 16 KB is
    its own chunk. Finding a line's chunk scans `Lines` back to the run start.
  - The cache key is the chunk's first line.
  - `point: Some(p)` reveals every object whose `raw.start <= p < raw.end` (org-appear). `None` reveals nothing.

- [ ] **Step 1: Write the failing tests** (`tests/display.rs`). Each runs `Styler::line` on the named row and
  checks `text`, and faces where given:

  | Test | Input line | Expected |
  |---|---|---|
  | `link_with_description` | `see [[https://x.org][site]] now` | `"see site now"`; `site` is `Link`; `raw_of(4)` = 21; `target` covers `https://x.org` |
  | `link_without_description` | `[[id:abc]]` | `"id:abc"` |
  | `link_revealed_at_point` | the same line, point = offset of `s` in `site` | raw text unchanged |
  | `emphasis_markers_hidden` | `a *b* /c/ =d= ~e~ +f+ _g_` | `"a b c d e f g"`, with faces `Bold, Italic, Verbatim, Code, Strike, Underline` |
  | `bare_and_angle_links` | `go https://a.b/c and <https://d.e>` | `"go https://a.b/c and https://d.e"`; both are `Link` |
  | `heading_chips` | `** TODO [#A] Title :x:y:` | `"** TODO [#A] Title x y"` (tag colons hidden, one space between tags); `Stars` on `**`; `TODO` is `Todo` with `chip`; `[#A]` is `Priority` with `chip`; `x`, `y` are `Tag` with `chip`; `Title` is `Heading(2)` |
  | `done_keyword` | `#+TODO: A \| B` then `* B t` | `B` is `Done` |
  | `folded_heading_ellipsis` | a `FoldedHeading` row | text ends `" …"` with `Ellipsis` |
  | `folded_drawer_chip` | `:PROPERTIES:` folded with 2 entries | `"PROPERTIES (2)"` (`DrawerName`, chip) |
  | `keyword_line` | `#+TITLE: My day` | `#+TITLE:` is `KeywordKey`; `My day` is `Title` |
  | `planning_line` | `SCHEDULED: <2026-01-02 Fri> DEADLINE: <2026-01-03>` | `SCHEDULED:` and `DEADLINE:` are `Planning`; both timestamps are `Timestamp` with `chip` |
  | `crlf_line` | from edge case "crlf" | no `\r` in any `text` |
  | `round_trip_maps` | every SHOW ALL row of `org_fixtures::journal(200_000, 3)` | for every d inside a `segs` run (`seg.0 <= d < seg.0 + seg.2`) and d = `text.len()`, `display_of(raw_of(d)) == d`; each `FoldedDrawer` row's synthetic bytes map to the drawer's line start |
  | `inline_never_panics_on_edge_cases` | every `edge_cases()` document, plus `"[[", "*", "[[a][", "=x", "<http"`, every row | returns, no panic |
- [ ] **Step 2:** Run `cargo test -p org-view --test display`. Expected: FAIL.
- [ ] **Step 3:** Implement `inline_objects` with orgize under the Global Constraints' rules.
  - Walk `org.document().syntax().descendants()` for `LINK` and `BOLD`/`ITALIC`/`UNDERLINE`/`STRIKE`/`CODE`/`VERBATIM`.
  - Emphasis: the first and last tokens are the markers (hidden).
  - Link: hide `[[target][` and `]]` when there is a description, and `[[` and `]]` when there is none.
  - Add bare and angle links found by a scan for `http://` and `https://`. Skip any already inside an orgize
    `LINK`.
  - `display.rs` builds a line's `DisplayLine` from its `LineKind`, the headline ranges and the objects of its
    chunk that intersect the line.
- [ ] **Step 4:** Run `cargo test -p org-view`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(view): inline objects, display lines, concealment`.

### Task 5: org-view budgets and `en-cli bench-view`

**Files:**
- Modify: `crates/org-fixtures/src/lib.rs` (add `pub fn big_section(target_bytes: usize, seed: u64) -> String`:
  one `* Heading` followed by prose paragraphs with links and emphasis, no further headings; and
  `pub fn long_line(bytes: usize) -> String`: one heading, then one line of that many bytes with links and emphasis);
  `crates/en-cli/src/main.rs`; `crates/en-cli/Cargo.toml` (add `org-view`); `docs/perf.md` (a "View" section)
- Create: `crates/org-view/tests/perf.rs`, `crates/org-view/tests/corpus.rs`, `crates/en-cli/src/bench_view.rs`

**Interfaces:**
- Produces: `en-cli bench-view <file>` prints `classify X ms, rows X ms, global cycle X ms, viewport X ms`.
  Each figure is a median of 20; viewport means 60 rows from the middle, cold cache.

- [ ] **Step 1:** Write the `#[ignore]` budget tests (release, median of 20). On `journal(3_500_000, 7)`:
  - `classify_budget`: `classify` < 40 ms.
  - `global_cycle_budget`: `cycle_global` < 30 ms, leaving room within the spec's 50 ms for the frame.
  - `viewport_budget`: styling 60 cold rows < 8 ms.
  - `huge_section_viewport_budget`: on `big_section(655_000, 1)`, styling 60 cold rows from the middle < 8 ms,
    and a caret move (two lines invalidated, then restyled) < 2 ms.
  - `long_line_viewport_budget`: on `long_line(80_000)` (the corpus has an 80,215-byte line), styling the long
    row cold < 8 ms and after a caret move < 4 ms.
- [ ] **Step 2:** Write `corpus.rs::styles_every_corpus_line` (`#[ignore]`).
  - For each `.org` file under `~/org` and `/mnt/c/Users/<user>/Documents/org` that exists (read only):
    parse, classify, build SHOW ALL rows, style every row, and assert Task 4's `round_trip_maps` invariant on each.
  - On failure, print the file path and line number.
- [ ] **Step 3:** Run `cargo test --release -p org-view -- --ignored`. Fix until it passes. A budget that cannot be
  met is a `board.sh wait` with the numbers, not a changed budget.
- [ ] **Step 4:** Add `bench-view`. Record its output for the journal and for the user's largest file
  (the 657 KB note with the 655 KB section) in `docs/perf.md`.
- [ ] **Step 5:** Commit `perf(view): budgets, corpus styling check, bench-view`.

### Task 6a: en-ext key table and the en-editor list

**Files:**
- Create: `crates/en-ext/Cargo.toml`, `src/lib.rs`, `tests/keys.rs`; `crates/en-editor/Cargo.toml` (deps:
  `gpui-kit`, `org-core`, `org-view`, `en-ext`), `src/lib.rs`, `src/theme.rs`, `src/row.rs`, `src/editor.rs`,
  `tests/render.rs`. Task 6b fills in `row.rs`'s styling.

**Interfaces:**
- Produces (`en-ext`):
  ```rust
  pub struct Command { pub id: &'static str, pub title: &'static str }
  pub struct Binding { pub keys: &'static str, pub command: &'static str, pub context: &'static str }
  pub fn commands() -> &'static [Command];
  pub fn default_bindings() -> &'static [Binding];
  pub fn conflicts(b: &[Binding]) -> Vec<(&'static str, &'static str)>; // same keys and context, two commands
  ```
  Contexts are `"Workspace"` and `"OrgEditor"`. The default bindings, with command ids in `editor::` and `app::`:

  | Command | Keys |
  |---|---|
  | `editor::cycle_local` | `tab` |
  | `editor::cycle_global` | `shift-tab` |
  | `editor::narrow_subtree` | `ctrl-x n s` |
  | `editor::widen` | `ctrl-x n w` |
  | `editor::up` / `editor::down` | `up`, `ctrl-p` / `down`, `ctrl-n` |
  | `editor::left` / `editor::right` | `left`, `ctrl-b` / `right`, `ctrl-f` |
  | `editor::line_start` / `editor::line_end` | `home`, `ctrl-a` / `end`, `ctrl-e` |
  | `editor::page_up` / `editor::page_down` | `pageup`, `alt-v` / `pagedown`, `ctrl-v` |
  | `editor::doc_start` / `editor::doc_end` | `ctrl-home`, `alt-<` / `ctrl-end`, `alt->` |
  | `app::toggle_properties` | `ctrl-c p` |
  | `app::close_tab` | `ctrl-w` |
  | `app::next_tab` / `app::prev_tab` | `ctrl-tab` / `ctrl-shift-tab` |
- Produces (`en-editor`):
  ```rust
  pub struct EditorTheme { pub text_font: SharedString, pub mono_font: SharedString, pub size: Pixels,
                           pub fg: Hsla, pub bg: Hsla, pub faces: fn(Face) -> (Hsla, Option<Hsla> /* chip bg */, FontWeight, bool /* mono */) }
  pub struct OrgEditor { /* doc, lines, view, styler, ListState, point, focus, theme, path */ }
  pub enum EditorEvent { PointMoved { heading: Option<usize> }, ViewChanged }
  impl OrgEditor {
      pub fn new(doc: Document, path: Option<PathBuf>, initial: InitialFold, theme: EditorTheme, cx: &mut Context<Self>) -> Self;
      pub fn document(&self) -> &Document;
      pub fn view(&self) -> &View;
      pub fn point(&self) -> usize;
  }
  impl EventEmitter<EditorEvent> for OrgEditor {}
  impl Render for OrgEditor {}   // list(ListState) of RowElement
  pub struct RowElement { /* Rc<DisplayLine>, theme, point column if the caret is on it */ }
  impl Element for RowElement {} // request_measured_layout → shape_text wrapped to the width; paint
  pub struct DrawnRow { pub text: String, pub origin: Point<Pixels> }
  impl OrgEditor { pub fn drawn_rows(&self) -> Vec<DrawnRow>; } // test accessor, filled during paint
  ```

- [ ] **Step 1:** Write `en-ext/tests/keys.rs`:
  - `no_conflicts`: `conflicts(default_bindings())` is empty.
  - `every_binding_names_a_command`.
- [ ] **Step 2:** Write `en-editor/tests/render.rs` (the test theme sets size 16 px and line height 20 px):
  - `draws_overview_rows`: open the `D` document from Task 3 with `Startup(Overview)` in a window, draw a frame,
    and assert the list has 3 items and `drawn_rows()` texts are `["pre", "* A …", "* B …"]`.
  - `big_file_draws_only_visible_rows`: open `journal(3_500_000, 7)` with SHOW ALL in an 800 px-high window;
    `drawn_rows().len()` ≤ `ceil((800 + 400) / 20) + 2`.
- [ ] **Step 3:** Run `cargo test -p en-ext -p en-editor`. Expected: FAIL.
- [ ] **Step 4:** Implement. The list's overdraw is 400 px. `RowElement` calls `Styler::line` only for rows the
  list asks to render. Its measure closure (`request_measured_layout`, an `Fn + 'static` that gets
  `&mut Window`) shapes `DisplayLine.text` with `shape_text` at the available width, in one plain run, and
  returns the wrapped height. Prepaint shapes again (GPUI's frame cache makes it cheap); paint draws the text.
- [ ] **Step 5:** Run `cargo test -p en-ext -p en-editor`. Expected: PASS.
- [ ] **Step 6:** Commit `feat(editor): key table, virtualised list of rows`.

### Task 6b: en-editor — styled rows, chips, caret

**Files:**
- Modify: `crates/en-editor/src/row.rs`, `src/theme.rs`
- Create: `crates/en-editor/tests/style.rs`

**Interfaces:**
- Consumes: Task 6a's `RowElement`, `EditorTheme`; Task 4's `Span`, `Face`.
- Produces: `RowElement` paints spans as `TextRun`s, chips, row backgrounds and the caret. A test accessor
  `OrgEditor::drawn_quads(&self) -> Vec<(usize /* row */, Bounds<Pixels>)>`, filled during paint, lists the chip
  and row-background quads.

- [ ] **Step 1:** Write `tests/style.rs`:
  - `heading_chips_are_painted`: `"** TODO [#A] Title :x:y:\n"` with SHOW ALL draws 4 chip quads on row 0 (TODO,
    priority, x, y). The TODO quad's left edge is at the x of display index 3 (0.6 × 16 px × 3 from the row
    origin).
  - `block_rows_have_background`: a 3-line src block gives one full-width background quad per row.
  - `caret_is_painted_on_point_row`.
- [ ] **Step 2:** Run `cargo test -p en-editor --test style`. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - Build one `TextRun` per span from `EditorTheme.faces`, with the mono font where it says so.
  - Chips: a rounded quad (radius 4 px) behind the span, with x from the wrapped layout's
    `position_for_index(ix, line_height)` (`WrappedLine` derefs to `WrappedLineLayout`; gpui-pre
    `text_system/line_layout.rs:448`). Hit-testing uses `closest_index_for_position` (`:381`).
  - `Block*` and `Table` rows use the mono font and paint a full-width background (`faces(Face::Block)` /
    `faces(Face::Table)` chip colour) behind the whole row.
  - The caret is a 2 px quad at the point's display index on its row.
- [ ] **Step 4:** Run `cargo test -p en-editor`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(editor): styled rows, chips, caret`.

### Task 7: en-editor — point, keys, folding and narrowing

**Files:**
- Modify: `crates/en-editor/src/editor.rs`, `src/row.rs`
- Create: `crates/en-editor/src/actions.rs`, `tests/keys.rs`

**Interfaces:**
- Consumes: Task 6a's bindings (bound by id, Global Constraints); Task 3's `View` API; Task 6a's `drawn_rows`.
- Produces:
  - `pub fn en_editor::bind_keys(cx: &mut App)`, which binds only the `editor::` rows;
  - actions in namespace `editor` matching Task 6a's ids;
  - `OrgEditor::set_point(&mut self, point: usize, cx)`;
  - `OrgEditor::jump_to_heading(&mut self, idx: usize, cx)` (uses `View::reveal`, then scrolls so the row is visible).

- [ ] **Step 1: Write the failing tests** (`tests/keys.rs`, headless, on document `D`, the editor in a window
  opened with `gpui_kit::open_window` and focused, `simulate_keystrokes`):
  - `tab_cycles_at_point`: `Startup(Overview)`, point on `* A`; `"tab"` shows CHILDREN rows; `"tab"` shows SUBTREE.
  - `tab_then_move_then_tab_folds`: `Startup(Overview)`, point on `* A`; `"tab down up tab"` folds `* A` (the
    moves cleared "previous command").
  - `tab_then_shift_tab_then_tab`: `Startup(Overview)`, point on `* A`; `"tab shift-tab tab"` gives CHILDREN on
    `* A` after OVERVIEW (neither repeat state leaks into the other).
  - `shift_tab_cycles_global`: from `Startup(ShowAll)`, four `"shift-tab"` presses give Task 3's `global_cycle`
    sequence (so `Root`'s own `shift-tab` binding does not win).
  - `narrow_keys`: `"ctrl-x n s"` on `** A1` leaves only its subtree drawn; `"ctrl-x n w"` restores the rows.
  - `point_lifts_on_fold`: `Startup(ShowAll)`, point in `a body`, `"shift-tab"` (OVERVIEW); `point()` is the start
    of `* A`.
  - `down_skips_hidden_lines`: OVERVIEW, point on `* A`; `"down"` puts point on `* B`.
  - `click_sets_point_through_conceal`: line `see [[https://x.org][site]] now`, test size 16 px. Click at
    `origin.x + 5.5 × 0.6 × 16` px on that row (`drawn_rows()[i].origin`, mid-glyph of display index 5, the `i`
    of `site`); `point()` is raw offset 22.
  - `reveal_follows_point`: point moved into the link; that row's drawn text is the raw link.
  - `jump_to_heading_unfolds`: OVERVIEW, `jump_to_heading(idx of *** A1a)`; the row is drawn; `point()` is at
    its start.
- [ ] **Step 2:** Run `cargo test -p en-editor --test keys`. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - Each action ends by calling `note_other_command`, except the two cycles.
  - A `RowsChange` becomes `ListState::splice`.
  - When the point's line changes: invalidate the old and new lines in `Styler`, and `remeasure_items` those two
    rows.
  - Up and down move by row and keep the goal display column. In-row wrapped motion is plan 3's.
  - Emit `PointMoved` when the owning heading changes, and `ViewChanged` after any fold or narrow.
- [ ] **Step 4:** Run `cargo test -p en-editor`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(editor): point, keys, folding, narrowing`.

### Task 8a: en-app — protect guard, app data, settings

**Files:**
- Create: `crates/org-index/src/protect.rs` (moved from `crates/en-cli/src/protect.rs`, with `normalize` from
  `en-cli/src/gen.rs`); `crates/en-app/src/{settings.rs, app_data.rs}`; `crates/en-app/tests/settings.rs`
- Modify: `crates/en-cli` (use `org_index::protect`; `check_cache_dir` and `check_out_dir` keep their names, so
  `tests/protected.rs` is unchanged); `crates/org-index/src/lib.rs` (`pub mod protect;`);
  `crates/org-index/Cargo.toml` (add `dirs = "6"`)

The move is a pure relocation: `protect` only reads (`normalize` canonicalizes) and adds no write, so it is not
the high-risk org-index filesystem work `loop.conf` names.

**Interfaces:**
- Produces:
  ```rust
  // org_index::protect
  pub fn normalize(p: &Path) -> PathBuf;
  pub fn check_not_protected(path: &Path, extra: &[&Path]) -> Result<(), String>; // was (path, normalize, extra)
  // en_app::app_data (the only writer in en-app)
  pub struct AppData { pub dir: PathBuf }
  impl AppData {
      pub fn new(dir: PathBuf, roots: &[&Path]) -> Result<AppData, String>;  // refuses a dir inside a protected path or a root
      pub fn read(&self, name: &str) -> Option<String>;
      pub fn write(&self, name: &str, text: &str) -> std::io::Result<()>;      // atomic; name is a plain file name
  }
  // en_app::settings
  pub enum Scheme { System, Light, Dark }
  pub struct Settings { pub root: PathBuf /* default dirs::home_dir()/org */, pub scheme: Scheme, pub default_fold: org_core::Startup /* Overview */,
                        pub sidebar_w: f32 /* 260 */, pub panel_open: bool, #[serde(flatten)] pub extra: serde_json::Map<String, serde_json::Value> }
  pub fn load(data: &AppData) -> Settings;     // missing or unreadable → defaults
  pub fn save(data: &AppData, s: &Settings) -> std::io::Result<()>; // re-reads settings.json first; Err if it exists and does not parse
  ```
  `org_core::Startup` gains no serde. `settings.rs` stores `default_fold` as a string (`"overview"`,
  `"content"`, `"showall"`, `"showeverything"`, `"show<N>levels"`).

- [ ] **Step 1: Write the failing tests** (`en-app/tests/settings.rs`; tempdirs only, marked `// gate: allowed`
  where they write):
  - `defaults_when_missing`.
  - `unknown_keys_survive_a_save`.
  - `unreadable_file_is_kept`: `{not json` gives defaults, `save` is `Err`, and the file is unchanged.
  - `app_data_refuses_protected`: `AppData::new` on `~/org/x` and on `<root>/sub` is `Err`.
  - `write_is_atomic_name_only`: `write("../x", …)` is `Err`.
- [ ] **Step 2:** Run `cargo test -p en-app -p org-index -p en-cli`. Expected: FAIL; en-cli's guard tests still pass
  after the move.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. fs-write-grep allows only `app_data.rs` in en-app.
- [ ] **Step 5:** Commit `feat(app): app data, settings; protect moved to org-index`.

### Task 8b: en-app — theme, fonts, assets, title bar

**Files:**
- Create: `crates/en-app/src/{theme.rs, fonts.rs, assets.rs, title_bar.rs}`; `crates/en-app/fonts/` (the 8 iA
  Writer TTFs and `OFL-iAWriter.txt`); `crates/en-app/tests/theme.rs`

**Interfaces:**
- Consumes: Task 8a's `Settings`, `Scheme`; Task 6a's `EditorTheme`.
- Produces:
  ```rust
  pub struct Palette { /* fg, bg, muted, accent, chip faces … */ }
  pub fn palette(dark: bool) -> Palette;
  pub fn editor_theme(p: &Palette) -> en_editor::EditorTheme;
  pub fn install(cx: &mut App, s: &Settings);  // resolves System from WindowAppearance; component::Theme::update
  pub fn en_app::fonts::register(cx: &mut App); // logs a load failure, never panics
  ```

- [ ] **Step 1: Write the failing tests** (`tests/theme.rs`):
  - `palette_contrast`: text on bg ≥ 4.5:1 in both schemes, and each chip face's text on its chip background
    ≥ 3:1.
  - `font_files_are_bundled`: a pure `fonts::font_files() -> Vec<(&'static str, &'static [u8])>` lists the 8 iA
    Writer TTFs, each non-empty, and `register` runs headless without panicking. (The test text system ignores
    `add_fonts`, so that the faces load is checked on Windows in Task 13.)
- [ ] **Step 2:** Run `cargo test -p en-app --test theme`. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - Port `theme.rs`, `fonts.rs`, `assets.rs` and `title_bar.rs` from ezwrite (`crates/ezw-desktop/src/`), keeping the
    `occlude()` note for Windows.
  - Choose the palettes: warm dark and light, with org-modern-like chip colours (TODO red, DONE green, tag
    muted, priority amber).
  - `en_app::init` now registers fonts and installs the theme.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): theme, fonts, assets, title bar`.

### Task 9a: en-app — workspace, file tree, opening files, background index

**Files:**
- Create: `crates/en-app/src/{workspace.rs, file_tree.rs, open.rs}`, `crates/en-app/tests/{file_tree.rs, workspace.rs}`
- Modify: `crates/en-app/src/main.rs`, `lib.rs`

**Interfaces:**
- Consumes: `org_index::{Index, IndexOptions}`, `Index::open`, `Index::save_cache`; Task 7's `OrgEditor`; Task 8a's
  `Settings`, `AppData`; Task 8b's theme.
- Produces:
  ```rust
  // file_tree.rs (pure)
  pub enum TreeRow { Folder { path: PathBuf, depth: usize, open: bool }, File { rel: PathBuf, depth: usize, title: Option<String> } }
  pub fn tree_rows(files: &[(PathBuf, Option<String>)], open: &BTreeSet<PathBuf>) -> Vec<TreeRow>; // folders first, then files, by name
  // open.rs
  pub struct Opened { pub doc: org_core::Document, pub lossy: bool }
  pub enum OpenError { Io(PathBuf, String) }
  pub fn read_document(path: &Path, defaults: &org_core::Defaults) -> Result<Opened, OpenError>; // non-UTF-8 → from_utf8_lossy, lossy = true
  // workspace.rs
  pub struct Workspace { /* settings, data, index: Option<Index>, status, active editor, sidebar state */ }
  impl Workspace {
      pub fn open_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>); // relative to the root unless absolute
      pub fn status(&self) -> &str;   // "Indexing…", "Folder not found: <path>", "<n> files", "Not UTF-8: <name>"
  }
  pub fn en_app::bind_keys(cx: &mut App); // the app:: rows (Global Constraints), plus en_editor::bind_keys
  ```
  - CLI: `en-app [--root DIR] [--data-dir DIR] [FILE…]`. `--root` overrides the setting for this run. Each FILE
    is opened, relative to the root or absolute.
  - The index opens with `cx.background_spawn(async move { Index::open(&opts) })` (`Index::open` is
    synchronous), with `cache_dir = Some(data.dir)`. Then `index.save_cache()` runs on the same background task,
    so the next start reads the cache (the spec's 2 s). The sidebar fills when it finishes.
  - A file is read and parsed off the UI thread; its editor appears when the parse is done. This task shows one
    editor at a time; Task 9b adds tabs.
  - A lossy file's editor has the "Not UTF-8" bar (Global Constraints).
  - All four `app::` actions are declared here (`build_action` fails for an unregistered name). `close_tab`,
    `next_tab` and `prev_tab` get their behaviour in 9b, and `toggle_properties` in Task 10.

- [ ] **Step 1: Write the failing tests:**
  - `file_tree.rs`: rows for `["a.org", "d/b.org", "d/e/c.org"]` with `open = {"d"}` are
    `[Folder d open, Folder d/e closed, File d/b.org, File a.org]`, with depths 0, 1, 1, 0.
  - `workspace.rs` (headless, tempdir root with 3 fixture files, tempdir data dir):
    - `window_opens_before_index`: right after open, `status() == "Indexing…"`; after `run_until_parked`, it is
      `"3 files"`, and the data dir holds the `index-*.json` cache.
    - `click_file_opens_it`: clicking a file in the tree shows its editor.
    - `missing_root_and_bad_file`: a missing root gives `"Folder not found: …"`. A file with invalid UTF-8 opens
      with the "Not UTF-8" bar, and `status()` is `"Not UTF-8: bad.org"`.
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): workspace, file tree, background index`.

### Task 9b: en-app — tabs and splits (dock port)

**Files:**
- Create: `crates/en-app/src/{dock.rs, tab_strip.rs}`, `crates/en-app/tests/tabs.rs`
- Modify: `crates/en-app/src/workspace.rs`

**Interfaces:**
- Consumes: Task 9a's `Workspace::open_file`.
- Produces: open files are tabs. `open_file` on a path that is already open focuses its tab. `app::close_tab`,
  `app::next_tab`, `app::prev_tab` work. Splits work as gpui-component's dock gives them.

- [ ] **Step 1: Write the failing tests** (`tests/tabs.rs`, headless):
  - `click_file_opens_tab`: clicking a file opens its tab; clicking it again focuses that tab and opens no
    second one.
  - `close_and_switch_tabs`: `ctrl-w` closes the active tab, and `ctrl-tab` / `ctrl-shift-tab` switch.
- [ ] **Step 2:** Run `cargo test -p en-app --test tabs`. Expected: FAIL.
- [ ] **Step 3:** Port ezwrite's `dock.rs` (661 lines) and `tab_strip.rs` (221, pure) from
  `crates/ezw-desktop/src/` to gpui-kit 0.9.0. Drop `Book`, `Tab::{Board, Sheet}`, `dock_drop` and sidebar
  drag; a tab holds one `OrgEditor`. The dock names ezwrite imports all still exist in gpui-component 0.9.0.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): tabs and splits`.

### Task 10: Outline sidebar, properties panel, narrowing marker

**Files:**
- Create: `crates/en-app/src/outline.rs`, `src/properties.rs`, `tests/panels.rs`
- Modify: `crates/en-app/src/workspace.rs`

**Interfaces:**
- Consumes: `org_core::{properties_with_file_level, outline_path}`; `EditorEvent`; `OrgEditor::jump_to_heading`;
  `View::narrowed`.
- Produces:
  - `pub fn outline_rows(doc: &Document) -> Vec<(usize /* idx */, usize /* level */, String /* title text */)>` (pure).
  - Sidebar: a Files section and an Outline section for the active tab. The outline is a `uniform_list`; a
    click jumps there.
  - Right panel, shown with `app::toggle_properties` (`panel_open` setting):
    - the heading's outline path;
    - a key/value list from `properties_with_file_level`, with file-level `#+PROPERTY` values tagged "file";
    - "No properties" when the list is empty.
  - Narrowed tab: a bar over the editor reads "Narrowed to <title> — Ctrl+X N W to widen".

- [ ] **Step 1: Write the failing tests** (`tests/panels.rs`, headless):
  - `outline_rows_of_d`: titles and levels of `D`.
  - `outline_click_jumps`: in OVERVIEW, clicking `*** A1a` puts point there and draws its row.
  - `properties_follow_point`: `#+PROPERTY: owner me` plus `* A` with `:ID: 1`. The panel lists `ID 1` and
    `owner me (file)`; moving to the preamble lists only the file values.
  - `narrow_bar_shows_and_hides`.
- [ ] **Step 2:** Run `cargo test -p en-app --test panels`. Expected: FAIL.
- [ ] **Step 3:** Implement. In the preamble there is no heading index: read `doc.settings.properties` and
  `doc.outline.file_properties` directly (`properties_with_file_level` takes a `usize`; org-core does not change).
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): outline sidebar, properties panel, narrowing bar`.

### Task 11: Remembered fold state

**Files:**
- Create: `crates/en-app/src/view_memory.rs`, `tests/view_memory.rs`
- Modify: `crates/en-app/src/workspace.rs`

**Interfaces:**
- Consumes: `View::remember`, `InitialFold::Remembered`, `AppData`.
- Produces:
  ```rust
  pub struct Memory { /* root → rel path → (blake3 hex of the text, Remembered) */ }
  pub fn load(data: &AppData) -> Memory;            // file "view-state.json"; unreadable → empty, the file is kept
  pub fn initial_for(m: &Memory, root: &Path, rel: &Path, text: &str, s: &FileSettings, default_fold: Startup) -> InitialFold; // the precedence rule
  pub fn record(m: &mut Memory, root: &Path, rel: &Path, text: &str, view: &View);
  pub fn save(data: &AppData, m: &Memory) -> std::io::Result<()>; // re-reads view-state.json first; Err if it exists and does not parse
  ```
  - `Remembered` needs `Serialize`/`Deserialize`. Add serde to `org-view` behind a `serde` feature that en-app
    enables.
  - Remember when a tab closes and when the window closes; save at those times only.
  - The memory keeps at most 500 files and drops the least recently recorded.

- [ ] **Step 1: Write the failing tests:**
  - `precedence`:
    - same text → `Remembered`;
    - text changed by one byte → `Startup` from `#+STARTUP`;
    - no `#+STARTUP` → `default_fold`.
  - `close_and_reopen_keeps_folds` (headless): CHILDREN on `* A`, close the tab, reopen; the rows are the same.
  - `cap_500`.
  - `unreadable_memory_is_kept`.
- [ ] **Step 2:** Run `cargo test -p en-app --test view_memory`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): remembered fold state`.

### Task 12: Timing mode and the headless performance proxy

**Files:**
- Create: `crates/en-app/src/timing.rs`, `crates/en-editor/tests/perf.rs`
- Modify: `crates/en-app/src/main.rs`

**Interfaces:**
- Produces: `en-app --timing FILE` opens FILE in a window and prints one line, then exits 0:
  `open N ms, first frame N ms, global cycle N ms (median of 9), scroll page N ms (median of 20), caret move N ms (median of 20)`.
  Each figure covers the action and the next frame.

- [ ] **Step 1:** Write `en-editor/tests/perf.rs`: `#[ignore]` budget tests in release, headless. They are a proxy:
  - the test text system shapes less than DirectWrite does;
  - the spec's gates are measured on Windows in Task 13.

  On `journal(3_500_000, 7)`:
  - `open_budget`: read from memory, parse, classify, rows and first drawn frame < 300 ms;
  - `global_cycle_frame_budget` < 50 ms;
  - `caret_move_frame_budget` < 16 ms;
  - `scroll_page_frame_budget` < 16 ms.

  On `big_section(655_000, 1)`: `huge_section_scroll_budget` < 16 ms. On `long_line(80_000)`:
  `long_line_caret_frame_budget` (caret moved into the long row, then a frame) < 16 ms.
- [ ] **Step 2:** Run `cargo test --release -p en-editor -- --ignored`. Fix until it passes (a miss is a
  `board.sh wait` with the numbers).
- [ ] **Step 3:** Implement `--timing`. Run it on Linux (`WAYLAND_DISPLAY= cargo run --release -p en-app -- --timing <journal>`)
  and add the numbers to `docs/perf.md`.
- [ ] **Step 4:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `perf(app): timing mode, headless proxy budgets`.

### Task 13: Windows run, timings and the user's visual check

**Files:**
- Modify: `docs/perf.md` (a "Viewer on Windows" section); `CLAUDE.md` (how to launch on Windows)

- [ ] **Step 1:** Run `tools/run-windows.sh --build`, then `tools/run-windows.sh app --timing <file>` for each of:
  - the generated `journal.org` (`en-cli gen-fixtures` into a scratch dir);
  - the largest file of each corpus through its Windows path (`\\wsl.localhost\<distro>\home\<user>\org\…` and
    `C:\Users\<user>\Documents\org\…`).

  Record the outputs in `docs/perf.md`. Any figure over the spec's gate (open 300 ms, global cycle 50 ms, caret or
  scroll frame 16 ms) is written up with what the frame spends, and the issue waits on the user with the numbers.
- [ ] **Step 2:** Commit `docs: viewer timings on Windows`.
- [ ] **Step 3:** Ask for the visual check: `tools/board.sh wait <#this issue> "Visual check on Windows: run
  tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\org' and look at …"`, with a checklist:
  - the file tree;
  - opening a journal file;
  - Tab and Shift+Tab;
  - `C-x n s` / `C-x n w`;
  - links and emphasis hidden until the caret enters them;
  - chips;
  - the properties panel (`C-c p`);
  - dark and light themes (edit `settings.json` `scheme`);
  - `alt-<` / `alt->` (on Windows they may arrive as `alt-shift-,` / `alt-shift-.`) and `ctrl-v` page down;
  - a non-UTF-8 file, if one is at hand, shows the "Not UTF-8" bar;
  - fold state kept after closing and reopening a tab.
  - en dash, em dash, curly quotes and narrow no-break space draw correctly in sidebar and editor (two notes
    from the corpus that use them); long sidebar titles stay on one line with an
    ellipsis and a hover tooltip (#30).

  The user's notes become follow-up issues; the plan is done when the user resumes the issue. The default
  root (`dirs::home_dir()/org`, i.e. `C:\Users\<user>\org`) does not exist on Windows, so the checklist starts with
  `--root`; setting `root` in `settings.json` makes it stick.

## Notes for later plans

- Plan 3: a lossy (non-UTF-8) tab must never be saved. Edits that add or remove lines need
  `Styler::splice_lines(old, new_len)`, an incremental `Lines` and a remap of `View`'s folds (all additive).
- Plan 4: link following reads `InlineObject.target`; `View::reveal` already opens drawers, for `id:` targets
  inside `:PROPERTIES:`.
- Architect ruling: `docs/superpowers/reviews/plan2-viewer/architect-1.md` (B1-B7 applied; minors 1-35 applied
  or recorded here).
