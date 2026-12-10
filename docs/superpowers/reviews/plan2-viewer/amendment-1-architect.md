# Plan 2, amendment 1: architect ruling

**Verdict: APPROVE WITH FIXES.** None of the findings needs a redesign. Apply the six blocking fixes below to the
amendment text before the loop takes 10b, and split 10f in two.

**Bar.** A finding is blocking when it breaks behaviour, breaks existing tests, makes a task impossible or too
ambiguous to implement one reasonable way, breaks the read-only boundary (writers: `app_data.rs` and org-index
`cache.rs`, into app data only), or breaks the big-file rule. Everything else is a numbered minor.

**Checked against the code (worktree `plan2-viewer`, HEAD `fc8f10f`):**
- `raw_of(0) == 3`, `display_of(0) == 0` and `display_of(3) == 0` agree with `DisplayLine::raw_of`/`display_of`
  when the hidden stars are simply not pushed into `segs`.
- Row height is `height_of(wrapped lines, theme.line_height)` from a measured layout inside `list(ListState)`.
  If the heading row shapes at `size × m` and measures with `line_height × m`, the 1.6 / 1.35 ratios come out
  exactly (lh 20 gives 32 and 27, read from `DrawnRow.origin.y` deltas).
- `Styler::new()` with `{false, false}` is today's code path. No en-app test reads drawn heading text, so every
  existing org-view and en-editor test stays green.
- `file_entry` is the only `FileEntry` constructor. A version mismatch or a missing field already gives an
  empty cache and a full rebuild (`cache.rs::load`), so the old-cache path exists.
- These gpui-kit 0.9.0 APIs exist: `Input::{appearance, bordered, focus_bordered}`, `InputState::placeholder`
  (gpui-base `state.rs:1084`), `InputEvent::Change`, `Icon::rotate` and `IconName::ChevronRight`.
  `ListState::{reset, remeasure, remeasure_items, splice, scroll_to}` exist too, with the semantics noted below.
- The level-stack values in `headings_nest_under_their_file` and `skipped_level_is_one_step` are right. This is
  display nesting and does not contradict CLAUDE.md's sibling rule (in Org's outline too, `mid` is a child of `A`
  and not a sibling of `deep`). It does not mislead.
- `filter_rows_budget` (30k headings, ≤ 20 ms) is feasible. `tools/gate.sh --full` already runs
  `cargo test --release --workspace -- --ignored`, so en-app's ignored test is picked up without a gate change.

## Blocking

### B1. 10f: the stars never show when the caret moves onto a heading
- **Where:** 10f, the "unless the point is on that line" rule, and `Styler::line`'s cache.
- **What's wrong:** `OrgEditor::place` only calls `list.remeasure_items` for the old and new rows. It never calls
  `invalidate_lines`. `Styler::line` returns the cached entry when `kind` matches and the reveal mask over the
  line's inline-object ranges is unchanged. Stars are not an inline object. When the caret enters a heading
  outside every link and emphasis, the mask is unchanged, so the cached hidden-stars line is returned and the
  stars never show. The org-view test as written uses a fresh call or Styler per case, so it would pass anyway.
- **Fix text (add to 10f's Interfaces):** "While `hide_stars` is on, a heading line's cache entry also keys on
  whether the point is on the line, `ls <= p <= le` (the caret's own test, so a point at the line end counts).
  Implement it by adding the range `ls..le + 1` to the entry's `ranges`/`mask` (or with an explicit `on_line:
  bool` field). `heading()` shows the stars and the space after them when that bit is set. The hidden range is
  clamped to `le`." Add to the test `rendered_heading_hides_stars`: "on **one** `Styler`, with no
  `invalidate_lines`: style with the point elsewhere, then on the line (stars show), then at the line's end (stars
  show), then elsewhere again (hidden)."

### B2. 10f: chips cannot keep the body size inside a scaled heading row
- **Where:** 10f, "TODO, priority and tag chips are unchanged and keep the body size".
- **What's wrong:** `TextRun` (gpui-pre `text_system.rs:1070`) has no font-size field. `RowElement` shapes the
  whole row in one `shape_text(text, theme.size, runs, width)` call and uses that for wrapping, chip quads, the
  caret and click mapping. Mixed sizes would mean rewriting `row.rs` to shape segments separately and lay out the
  wrapping by hand. The spec's user decision ("size and colour by level") does not ask for body-size chips.
- **Fix text:** replace the sentence with: "TODO, priority and tag chips keep their faces and colours. They are
  shaped with the rest of the row at `size × multiple` (gpui shapes a line at one size). The chip quads, the caret
  and the press mapping use the row's `line_height × multiple`."

### B3. 10d: a chip's `done` flag cannot come "from the file's settings"
- **Where:** 10d, `chips`: "`done` from the file's settings (a keyword is done if any file declares it done)".
- **What's wrong:** `FileEntry` and `HeadingEntry` keep no TODO sequences, only `todo: Option<String>`. `chips(index,
  defaults)` has no data to apply the rule.
- **Fix text:** "`done` is true when the keyword is a done word of `Defaults`. Keywords not in `Defaults` are listed
  after them by name, with `done: false`." (Later, if wanted: `FileEntry.done_words` could join the same
  `VERSION = 2` bump in 10e. That is not required now.)

### B4. 10b/10c: `ListState::reset` on every fold click scrolls the sidebar to the top
- **Where:** 10b Workspace ("rebuilt (`ListState::reset`) when the index loads or the folds change").
- **What's wrong:** `reset` calls `set_scroll_anchor(None)` (gpui-pre `list.rs:355-365`). A chevron click far
  down a long tree would throw the view back to the top.
- **Fix text:** "When the folds, filter or counts change, or the index refreshes, the new rows replace the old
  ones by `ListState::splice` of the differing middle: keep the common key prefix and suffix of the old and new
  `Vec<Row>` and splice the rest. `reset` is used only for the first index load. Add the headless test
  `fold_keeps_scroll`: scroll the sidebar down, toggle a visible row, and check that `logical_scroll_top().item_ix`
  is unchanged."

### B5. 10c: the end of a fold tween is undefined
- **Where:** 10c, the motion bullet, together with the Global Constraints change ("Building the row vector …
  runs only when the folds, the filter or the index change, never per frame").
- **What's wrong:** A closing fold keeps its children in the rows until the tween ends (`E/sidebar.rs:207-220`,
  `drawn_open`), so the rows must be rebuilt once more when it ends. An opening row needs one last remeasure at
  f = 1, but on that frame `running` is already false. As written, the implementer gets rows that are never
  removed, or rows stuck at about 0.98 × `ROW_H`.
- **Fix text:**
  - Add to 10c: "While a fold runs, the rows are `rows(..)` over the folds with closing-in-progress keys still
    open (ezwrite's `visible_rows`). The sidebar keeps the set of keys that were animating. On the first render
    where a tween that was running is done, it rebuilds the rows once (B4's splice) and remeasures the rows that
    were animating, then forgets them. Add the headless test `closing_fold_drops_its_rows`: after the clock passes
    `DURATION_MS`, the children are gone from the rows and every row is `ROW_H` tall."
  - In the Global Constraints bullet, replace "never per frame" with "never per frame (once more when a closing
    tween ends)".

### B6. 10b: deleting `file_tree.rs` breaks existing tests
- **Where:** 10b Files ("remove `src/file_tree.rs` and its test once nothing uses it").
- **What's wrong:** `tests/workspace.rs` (`click_file_opens_it`, and the row-height test on the `tree-row-0` and
  `tree-row-1` debug bounds) and `tests/tabs.rs` (folder and file clicks) drive the sidebar through `w.tree()` and
  `TreeRow`. "Once nothing uses it" leaves open whether 10b ports them or keeps the old module beside the new one.
- **Fix text:** "Port `tests/workspace.rs` and `tests/tabs.rs` from `w.tree()`/`TreeRow` to
  `w.sidebar_rows()`/`RowKind`, with the same assertions. Rename the `tree-row-N` debug ids to `sidebar-row-N`. A
  folder click toggles `dir:<rel>`. Then delete `src/file_tree.rs` and `tests/file_tree.rs`, after moving Task
  9c's cases from `tests/file_tree.rs` (one-line rows, ellipsis) into `tests/sidebar_rows.rs`."

## Sizing (asked)

- **10f must split** (it touches three crates, and the row-scaling work in `row.rs` is the risky part):
  - **10f (org-view):** `DisplayOptions`, `with_options`/`set_options`, hidden stars with B1's cache key,
    `show_markup`. Tests `rendered_heading_hides_stars`, `show_markup_conceals_nothing`, and `round_trip_maps` run
    also with `{hide_stars: true}` and `{show_markup: true}`. Run Task 5's budgets with the rendered options
    (`cargo test --release -p org-view -- --ignored`; add `org-view/tests/perf.rs` to Files).
  - **10g (en-editor + en-app):** `EditorTheme::heading`, the scaled heading rows (B2), `OrgEditor::set_display`,
    the eight palette colours, the setting, `app::toggle_markup` / `ctrl-c m`. Tests
    `heading_rows_scale_by_level` and `toggle_markup_flips_and_saves`.
  - Insert 10g after 10f in the loop order.
- **10b** is the heaviest of the rest but fits if B6's test ports are spelled out as above. 10c, 10d and 10e fit.

## Ordering

10 → 10b → 10c → 10d → 10e → 10f (→ 10g) has no hard backward dependency. Two forward references need wording
(minors 1 and 2).

## Minors

1. **10b `rows` signature.** It names `Filter` (10d) and `Counts` (10e) before they exist. Write: "10b:
   `rows(index, open)`. 10d adds `filter: &Filter` (in `filter.rs`). 10e adds `counts: Counts` (in
   `sidebar_rows.rs`). Each updates its callers."
2. **10c "Nothing matches".** It cannot be shown or tested before the filter exists. Move that empty state to 10d.
3. **Depth type.** ezwrite's `depths: &[u8]` with `saturating_add` caps at 255. Port `row_factors` and
   `heading_depths` on `usize` (CLAUDE.md: no depth cap).
4. **Heading-row click on a file that is not open.** `open_file` reads asynchronously (`pending`). Keep a pending
   jump `(path, offset)` and apply it when that file's editor is created. The same goes for back/forward. If the
   indexed offset is stale (the file changed since indexing), `heading_index_at` picks the heading there, which is
   acceptable.
5. **History.** back/forward must not call `visit`. A tab switch is not a visit. Only a file opening into a new
   tab and a sidebar heading click are.
6. **Chips plus text.** Say explicitly: "With a chip on, files and folders match only through their headings (a
   file name or path match alone does not show a file)." Also: a file shown because its name matches shows no
   heading rows unless some heading matches, and its `open` is false.
7. **`show_markup` scope.** Say whether tag colons show (suggested: yes, the raw `:x:y:`), and that the folded
   drawer chip `PROPERTIES (n)` and the `" …"` stay synthetic.
8. **New editors.** "Every editor the workspace creates gets `set_display` with the current setting before its
   first frame." Otherwise new tabs open in `Styler::new()` mode with stars shown. Optionally pass the options to
   `OrgEditor::new`, to avoid a second `remeasure()`.
9. **`EditorTheme` field.** Whatever field backs `heading(level)` also has to be added to the struct literals in
   `en-editor/tests/{render, keys, style}.rs`. Those test-helper edits are allowed (no assertion changes).
   `en-app/src/theme.rs` `faces_of` should take its per-level colour from `Face::Heading(level)`.
10. **`sidebar_open` size and staleness.** After Expand all on the user's tree this is tens of thousands of keys,
    written (with fsync, after a re-read and parse) on every fold click, and `h:<rel>:<offset>` keys go stale when
    files change. Prune the set to the keys present in the current rows' universe on save. Consider saving it at
    window close, or debouncing it, rather than per click.
11. **`vertical()` onto a heading.** It styles the target row with `point: None`, so with stars hidden the goal
    column maps onto the hidden text. Once the caret lands, the stars show and the caret sits `level + 1` columns
    further right on screen. This is acceptable (the goal column is kept), but say so, so it is not "fixed" into a
    bug.
12. **Cache test values.** `org-index/tests/cache.rs::corrupt_or_old_cache_rebuilds` has
    `{"version":1,…[{"nonsense":1}]}`. After the bump it is rejected on version alone. Change it to `"version":2`
    so it still exercises the bad-files path, and let `old_cache_version_is_rebuilt` cover version 1.
13. **`words` cost.** `split_whitespace().count()` is one extra pass per parsed file. Plan 1's index budgets still
    apply under `gate.sh --full`. Note it in 10e Step 3.
14. **Escape in the filter.** gpui-base's `InputState` binds `escape` in its own context and may consume it. Use
    `clean_on_escape()` for the text, and clear the chips from a Workspace-level `escape` action, or check that it
    propagates. Verify in the headless test `escape_clears_filter_and_chips` (add it to 10d).
15. **`chips()` cost.** Compute the chips when the index loads or refreshes, not per render.
16. **Selected row when hidden.** When the heading that holds the point is inside a closed row, select its
    nearest visible ancestor row (file or heading). Say which.
17. **Task 10 Files.** Drop `src/outline.rs` from Task 10's Files list now that `outline_rows` is gone.
18. **Heading size multiple vs `page_rows`.** `page_rows` divides by `theme.line_height`. With taller heading
    rows a page moves slightly fewer screens. That is harmless; it needs no change.

## Fix check (commit ce4a067, diff from ce6c689)

**Result: PASS.** Every finding is resolved and the fix adds nothing blocking. One wording leftover, below, is
worth a one-line edit.

| Finding | Status |
|---|---|
| B1 (star reveal and the cache key) | Resolved: 10f keys the entry on "point on the line" (`ls <= p <= le`), and the test uses one Styler with no invalidation, including the point at the line end. |
| B2 (chip size) | Resolved: 10g shapes the chips at the row's size, and the quads, caret and press mapping use the scaled line height. |
| B3 (chip `done`) | Resolved: `done` comes from `Defaults`; other keywords are `false`. |
| B4 (scroll on fold) | Resolved by the Global Constraints splice rule, 10b's splice bullet and `fold_keeps_scroll`. See the leftover. |
| B5 (end of a tween) | Resolved: 10c rebuilds and remeasures once after a tween ends; `closing_fold_drops_its_rows`; the Global Constraints exception. |
| B6 (`file_tree.rs` tests) | Resolved: the ports and the 9c case move are in 10b Files and Step 3. |
| 10f/10g split | Done and ordered (10f, then 10g, then 11). 10f is org-view only; 10g consumes it. |
| Minors 1-18 | All applied (1: `rows` signature grows in 10d and 10e; 2: "Nothing matches" moved to 10d; 3: `usize`; 4: pending jump; 5: visit rules; 6: chips plus text; 7: `show_markup` scope; 8: new editors get the options; 9: the test literals; 10: prune, save at close; 11 and 18: written up as accepted; 12: cache literal; 13: `words` cost; 14: escape; 15: chips per load; 16: selection fallback; 17: `outline.rs`). |

**Leftover (minor, wording):** 10b's Workspace bullet still says "rebuilt (`ListState::reset`) when the index
loads or the folds change", which contradicts the splice bullet just below it. Replace it with "rebuilt when the
index loads (`ListState::reset` the first time, splice after) or the folds change (splice)". The
`fold_keeps_scroll` test already pins the right behaviour, so this is not blocking.
