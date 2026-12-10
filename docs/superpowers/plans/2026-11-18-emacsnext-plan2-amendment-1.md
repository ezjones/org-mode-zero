# Plan 2, amendment 1: ezwrite's sidebar and rendered headings

> Amends `docs/superpowers/plans/2026-11-17-emacsnext-plan2-viewer.md` (its Global Constraints, Review Focus and
> rules stay binding). Asked for by the user on 2026-11-18 after trying the Task 9a build; recorded in the spec's
> "Decided by the user". It replaces Task 10's sidebar part and adds Tasks 10b-10g. The loop takes them in the
> order 10, 10b, 10c, 10d, 10e, 10f, 10g, then 11, 12, 13. Architect ruling:
> `docs/superpowers/reviews/plan2-viewer/amendment-1-architect.md` (B1-B6, the 10f/10g split and minors 1-18 applied).

**Goal:** the sidebar looks and moves like ezwrite's (headings nested under files, fold motion, filter with
TODO chips and counts, back/forward), and headings render like ezwrite's Markdown headings, with a toggle that
shows the raw Org markup.

**Source of the port:** `~/gitrepos/ezwrite/.worktrees/native-windows/native/crates/ezw-desktop/src/` (`E/`) and
`.../ezw-core/src/` (`C/`), on gpui-kit 0.6.6; every API they use exists in 0.9.0 (checked:
`Input::{appearance,bordered,focus_bordered}`, `InputState::new(..).placeholder(..)`, `InputEvent::Change`,
`Icon::rotate`, `IconName::ChevronRight`, `canvas`, `PathBuilder`, `paint_path`, `request_animation_frame`).
Writes are out: drag, add, rename, trash, folder swatches, Codex.

## Changes to Global Constraints

- The sidebar filter box uses gpui-component's `Input`. The rule "the Org view does not use gpui-kit's editor or
  `Input`" is about the Org view only.
- `org-index` may also gain `FileEntry.words: usize` (Task 10e), with the cache `VERSION` raised to 2 so an old
  cache is rebuilt, not misread. `org-core` is still unchanged.
- The sidebar draws only what is in view, like the editor: rows go through gpui `list(ListState)` (rows have
  different heights: top folders have a top margin, rows mid-fold are clipped). Building the row vector is pure
  and runs only when the folds, the filter, the counts or the index change, never per frame (once more when a
  closing fold's motion ends, Task 10c). New rows replace old ones by `ListState::splice` of the differing middle
  (keep the common key prefix and suffix); `ListState::reset` only on the first index load, because `reset` drops
  the scroll position.
- Depths and levels are `usize` everywhere in the port (ezwrite's `u8` depths with `saturating_add` are not
  copied; no depth cap).
- Plugins (spec, 2026-11-18): org-roam and dailies come later as plugins on `en-ext`. This amendment adds no
  plugin API, but keeps the sidebar's row model pure and in its own module (`sidebar_rows.rs`) so that plan can
  add sections without rewriting it.

---

### Task 10 (as built): properties panel, narrowing marker and a plain outline

Task 10 ran as originally written before this amendment reached the board (the loop takes a plan's first open
task whatever its board status). It built the right panel, the narrow bar, `outline_rows` and a plain Outline
section in the sidebar. Task 10b replaces that Outline section with headings nested under files.

### Task 10b: sidebar row model, headings nested under files

**Files:**
- Create: `crates/en-app/src/sidebar_rows.rs` (pure), `crates/en-app/tests/sidebar_rows.rs`
- Modify: `crates/en-app/src/workspace.rs`, `src/settings.rs`, `tests/workspace.rs`, `tests/tabs.rs`
- Delete: `src/file_tree.rs`, `tests/file_tree.rs` (after the ports in Step 3); Task 10's Outline section in the
  sidebar (its `outline_click_jumps` test becomes `clicking_a_heading_row_jumps_there`; `outline_rows` and its test
  `outline_rows_of_d` go too unless something else uses them)

**Interfaces:**
- Consumes: `org_index::{Index, FileEntry, HeadingEntry}` (`level`, `title`, `todo`, `tags`, `offset`); Task 9c's
  one-line row rule; `OrgEditor::jump_to_heading`, `OrgEditor::set_point`, `OrgEditor::point`.
- Produces:
  ```rust
  pub type Open = BTreeSet<String>;              // keys of open rows; everything else is closed
  pub enum RowKind { Folder { rel: PathBuf, top: bool }, File { rel: PathBuf }, Heading { rel: PathBuf, offset: usize, level: usize, todo: Option<String> } }
  pub struct Row { pub key: String, pub kind: RowKind, pub depth: usize, pub label: String,
                   pub has_children: bool, pub open: bool, pub count: Option<usize> }
  pub fn rows(index: &Index, open: &Open) -> Vec<Row>;  // 10d adds `filter: &Filter`, 10e adds `counts: Counts`; each updates its callers
  pub fn toggle(open: &mut Open, key: &str);
  pub fn expand_all(index: &Index) -> Open;      // every row with children
  pub fn collapse_all() -> Open;                 // empty
  pub fn reveal(open: &mut Open, index: &Index, rel: &Path, offset: Option<usize>); // opens every ancestor of that row
  ```
  - Keys: `dir:<rel>`, `file:<rel>`, `h:<rel>:<offset>` (`rel` with `/` separators).
  - Order: folders first, then files, by name (as `tree_rows`); a file's headings in file order.
  - Label: a file's `#+TITLE`, else its file name; a heading's title. A top folder (depth 0) is `top`.
  - Heading depth = file depth + 1 + its nesting, where nesting comes from a level stack (a skipped level counts as
    one step: `* A` then `*** B` puts B one step under A). A heading's children are the following headings nested
    under it; it folds on its own. A file with headings `has_children`.
- Settings gain `sidebar_open: Vec<String>` (default empty). It is saved through `app_data.rs` when the window
  closes (not per click), pruned to keys that exist in the current index; `h:<rel>:<offset>` keys go stale when a
  file changes, and pruning drops them.
- `Workspace::sidebar_rows(&self) -> &[Row]` (test accessor); row debug ids are `sidebar-row-N`.
- Workspace: the sidebar is a `list(ListState)` over `rows(..)`, rebuilt when the index loads (`ListState::reset`
  the first time, splice after) or the folds change (splice). Clicking a chevron toggles; clicking a file row opens it (9b's tab rules); clicking a
  heading row opens its file and calls `jump_to_heading` on the heading at that `offset` (look it up with
  `org_core::heading_index_at`). The file may still be opening (`open_file` reads off the UI thread): keep a pending
  jump `(path, offset)` and apply it when that file's editor is created. A stale offset (file changed since
  indexing) lands on whatever heading `heading_index_at` finds there; that is accepted. The heading row that holds
  the active tab's point is the selected row and follows the caret; if that heading is inside a closed row, the
  nearest visible ancestor row (heading or file) is selected instead.
- Rows change by `ListState::splice` (Global Constraints), so a fold click keeps the scroll position.

- [ ] **Step 1: Write the failing tests** (`tests/sidebar_rows.rs`, pure: build `Index` values in code or from a
  tempdir root of `org-fixtures` strings; ezwrite's tests at `E/sidebar_rows.rs:509-741` are the model):
  - `headings_nest_under_their_file`: `notes/a.org` = `"#+TITLE: Alpha\n* A\n** A1\n*** A1a\n** A2\n* B\n"` with
    `dir:notes`, `file:notes/a.org` and `h:notes/a.org:<offset of * A>` open: labels
    `["notes", "Alpha", "A", "A1", "A2", "B"]`, depths `[0, 1, 2, 3, 3, 2]`; `A1` has children and is closed.
  - `skipped_level_is_one_step`: `"* A\n*** deep\n** mid\n"` with all open: `deep` and `mid` both one step under
    `A`.
  - `closed_rows_hide_descendants_only`; `toggle_flips`; `collapse_all_then_expand_all`;
    `reveal_opens_ancestors_only`.
  - Headless (`tests/workspace.rs`): `clicking_a_heading_row_jumps_there` (a file in OVERVIEW; clicking the
    `*** A1a` row opens the file, the point is on that line and that line is drawn); `selected_row_follows_caret`;
    `fold_keeps_scroll` (scroll the sidebar down, toggle a visible row: `logical_scroll_top().item_ix` is unchanged).
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement, porting `E/sidebar_rows.rs` (`Row`, `level`, `sheet_rows`, `heading_depths`,
  `toggle_fold`, `expand_all`, `collapse_all`, `reveal`, about 280 lines) onto the index; drop Section, Codex and
  Trash rows. Rows stay one line with an ellipsis (Task 9c). Port `tests/workspace.rs` and `tests/tabs.rs` from
  `w.tree()` / `TreeRow` to `w.sidebar_rows()` / `RowKind` with the same assertions (a folder click toggles
  `dir:<rel>`; debug ids `tree-row-N` become `sidebar-row-N`). Move Task 9c's cases (one-line rows, ellipsis)
  from `tests/file_tree.rs` into `tests/sidebar_rows.rs`. Then delete `src/file_tree.rs` and `tests/file_tree.rs`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Commit `feat(app): sidebar rows with nested headings`.

### Task 10c: sidebar look and fold motion

**Files:**
- Create: `crates/en-app/src/fold_anim.rs` (pure), `crates/en-app/tests/fold_anim.rs`
- Modify: `crates/en-app/src/workspace.rs` (or a new `src/sidebar.rs` holding the sidebar's render)

**Interfaces:**
- Consumes: 10b's `Row`, `rows`, `toggle`, `expand_all`, `collapse_all`.
- Produces: `fold_anim` with ezwrite's names and constants (`DURATION_MS = 180`, `SNAP_ROWS = 50`, `Tween`,
  `ease_out` = `1 - (1 - t)^3`, `row_px`, `snaps`, `changed_rows`, `apply`, `row_factors`, `running`).

- [ ] **Step 1: Write the failing tests:** port `E/fold_anim.rs`'s tests (155-270) as they are:
  `progress_follows_the_start_time`, `ease_out_is_monotone_and_pinned`, `a_reversal_starts_from_where_it_is`,
  `the_snap_threshold_and_the_row_diff`, `apply_starts_reverses_and_snaps`,
  `rows_under_a_running_tween_scale_and_others_do_not`, `frames_are_wanted_only_while_something_runs`,
  `fold_height_is_a_function_of_elapsed_time_and_lands_exactly`, `a_finished_row_is_exactly_its_laid_out_height`.
  Headless: `expand_all_button_opens_every_row` and `collapse_all_button_closes_them` (after
  `run_until_parked`, or with the clock past `DURATION_MS`); `closing_fold_drops_its_rows` (after the clock passes
  `DURATION_MS`, the children are gone from the rows and every row is `ROW_H` tall). `row_factors` and
  `heading_depths` are ported on `usize`.
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement, porting `E/fold_anim.rs` whole and the render glue from `E/sidebar.rs`
  (`toggle_fold` 158, `set_folds` 183-204, `visible_rows` 207-220, `render` 800-850, `outline_row` 1205-1220,
  `disclosure` 1223-1246, the non-drag part of `row_el` 1351-1470, `text_button` 772, `nav_button` 785):
  - `ROW_H = 24`; indent `2 + 12 * depth` px; `pr_3`, `py(3)`, `gap(4)`.
  - Chevron: `IconName::ChevronRight` at 11 px in a 14 × 18 box, rotated `value * FRAC_PI_2`; muted, fg on hover;
    a 14 px spacer for a row without children. Mouse-down on it stops propagation.
  - Top folder: uppercase, medium weight, 10.5 px, `mt_2`, in `accent`. Inner folder: 12 px, muted. File: 12.5 px,
    `fg` when it is the active tab's file, else muted, with a 2 × 14 px accent bar at the left. Heading: 11 px,
    muted; its TODO keyword as a small chip in the palette's todo/done colours.
  - Hover background `border` at 0.5 opacity; selected `border` at 0.35.
  - A row with factor f < 1 is `h(row_px(ROW_H, f))`, `overflow_hidden`, `opacity(f)`; its `ListState` item is
    remeasured each frame while it runs (`remeasure_items`); `window.request_animation_frame()` only while
    `running`. More than `SNAP_ROWS` changed rows snap with no motion (the work bound).
  - While a fold runs, the rows are `rows(..)` over the folds with closing-in-progress keys still open (ezwrite's
    `visible_rows`). The sidebar keeps the set of keys that were animating; on the first render where a tween that
    was running is done, it rebuilds the rows once (by splice) and remeasures the rows that were animating, then
    forgets them.
  - A header row with "Expand all" and "Collapse all" text buttons (UI font, 11 px, muted, fg on hover).
  - Empty state: "Indexing…" while the index loads, in italic 13 px muted ("Nothing matches" is 10d).
  - Fonts: `fonts::TEXT` where ezwrite uses Noto Sans or Noto Serif. Colours: ezwrite `ink` → `fg`, `dim` /
    `faint` → `muted`, `hair` → `border`, `accent` → `accent`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Commit `feat(app): sidebar look and fold motion`.

### Task 10d: sidebar filter box and TODO chips with counts

**Files:**
- Create: `crates/en-app/src/filter.rs` (pure), `crates/en-app/src/status_ring.rs`, `crates/en-app/tests/filter.rs`
- Modify: `crates/en-app/src/sidebar_rows.rs`, the sidebar render

**Interfaces:**
- Consumes: 10b's `rows`; `HeadingEntry.todo`; `org_core::Defaults` TODO words.
- Produces:
  ```rust
  pub struct Filter { pub text: String, pub chips: BTreeSet<String> }   // chips: TODO keywords that are on
  impl Filter { pub fn is_active(&self) -> bool; }
  pub struct Chip { pub keyword: String, pub count: usize, pub done: bool }
  pub fn chips(index: &Index, defaults: &org_core::Defaults) -> Vec<Chip>;
  ```
  - `chips`: one per TODO keyword used by any heading in the index, in the order of `Defaults` (not-done words, then
    done words), then any other keyword seen, by name. `count` = headings with that keyword. `done` is true when
    the keyword is a done word of `Defaults`; keywords not in `Defaults` have `done: false` (the index keeps no
    per-file TODO sequences). Chips are computed when the index loads or refreshes, not per render.
  - 10d adds `filter: &Filter` to `rows` and updates its callers.
  - Matching (ezwrite's rules, `E/sidebar_rows.rs:199-257`): text is case-blind and matches a file's title, file
    name or folder path, or a heading title. With chips on, only headings whose keyword is on match (several chips
    are a union), and text then applies to those headings. A file shows if it or any of its headings matches;
    while filtering, only matching headings show, with their ancestor headings. A folder with no surviving
    children is dropped; folders, files and headings on the way to a match are shown open whatever `Open` says.
    With a chip on, files and folders match only through their headings (a name or path match alone does not show
    a file). A file shown only because its title, name or path matches shows no heading rows and is closed.
  - Empty state while filtering: "Nothing matches", italic 13 px muted.
  - The filter is not saved; chips are not saved.
- Render: under the header, the `Input` (placeholder "Filter", rebuilt on `InputEvent::Change`), then a wrapping
  row of chips: rounded-full, `border_1` (`accent` when on, else `border`), background `accent` at 0.12 when on,
  `px(6)`, `py(1)`, `gap(4)`, 10 px; a ring (`status_ring`, 9 px) in the todo or done colour, the keyword, the
  count. Clicking a chip toggles it. `escape` in the filter box clears text and chips: gpui-base's `InputState`
  binds `escape` in its own context, so use `clean_on_escape()` for the text and clear the chips from a
  Workspace-level action (or prove that the key propagates).

- [ ] **Step 1: Write the failing tests** (`tests/filter.rs`, pure; ezwrite's `E/filter.rs:77-210` and
  `E/sidebar_rows.rs:586-657, 836` are the model):
  - `chips_follow_defaults_order_with_counts`: headings `TODO` × 3, `DONE` × 1, `WAIT` × 2 with defaults
    `TODO | DONE` → `[TODO 3, DONE 1 (done), WAIT 2]`.
  - `text_matches_title_and_forces_ancestors_open`; `heading_match_shows_its_file_and_ancestor_headings`;
    `filter_is_case_blind_and_no_match_is_empty`; `chips_are_a_union`; `chips_and_text_both_apply`;
    `is_active_is_text_or_chips`; `empty_folders_drop_out`; `chip_on_ignores_name_matches`.
  - Headless `escape_clears_filter_and_chips`.
  - The ring geometry tests of `E/status_ring.rs:153-220` that apply (fill fraction from the chip's done flag:
    full for done, empty ring otherwise).
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement, porting `E/filter.rs` (1-69), `E/status_ring.rs` (geometry 1-65, `ring()` canvas
  80-142) and the chip row (`E/sidebar.rs:853-888`); ezwrite's board statuses become TODO keywords, and there is
  no "No status" chip. Add a release-only `#[ignore]` budget test `filter_rows_budget`: an index of 1,500 files ×
  20 headings (built in memory), `rows` with a 3-letter text filter takes ≤ 20 ms (median of 10); `tools/gate.sh
  --full` runs it.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Commit `feat(app): sidebar filter and TODO chips`.

### Task 10e: back/forward and counts

**Files:**
- Create: `crates/en-app/src/nav.rs` (pure), `crates/en-app/tests/nav.rs`
- Modify: `crates/org-index/src/entry.rs`, `src/cache.rs` (`VERSION = 2`), `crates/en-app/src/sidebar_rows.rs`,
  the sidebar render, `src/settings.rs`, `crates/en-ext/src/lib.rs` (two bindings), `crates/en-app` actions

**Interfaces:**
- Produces:
  ```rust
  // nav.rs, after C/nav.rs with Place = a file and an optional heading offset
  pub struct Place { pub rel: PathBuf, pub offset: Option<usize> }
  pub struct History { /* entries, at */ }
  impl History { pub fn visit(&mut self, p: Place); pub fn can_go_back(&self) -> bool; pub fn can_go_forward(&self) -> bool;
                 pub fn back(&mut self) -> Option<&Place>; pub fn forward(&mut self) -> Option<&Place>; }  // cap 50
  // sidebar_rows.rs
  pub enum Counts { Off, Headings, Words }
  // org-index entry.rs
  pub struct FileEntry { /* …, */ pub words: usize }   // whitespace-separated words of the whole file
  ```
  - A visit is recorded only when a file opens into a new tab and when a sidebar heading row is clicked; not on
    caret moves, not on a tab switch, and never by back/forward themselves. Visiting the current place again
    records nothing. Going back and forward re-opens the file (its tab) and jumps to the offset, through 10b's
    pending jump when the file is still opening.
  - 10e adds `counts: Counts` to `rows` and updates its callers.
  - `app::back` / `app::forward`, bound to `alt-left` / `alt-right` in `Workspace`, and the ‹ › nav buttons in the
    sidebar header (opacity 0.35 when disabled).
  - Counts: a text button in the header cycles "Counts: off" → "Counts: headings" → "Counts: words" (setting
    `sidebar_counts`, saved). A file's count is its heading count or `words`; a folder's is the sum over its
    subtree; a heading row shows none. Drawn right-aligned, UI font, 10 px, muted.
- [ ] **Step 1: Write the failing tests:** port `C/nav.rs`'s tests (127-218) for `History`; `words_counted`
  (`"one two\nthree\n"` → 3) and `old_cache_version_is_rebuilt` in org-index; `counts_sum_into_folders` (pure, on
  `rows`); headless `back_and_forward_reopen_places`. In `org-index/tests/cache.rs`,
  `corrupt_or_old_cache_rebuilds` changes its literal to `"version":2` so it still tests the bad-files path;
  `old_cache_version_is_rebuilt` covers version 1.
- [ ] **Step 2:** Run `cargo test --workspace`. Expected: FAIL.
- [ ] **Step 3:** Implement. `words` is one more pass (`split_whitespace().count()`) per parsed file; plan 1's index
  budgets still apply under `tools/gate.sh --full`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Commit `feat(app): back/forward and sidebar counts`.

### Task 10f: rendered headings in org-view (display options)

**Files:**
- Modify: `crates/org-view/src/display.rs`
- Test: `crates/org-view/tests/display.rs`, `crates/org-view/tests/perf.rs`

**Interfaces:**
- Produces:
  ```rust
  pub struct DisplayOptions { pub hide_stars: bool, pub show_markup: bool }
  impl Styler { pub fn with_options(o: DisplayOptions) -> Styler; pub fn set_options(&mut self, o: DisplayOptions); } // set_options clears the cache
  // Styler::new() keeps today's behaviour: { hide_stars: false, show_markup: false }
  ```
  - **Rendered** (`{ hide_stars: true, show_markup: false }`, the app's default from 10g): on a heading line the
    stars and the one space after them are a hidden raw range (not pushed into `segs`, like a link's brackets),
    unless the point is on that line; then they show in the `Stars` face. The hidden range is clamped to the line
    end `le`.
  - **The cache (B1):** while `hide_stars` is on, a heading line's cache entry also keys on whether the point is on
    the line, `ls <= p <= le` (the caret's own test, so a point at the line end counts). Add the range `ls..le + 1`
    to the entry's reveal ranges/mask (or an explicit `on_line: bool`). The editor never calls `invalidate_lines`
    on caret moves, so this is what makes the stars appear.
  - **Show markup** (`{ hide_stars: false, show_markup: true }`): nothing is concealed. Stars, link brackets and
    targets, emphasis markers and tag colons (the raw `:x:y:`) all show. The fold ellipsis `" …"` and the folded
    drawer chip `PROPERTIES (n)` stay synthetic.
  - The raw bytes never change; `raw_of` / `display_of` stay exact over hidden stars (the caret, plan 3's copy and
    the click mapping rely on it).
- [ ] **Step 1: Write the failing tests** (`tests/display.rs`):
  - `rendered_heading_hides_stars`, on **one** `Styler` with no `invalidate_lines`, on `"** A1 :x:\n"`: point
    elsewhere → text starts `"A1"`, `raw_of(0) == 3`, `display_of(0) == 0`, `display_of(3) == 0`; point on the line
    → text starts `"** A1"`, first span `Stars`; point at the line end → stars show; point elsewhere again → hidden.
  - `show_markup_conceals_nothing`: `"see [[https://x.org][X]] and *b*\n"` with `show_markup`: the display text
    equals the raw line; with `Styler::new()` and the point elsewhere it is `"see X and b"`.
  - `round_trip_maps` also runs with `{ hide_stars: true, .. }` and with `{ show_markup: true, .. }`.
  - Every existing test still passes on `Styler::new()`.
  - `tests/perf.rs`: Task 5's budgets also run with the rendered options.
- [ ] **Step 2:** Run `cargo test -p org-view`. Expected: FAIL.
- [ ] **Step 3:** Implement. Then run `cargo test --release -p org-view -- --ignored`: a missed budget is a board
  wait, not a looser budget.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Commit `feat(view): rendered headings and display options`.

### Task 10g: scaled heading rows and "Show markup" in the app

**Files:**
- Modify: `crates/en-editor/src/{theme.rs, row.rs, editor.rs}`, `crates/en-app/src/{settings.rs, theme.rs,
  workspace.rs}`, `crates/en-ext/src/lib.rs` (one binding), `crates/en-app` actions
- Test: `crates/en-editor/tests/style.rs`, `crates/en-app/tests/workspace.rs`; the `EditorTheme` struct literals
  in `crates/en-editor/tests/{render, keys, style}.rs` gain the new field (helper edits only, no assertion changes)

**Interfaces:**
- Consumes: 10f's `DisplayOptions`, `Styler::with_options`, `set_options`.
- Produces:
  ```rust
  impl EditorTheme { pub fn heading(&self, level: usize) -> (f32 /* size multiple */, Hsla, FontWeight); }
  impl OrgEditor { pub fn set_display(&mut self, o: DisplayOptions, cx: &mut Context<Self>); } // restyles and remeasures every row
  ```
  - Setting `show_markup` (default `false`). `false` → `{ hide_stars: true, show_markup: false }`; `true` →
    `{ hide_stars: false, show_markup: true }`.
  - Rendered: a heading row is shaped at `size × multiple` and measured with `line_height × multiple`: level 1 →
    1.6, 2 → 1.35, 3 → 1.2, 4 → 1.1, 5 and deeper → 1.0. Weight bold for levels 1-3, semibold after. A `heading`
    colour per level from the palette (four for light, four for dark; levels past 4 reuse level 4);
    `en-app/src/theme.rs` `faces_of` takes the colour from `Face::Heading(level)`.
  - Chips (B2): TODO, priority and tag chips keep their faces and colours. They are shaped with the rest of the row
    at `size × multiple` (gpui shapes a line at one size). The chip quads, the caret and the press mapping use the
    row's `line_height × multiple`.
  - Show markup: heading rows are body size (multiple 1.0) but keep their colour and weight.
  - Every editor the workspace creates gets the current options before its first frame (pass them to
    `OrgEditor::new`, or call `set_display` before it draws), so new tabs never open with stars shown.
  - `app::toggle_markup`, bound to `ctrl-c m` in `Workspace`, flips the setting, saves it, and calls `set_display`
    on every open editor.
  - Accepted, not a bug: `up`/`down` onto a rendered heading keeps the goal column against the row as styled
    without the point, so once the caret lands and the stars show, the caret sits `level + 1` columns further right
    on screen. `page_rows` divides by the body line height, so a page moves slightly fewer screens past tall
    headings. Neither needs a change.
- [ ] **Step 1: Write the failing tests:**
  - en-editor `heading_rows_scale_by_level` (headless, `D` with SHOW ALL, rendered): the `* A` row is 1.6 × and
    the `** A1` row 1.35 × the `a body` row's height (from `DrawnRow.origin.y` deltas); after `set_display` with
    `show_markup` all three are equal.
  - en-app `toggle_markup_flips_and_saves`: `ctrl-c m` flips `show_markup`; the saved settings file has the new
    value; a tab opened afterwards uses the new options.
- [ ] **Step 2:** Run `cargo test --workspace`. Expected: FAIL.
- [ ] **Step 3:** Implement. Task 12's perf proxy runs with the app default (rendered); a miss is a board wait.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Commit `feat: scaled heading rows and Show markup`.

## Task 13 checklist, added lines

- the sidebar: headings nested under a file, folding with motion, Expand all / Collapse all;
- the filter box and TODO chips with counts; back/forward (`alt-left` / `alt-right`); counts off / headings / words;
- headings rendered by level with the stars hidden, the stars never shown in rendered mode, whatever the point is (issue #39 supersedes the reveal rule above); `ctrl-c m`
  toggles "Show markup";
- en dash, em dash, curly quotes and narrow no-break space draw correctly in the sidebar and the editor
  (two corpus notes that use them) (Task 9c).
