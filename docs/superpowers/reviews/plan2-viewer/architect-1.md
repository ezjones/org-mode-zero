CHANGES REQUIRED

# Plan 2 (read-only viewer): architect ruling 1

Plan: `docs/superpowers/plans/2026-11-17-emacsnext-plan2-viewer.md` at main `5b31d99`.

The design is sound. The crate split, the GUI-free `org-view`, the per-chunk orgize run, the `RowsChange` → `ListState::splice` contract and the read-only boundary all hold against the real APIs. What needs changing:

- three hand-checked test values are wrong;
- one invariant can't hold on synthetic text;
- two rules contradict Org or the spec;
- one rule breaks the plan's own Review Focus 4;
- two tasks are too big for one brief.

Every fix below is a text change to the plan. No second architect round is needed: the coordinator applies these fixes and checks them off against this list.

## Blocking

**B1. Three wrong expected values (bar a).** A literal implementer can't make these tests pass.

- **Task 4 `link_with_description`: `raw_of(4)` is 21, not 6.**
  - In `see [[https://x.org][site]] now`, the hidden prefix `[[https://x.org][` covers raw 4..21.
  - Display 4 is the `s` of `site`, at raw 21.
  - Checked: `${s%%site*}` has length 21.
- **Task 7 `click_sets_point_through_conceal`: the click gives raw 22, not 7.** Display 5 is the `i` of `site`.
  - Both plan numbers are display+2, as if only `[[` were hidden.
- **Task 3 `global_cycle`: CONTENTS shows five headings, not six.** `D` has `* A`, `** A1`, `*** A1a`, `** A2` and `* B`.
  - Fix: write the expected value as an explicit vector: `["pre", "* A …", "** A1 …", "*** A1a", "** A2", "* B …"]`.
  - That vector assumes B5's ellipsis rule.

**B2. The round-trip invariant can't hold on synthetic display text (bar a).**

- Task 4 `round_trip_maps` and Task 5 `corpus.rs` assert `display_of(raw_of(d)) == d` for every display index d of SHOW ALL rows.
- In SHOW ALL drawers stay folded, so each journal `:ID:` drawer is a row reading `PROPERTIES (n)`.
- The ` (n)` bytes have no raw source, and neither do the colon-free `PROPERTIES` and a folded heading's ` …`. No `raw_of` can make them round-trip.
- Fix, in both tests:
  - assert only for d inside a `segs` run (`seg.0 <= d < seg.0 + seg.2`), plus d = `text.len()`;
  - define `raw_of` on synthetic bytes as the raw start of the row's line;
  - add one assertion that a `FoldedDrawer` row's synthetic bytes map to the drawer's line start.

**B3. Task 2 `unclosed_block_runs_to_section_end` contradicts Org and the plan itself (bar a).**

- org-syntax gives the block pattern with its `#+end_NAME` line.
- `reference/org-mode/lisp/org-element.el:1227,1356,2446` say "Incomplete block: parse it as a paragraph".
- The test also contradicts Review Focus 2 ("an unclosed `#+begin_src` … the line shows plain") and Task 2's own unclosed-drawer rule.
- Fix:
  - Apply the drawer rule to blocks too: a block is matched only when its `#+end_NAME` exists before the next headline or EOF; otherwise the begin line is `Text` (it has no colon, so it isn't a `Keyword`).
  - Rename the test `unclosed_block_is_text` and expect line 1 `Text`, line 2 `Text`, line 3 `Heading(1)`.
  - In Task 3 Step 3, change "Org ends greater elements at a headline" to "a block or drawer must close before the next headline".

**B4. Task 9's non-UTF-8 handling contradicts the spec (bar a).**

- The spec (org-core section) says "A file that is not valid UTF-8 opens read-only with a notice".
- Task 9 and Review Focus 5 say it "opens no tab", and `missing_root_and_bad_file` asserts no tab.
- Fix, either of:
  - **(preferred)** `read_document` returns `Ok((Document, lossy: bool))`, parsed from `String::from_utf8_lossy`. The tab opens with a bar "Not UTF-8: <name> (shown read-only; � marks bad bytes)". The status still reads `Not UTF-8: bad.org`. The test asserts one tab plus the bar. Record in the ledger for plan 3 that a lossy tab must never be saved.
  - or keep "no tab" but list it in the plan as a deferral for the user to approve. Narrowing the approved spec isn't the coordinator's call.

**B5. OVERVIEW inside a narrowing, or in a file whose first heading isn't level 1, shows nothing (bar a; Review Focus 4).**

- Global Constraints say "OVERVIEW shows level-1 headings". Narrowed to `** A1`, that rule leaves zero rows.
- Task 3's visibility rule makes it worse: "a heading line is visible iff its parent is visible…" hides the narrowed root itself when its parent `* A` is folded.
- Org's `org-cycle-overview` (`org-cycle.el:680-695`) takes the level of the first heading in the accessible region and folds to that level.
- Fix, in the Global Constraints and Task 3 Step 3:
  - **Overview level.** OVERVIEW shows headings of level ≤ L, where L is the level of the first heading in the narrowed range, or in the file when not narrowed. CONTENTS and `ShowLevels(n)` count from the same L.
  - **Narrowed root.** The narrowed root heading is always visible.
  - **Ellipsis.** A heading row is `FoldedHeading` when the line after it is hidden. This covers CONTENTS rows, which the plan's "folded" wording leaves open.
  - **Tests to add:**
    - `overview_inside_deep_narrowing`: from SHOW ALL, `narrow_to_subtree` at `a1 body`, then `cycle_global` gives `["** A1 …"]`.
    - `narrow_and_widen`: state its start, SHOW ALL, and its expected rows `["** A1", "a1 body", "*** A1a"]`.
    - `global_cycle_respects_narrowing`: state its expected rows, `["* A …"]`.

**B6. Task 9 is too big for one brief (bar d).**

- Task 9 ports `dock.rs` (661 lines, tied to `Book` and `dock_drop`) and `tab_strip.rs` (221 lines) from gpui-kit 0.6.6 to 0.9.
- It also builds the workspace, the CLI, the background index, the file tree, `open.rs` and five headless tests.
- Fix: split it into two tasks.
  - **9a:** `file_tree.rs`, `open.rs`, the CLI, and a `Workspace` with the background index and `status()`, opening a single editor. Tests: `file_tree.rs`, `window_opens_before_index`, `missing_root_and_bad_file`.
  - **9b:** `dock.rs` and `tab_strip.rs` ported, with tabs and splits. Tests: `click_file_opens_tab`, `close_and_switch_tabs`.

**B7. Task 6 is too big for one brief (bar d).**

- Task 6 creates two crates (en-ext and en-editor) and the plan's first custom GPUI `Element`.
- In 0.9 that element has a measure closure that is `Fn(Size<Option<Pixels>>, Size<AvailableSpace>, &mut Window, &mut App) + 'static` (gpui-pre `window.rs:5465`).
- It also deals with `shape_text`, which returns `Result<SmallVec<[WrappedLine;1]>>`, and with re-shaping in prepaint.
- On top of that come chips, mono row backgrounds, a 3.5 MB render test and the test accessor.
- Fix: split it into two tasks.
  - **6a:** en-ext with its tests, `EditorTheme`, and `OrgEditor` with the `ListState` list, where each row is a `RowElement` drawing plain `DisplayLine.text`. Tests: `draws_overview_rows`, `big_file_draws_only_visible_rows`.
  - **6b:** `RowElement` spans as `TextRun`s, chips, mono font and row backgrounds, and the caret. Test: a chip test asserting the painted quad count or bounds.

## Minors ledger

1. **orgize `parse` takes `self`.** The signature is `ParseConfig::parse(self, input: impl AsRef<str>) -> Org` (orgize `config.rs:52`).
   - Fix: build one `ParseConfig` per document and call `cfg.clone().parse(chunk)` inside `catch_unwind`.
   - This compiles: ParseConfig is only `Vec<String>` plus an enum, so it is RefUnwindSafe.
   - The rowan `SyntaxNode` is `Rc`, so inline parsing stays on the thread that styles. The plan already does this.
2. **The TODO-flattening rule does nothing.** Heading titles go to orgize without stars or keyword, so `todo_keywords` never matters.
   - Fix: keep it, but say it is a guard, or drop it.
   - Note that a title starting `- `, `1. ` or `#+` parses as a list or keyword in orgize. That is harmless.
3. **A single 80 KB line exists and no budget covers it.**
   - A podcast note has an 80,215-byte line. The 16 KB chunk cap can't split a line, and one `RowElement` shapes and wraps all of it, again on every caret move into that row.
   - The `big_section` fixture has short paragraph lines. (The 655 KB file's longest line is 355 bytes.)
   - Fix:
     - Add `org_fixtures::long_line(80_000)`.
     - Add a `long_line_viewport_budget` to Task 5 and a `long_line_caret_frame_budget` to Task 12.
     - State the rule: a line over 16 KB is its own chunk.
     - Shaping can be split per wrapped segment later if the budget misses. A miss is a `board.sh wait`.
4. **The bare-link scan has no end rule.** Fix: a bare URL ends at whitespace, `>`, `]` or end of line, and drops trailing `.,;:!?)`. An angle link is `<` … `>` on one line.
5. **`heading_chips` doesn't give the display text.** Fix: state it, for example `"** TODO [#A] Title x y"` (tag colons hidden, keeping one space between tags), and say whether the stars stay. They do: `Stars` is on `**`.
6. **Two Task 2 details are open.**
   - `body_start`'s comment says "first line" while the test uses an offset. Fix: say it returns a byte offset.
   - `owner_is_innermost_section` names no document. Fix: give it, for example `"p\n* A\n** B\nb\n"`.
7. **The Task 3 visibility rule never names `Property` and `PropertiesBegin` lines.** Fix: say that property-drawer lines follow the drawer rule, and that a closed property drawer is one `FoldedDrawer { entries: n }` row.
8. **`reveal` at a point inside a closed drawer is unspecified.** Fix: say it also opens that drawer. Plan 4's links will jump to `:ID:` targets inside drawers.
9. **"Widen restores the fold state from before" is ambiguous.** Fix: say exactly what it means. Folds changed inside the narrowing persist after widen, as in Org, and widen only restores what the narrow call itself changed. Otherwise the user's unfolds are silently discarded.
10. **The 16 KB split point must be deterministic** (the cache key is the chunk's first line). Fix: split a run of `Text`/`Table` lines at the first line boundary at or past each 16 KB from the run's start. Finding a line's chunk scans `Lines` back to the run start, which is cheap: entries, not bytes.
11. **The plan names `LineLayout::x_for_index`, which a `WrappedLine` doesn't expose directly.**
    - What exists: `WrappedLine` derefs to `WrappedLineLayout` with `position_for_index(ix, line_height)` and `closest_index_for_position(pos, line_height)` (gpui-pre `text_system/line_layout.rs:381,448`).
    - Fix: use those for chips, the caret and click hit-testing.
12. **The click test needs the row's origin.** Fix: `drawn_rows` also records each row's paint origin (test accessor).
    - The test text system is `NoopTextSystem`, with a fixed advance of 0.6 × font size per UTF-16 unit (gpui-pre `platform.rs:1639-1683`).
    - Click at `origin.x + (5 + 0.5) × 0.6 × size`, mid-glyph, so `closest_index` can't round to 4.
13. **The `< 100` bound in `big_file_draws_only_visible_rows` is near its edge.** With 400 px overdraw on both sides, 1600 px is laid out (1200 at the top). Fix: set the test theme's size and line height and bound by `ceil((800 + 400) / line_height) + 2`, or count only painted rows.
14. **Action names don't match the table ids.**
    - `actions!(editor, [CycleLocal])` registers `editor::CycleLocal`, but the table says `editor::cycle_local`.
    - Fix, either of:
      - name each action, e.g. `actions!(editor, [#[action(name = "cycle_local")] CycleLocal])`;
      - use ezwrite's single `RunCommand { id }` action.
    - Then bind with `cx.build_action(id, None)`, `KeyBinding::load(keys, action, Some(Rc::new(KeyBindingContextPredicate::parse(ctx)?)), false, None, cx)` and `cx.bind_keys`. The `load` signature is from gpui-pre `keymap/binding.rs:51`.
    - `en_editor::bind_keys` binds only `editor::` rows. `app::` rows are bound by en-app in Task 9, because `build_action` fails for unregistered names.
15. **Fix the Global Constraints' reason for `KeyBinding::load`.** `KeyBinding::new` does take `&'static str`, but the table is already `'static`. The real reason is building actions by name. A one-line wording fix.
16. **gpui-base `Root` binds `tab`/`shift-tab` in its context** (`gpui-base root.rs:44-45`). The deeper `OrgEditor` context wins.
    - Fix: open the Task 7 key tests through `gpui_kit::open_window` (so `Root` is present) rather than a bare `add_window_view`, so the precedence is exercised.
    - Add `tab_then_shift_tab_then_tab`, checking that the local and global repeat states don't leak into each other.
17. **Some keys may misbehave on Windows.**
    - `alt-<` / `alt->` may arrive on Windows as `alt-shift-,` / `alt-shift-.`. `ctrl-v` is paste by habit. Headless tests won't show either.
    - Fix: add both to Task 13's visual checklist.
18. **`background_spawn` needs a future.** `Index::open` is synchronous. Fix: write `cx.background_spawn(async move { Index::open(&opts) })`. `Index` is Send.
    - The real signature is `background_spawn(impl Future + Send + 'static) -> Task<R>`, on `App` and `Context`, through the `AppContext` trait.
19. **The index cache is never saved.** `Index::open` only reads the cache; nothing in Task 9 calls `save_cache`, so start-up on the UNC root misses the spec's 2 s.
    - Fix: after `open`, call `index.save_cache()` on the background thread, with `cache_dir = AppData.dir`.
    - Amend the Global Constraint to say the only writers are `app_data.rs` and org-index's existing `cache.rs`, both into the data folder. The plan currently says "all through `app_data.rs`".
20. **`PROJECT_RULES` names the wrong writers.** `tools/loop.conf` `PROJECT_RULES` says files are written only in `cache.rs`, `gen.rs` and lines marked `// gate: allowed`. Every implementer gets that text, which contradicts Task 8. Fix: Task 1 also adds `crates/en-app/src/app_data.rs` to `PROJECT_RULES`.
21. **The move into org-index needs `dirs`.** `protect.rs` uses it, so Task 8 must add `dirs = "6"` to `crates/org-index/Cargo.toml`.
    - The signature changes from `check_not_protected(path, normalize, extra)` to `(path, extra)`.
    - en-cli's `check_cache_dir` and `check_out_dir` keep their names, so `tests/protected.rs` is unchanged.
22. **Task 8's move could read as high-risk.** `loop.conf` `HIGH_RISK` lists "anything in crates/org-index … that touches the filesystem". `protect::normalize` canonicalizes paths (a read).
    - Fix: one line in Task 8 saying the move is a pure relocation with no new writes, so the coordinator doesn't trigger an Opus review the roadmap doesn't call for.
23. **Task 1 needs rcatalog's lockfile pins.** With `test-support`, gpui-kit 0.9 builds only with `taffy 0.15.0` and `unicode-properties 0.1.3` in `Cargo.lock` (rcatalog's gpui-kit-0.9.md, test macro notes).
    - Fix: add a Task 1 step: `cargo update -p taffy --precise 0.15.0 && cargo update -p unicode-properties --precise 0.1.3` if the build fails.
24. **Wrong rcatalog path.** The headless model is at `crates/rcatalog-desktop/tests/misc/kit_headless.rs`, not `tests/kit_headless.rs`. It is the right pattern: `gpui_kit::open_window(...)` returns `Result<(AnyWindowHandle, Entity<V>)>`, and the window handle downcasts to `gpui_kit::base::Root`.
25. **ezwrite's atomic-write file lives elsewhere.** It is at `crates/ezw-core/src/store/atomic.rs`, not under `ezw-desktop`.
26. **Settings `save` needs a read-back rule.** `unreadable_file_is_kept` needs `save` to refuse, but `load` returns a bare `Settings`.
    - Fix: say `save` re-reads the existing file and refuses (`Err`) when it exists and doesn't parse.
    - Do the same for `view_memory::save`.
27. **The default root doesn't exist on Windows.** On the target platform, `dirs::home_dir()/org` is `C:\Users\<user>\org`, which does not exist.
    - That is fine, since the app shows "Folder not found", but Task 13's checklist should start with `--root`, as it does.
    - Note that `settings.json`'s `root` is the durable fix.
28. **`properties_with_file_level` has no preamble form.** It takes `idx: usize`, with no `None` for the preamble, and org-core can't change.
    - Fix: Task 10 calls it with `usize::MAX` for the preamble (`headlines.get` returns `None`), or reads `doc.settings.properties` and `file_properties` directly.
29. **`Workspace::open_file(rel)` can't open files outside the root.** The CLI accepts absolute FILEs, and plan 4's `file:` links will need paths outside the root.
    - Fix: take `&Path` and resolve it as "relative to root unless absolute".
30. **Plan 4 has to re-derive link targets.**
    - Fix: give `InlineObject` a `target: Option<Range<usize>>` (raw bytes of the link path) now. Plan 4's link following then reads it, instead of re-deriving it from `hidden`.
31. **`Styler::invalidate_lines` doesn't fit plan 3.**
    - The comment says "plan 3 uses it", but an edit that adds or removes lines shifts every cache key after it.
    - Fix: reword it to say plan 3 will add a `splice_lines(old, new_len)`.
    - This is not an interface redo: it's additive, and so is a `View` remap of folds after edits.
32. **Misindented table row.** The `planning_line` row in Task 4's table lacks the two-space indent. Markdown may break the table there.
33. **Test files that glob-import the Kit shadow `#[test]`.** `use gpui_kit::*;` brings GPUI's `test` macro in under test-support (gpui-kit `lib.rs`, the facade comment).
    - Fix: in test files that also have plain `#[test]` fns, import Kit names explicitly, or write `#[::core::prelude::v1::test]`.
34. **Two Task 7 tests have no start state.** Fix: state `Startup(ShowAll)` and point at `a body` for `point_lifts_on_fold`, and `Startup(Overview)` with point on `* A` for `tab_cycles_at_point` and `tab_then_move_then_tab_folds`.
35. **Task 8 is optionally split.** It is near the 30-turn line: a guard move plus four ported files of 635 lines, settings, app data, fonts and six tests.
    - Split it if the brief-writer counts it over: 8a is protect, app_data and settings; 8b is theme, fonts, assets and the title bar.

## Checked

- **Plan 1 API.** `Document`, `Outline`, `Headline` fields, `PropertyDrawer.range`, `Startup` variants (no serde), `subtree_range`, `heading_index_at`, `outline_path`, `properties_with_file_level(doc, idx: usize)`, `FileSettings::is_done`.
  - `org_index::{Index, IndexOptions { root, cache_dir: Option, defaults }}`; `Index::open` is sync and only reads, and `save_cache` writes.
  - en-cli `protect`/`normalize`, and `org_fixtures::{journal, edge_cases}`.
- **Gate.** `fs-write-grep` scans all crates, so adding `app_data.rs` is the right one-line change. `WAYLAND_DISPLAY` isn't exported yet. The `--full` tier runs `--ignored` and `windows-build`.
- **gpui-pre 0.3.11.**
  - `list(state, FnMut(usize, &mut Window, &mut App) -> AnyElement)`;
  - `ListState::new(count, ListAlignment, overdraw)`, `splice(Range, usize)`, `remeasure_items(Range)`, `scroll_to_reveal_item`, and variable heights;
  - `request_measured_layout` (Fn + 'static, gets `&mut Window`);
  - `Window::text_system() -> &Rc<WindowTextSystem>`, and `shape_text(text, size, runs, wrap_width, line_clamp) -> Result<SmallVec<[WrappedLine;1]>>`;
  - `KeyBinding::load` (6 args incl. `cx`), and `KeyBinding::new` needs `&'static str`;
  - `build_action`, `bind_keys`, and action `name =` override;
  - `uniform_list`;
  - `background_spawn`.
- **Headless testing (gpui-pre 0.3.11).**
  - `TestAppContext::windows() -> Vec<AnyWindowHandle>`.
  - `simulate_keystrokes` splits on `' '` and dispatches each, so `ctrl-x n s` works as a pending chord. The 1 s pending timeout doesn't fire on the manual test clock.
  - `simulate_click(pos, modifiers)`.
  - Test mode draws dirty windows on effect flush, so a paint-filled `drawn_rows` works.
  - `NoopTextSystem` fixed advance is 0.6 × font size.
- **gpui-kit 0.9.0 and gpui-base / gpui-component 0.9.0.**
  - `open_window(WindowOptions, cx, build) -> Result<(AnyWindowHandle, Entity<V>)>`, wrapping the view in `base::Root`.
  - `application()`, `assets::Assets` (default features), and `#[gpui_kit::test]` (GPUI's macro, with test-support).
  - `component::Theme::update(cx, FnOnce(&mut Theme))`, and `Root` binds tab/shift-tab.
- **orgize 0.10.0-alpha.10.**
  - `ParseConfig { todo_keywords: (Vec<String>, Vec<String>), use_sub_superscript, … }` and `UseSubSuperscript::{Nil, Brace, True}`.
  - `SyntaxKind` `LINK`/`BOLD`/`ITALIC`/`UNDERLINE`/`STRIKE`/`CODE`/`VERBATIM`, with marker tokens first and last. LINK is `[[`, `LINK_PATH`, `][`, the description, `]]`.
  - It doesn't parse bare or angle links, and `catch_unwind` compiles.
- **Task 3 table, row by row**, against `org-cycle.el:455-600` and the plan's visibility rule.
  - Correct: `overview_initial`, `tab_children`, `rows_change_is_local` (1..2, 5), `tab_subtree_on_repeat`, `tab_folds_when_not_repeated`, `no_children_goes_to_subtree`, `empty_entry_no_change`, `global_restarts_after_other_command`, `startup_variants`, `drawer_toggle`, `caret_lifts_out_of_fold` (row 1), `reveal_unfolds_ancestors` and `remember_round_trip`.
  - `global_cycle` has the count error (B1). The narrowing rows are underspecified (B5).
- **Task 4 strings, by hand.**
  - Correct: `link_without_description`, `link_revealed_at_point` (point 21), `emphasis_markers_hidden` and its face order, `bare_and_angle_links`, `done_keyword`, `keyword_line` and `planning_line`.
  - The `raw_of` error is B1, and the round-trip is B2.
- **Task 2 `kinds_of_a_full_entry`.** 17 lines, with kinds matching plan 1's planning and property-drawer parsers.
- **Sources.** ezwrite's shell file sizes, the run-windows.sh line ranges, and the 8 iA Writer TTFs plus `OFL-iAWriter.txt`. The corpus's longest lines: 355 B in the 655 KB file, and 80,215 B elsewhere.
- **Plans 3 and 4.** No plan 2 interface must be redone. Fold remap, incremental `Lines`, presets and link targets are all additive (minors 30, 31).

## Fix check (git diff 5b31d99..a8c981a)

CHANGES REQUIRED. B1–B7 are all closed. The fix adds one new test that cannot pass (N1). That is a one-line text change and needs no new ruling.

- **B1: closed.**
  - `raw_of(4)` = 21 is correct: in `see [[https://x.org][site]] now`, `[[` sits at 4..6, the path at 6..19 and `][` at 19..21, so `s` is at 21.
  - The click now gives raw 22 (the `i`, display 5) at `origin.x + 5.5 × 0.6 × 16`.
  - The CONTENTS vector `["pre", "* A …", "** A1 …", "*** A1a", "** A2", "* B …"]` matches `D` under the new ellipsis rule. `*** A1a` and `** A2` are followed by shown headings; the other three headings are followed by hidden bodies.
- **B2: closed.** Both tests now assert only inside `segs` runs and at `text.len()`. `raw_of` sends synthetic bytes to the line start (the interface comment says so), and the `FoldedDrawer` assertion is added. `corpus.rs` points at the same invariant.
- **B3: closed.** The Task 2 rule and the Global Constraint say a block or drawer must close before the next headline or EOF. The test is renamed `unclosed_block_is_text` and expects Text, Text, Heading(1). The "greater elements" wording is gone.
- **B4: closed (the preferred option).**
  - `read_document` returns `Opened { doc, lossy }`, built with `from_utf8_lossy`, and the editor shows the bar.
  - Review Focus 5 and `missing_root_and_bad_file` are updated. The test checks the bar and the status; it can't count tabs because 9a has none, which is equivalent.
  - "Never save a lossy tab" is recorded for plan 3.
- **B5: closed.**
  - The Global Constraints now have L, the narrowed root that always stays visible, and the ellipsis rule. `ShowLevels(n)` covers headings of level ≤ L + n − 1.
  - All three tests now have a start state and expected rows, and I hand-checked them: `["** A1", "a1 body", "*** A1a"]`, `["* A …"]` and `["** A1 …"]`.
  - The fix adds `folds_inside_narrowing_survive_widen`, `["pre", "* A …", "* B", "b body"]`, which is also correct.
- **B6: closed.** Task 9 is split into 9a and 9b as the ruling asked.
  - 9a has the workspace, file tree, `open.rs`, the CLI and the index, with one editor at a time.
  - 9b has the dock and tab-strip port, with `click_file_opens_tab` and `close_and_switch_tabs`.
- **B7: closed.** Task 6 is split into 6a and 6b.
  - 6a has en-ext, `EditorTheme`, the list and a plain-text `RowElement`. The measure closure is described correctly.
  - 6b has `TextRun`s, chips, mono font, backgrounds and the caret, plus a test that checks chip quads (`drawn_quads`).

No stale task references remain. A grep finds no bare "Task 6", "Task 8" or "Task 9", and every Consumes line is produced by an earlier task.

### New issues

- **N1 (blocking, bar a): Task 8b's `fonts_register` cannot pass headless.**
  - The test platform uses `NoopTextSystem` (gpui-pre `platform/test/platform.rs:134`). There, `add_fonts` is a no-op `Ok(())` and `all_font_names` returns `Vec::new()` (`platform.rs:1597-1603`). So the iA Writer families never appear in `cx.text_system().all_font_names()`.
  - Fix, either of:
    - assert something the test platform can see, for example a pure `fonts::font_files()` that lists 8 non-empty TTF blobs, and `register` returning `Ok`;
    - drop the test and leave the font check to Task 13's Windows visual check.
- **N2 (minor): 9a binds app:: rows whose actions arrive later.**
  - `en_app::bind_keys` binds every app:: row, but `close_tab`, `next_tab` and `prev_tab` get their behaviour in 9b, and `toggle_properties` in Task 10. Since `build_action` fails for an unregistered name, 9a must declare all four app:: actions. Their handlers come later.
  - Fix: one line in 9a saying so.
- **N3 (minor): "the line after it is hidden" is ambiguous at the end of a narrowing.**
  - In `narrow_and_widen`, the line after `*** A1a` is `** A2`, which is outside the narrowing. If "hidden" covers lines outside the narrowing, `*** A1a` gets a `" …"` that the expected value doesn't have.
  - Fix: "hidden by a fold, within the accessible range".

### Minors

All 35 were applied in the diff or recorded in "Notes for later plans". None was dropped without a note.
