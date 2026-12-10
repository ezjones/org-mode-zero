# Review: #271, Plan 10 Task 3a — two views of one buffer: followers, points, undo, budget

Range `4c666aa..d3aa53f` (`01d19ef` tests, `d3aa53f` code). Bar: blocking = breaks behaviour, tests, or the plan's
safety boundary (text lost or wrongly written, undo/save/dirty state). Everything else is a ledgered minor. Task 3b
items (reload, `set_defaults`, moved folds, composition, read-only, narrowed-follower row clipping) are not findings.

## Verdict: APPROVE

No blocking findings. The follow loop runs inside `apply`, and the buffer is not borrowed while views update.
Followers leave the shared undo group alone. Every follower field that holds an offset or a row is either mapped,
cleared or gated by the version. A single view behaves as it did before.

## What was checked

1. **Undo group / #268 minor.** `OrgEditor::step` (`undo.rs:259`) calls `close_group`, which closes the
   *buffer's* group, before it peeks and applies, so it holds whichever view undoes. The open flag that `apply`
   restores (`set_group_open(open)`) is set before the follow loop runs. `follow` calls neither `place` nor
   `close_group`. Its one outside call, `find_end(true)`, sets the mark and the marks list and echoes; it does not
   restore the view and does not close the group. Probe (below): with B's find open, typing `abc` in A leaves
   `undo_len == 1`. `record` merges only when the top entry has the same `origin`, so typing in B never extends
   A's group.
2. **Borrows and re-entrancy.** `live_views()` returns a copy, and the `buffer.update` ends before the loop.
   `follow` only reads the buffer. The origin is skipped by entity id. Events (`ViewChanged`,
   `BufferEvent::Edited`, `Edited`) are deferred effects. Every 3a path calls `apply` from the top of an update,
   so no follower can be leased when the loop runs.
3. **Stale follower state.** Point, `mark` and `quiet_mark` go through `map_view_point`, then `clamp` (BOM,
   CR/LF, char boundary, visible point). `find_end(true)` runs first, so the start mark it saves is mapped as well.
   These are cleared: `goal`, `hovered`, `drag_anchor`, `marked`, `marks`, `last_todo`, `last_move`,
   `recenter_step`, `fold_fx`, `reveal_fx`. `reveal_version` is set to the new version. These are safe because
   they are version-gated: the kill chain and yank (`Chain.version`, `Yanked.version`), `ctx_cache`, `ask_at`
   (`apply_date` and `apply_table_size` refuse through `stale()`), `move_fx` (`PendingMove.version`) and
   `list_fx` (kept only while `p.version == version`). `pending_scroll`'s row is shifted by the rows change.
   After a full re-parse the list is reset and `scroll_to(top)`; gpui clamps `item_ix`. `fx_rows` and `drawn`
   are refreshed on the next paint (paint only). `owner` is stale (minor 2).
4. **`heads_changed`.** The expression is the negation of `View::apply_edit`'s own `same_levels`. It runs on the
   same origin `levels` and the same new-doc slice, and runs first, so it can go out of bounds only where
   `apply_edit` already would: when the view is out of sync with the buffer (minor 3). `r.full` short-circuits.
   For title and body typing the value is false, which matches Task 9's "count or level".
5. **Per-keystroke work.** Each follower does `apply_edit` (section re-row on the partial path), `styler.apply_edit`,
   `list.splice`, three `map_view_point`s, two `row_of_point`s, `update_lit` and two remeasures. None of it
   re-parses or re-classifies. With one view the additions are `live_views` (retain + clone of one weak), the
   `heads_changed` compare over the replaced headlines, and one event. The release median was 0.8 ms (from the
   brief; not re-run).
6. **Tests.** The plan's four tests and the budget are present. `typing_in_one_view_shows_in_the_other` asserts
   that the section (4 rows) is replaced, not "one row" as the plan's test text says. The origin re-rows the same
   section, and that unit is what the Global Constraint names, so this is fine.

**Probes** (temporary tests in `views.rs`, since reverted; nothing is left in the tree):
- A find open in B while A types: one undo entry, B's marks cleared.
- A full re-parse (a `#+TITLE` edit), then a heading added inside B's folded subtree: after each, B's rows equal
  a fresh `View::new` with B's remembered folds.
- Delete everything from A with B's point at the end, then insert in B and undo three times across B and A:
  texts agree, nothing panics.
- B narrowed while A types above it and inserts a heading at 0, then B types and undoes twice: no panic (row
  clipping is 3b).

## Findings

### Pre-existing (not from this task; recommend its own issue)

1. **Typing into an empty buffer panics.** `point_line` (`editor.rs:1001-1003`, unchanged in substance since
   before plan 10) indexes `lines.lines[line_at(point)]`. In an empty document `lines.lines` is empty, so
   `replace_text_in_range` panics ("len is 0 but the index is 0"). Reproduced with a single view:
   `apply(splice(0, len, ""))`, then one character through the input handler. In the app this is "select all,
   delete, type", or typing into an empty file. The crash would lose unsaved edits in other tabs. The other
   `point_line` callers in `ime.rs`/`input.rs` share the bug. It does not come from 3a and does not block this branch.

### Minors (ledgered; none blocking)

2. **`owner` is not refreshed in `follow`.** After A inserts or deletes a heading above B's point, B's
   `owner` index is stale. B's next `place` can then miss or emit a wrong `PointMoved`. That is harmless now, but
   Task 9's outline pane follows `PointMoved`. Recompute `owner` silently in `follow`, or have Task 9 re-read the
   caret's heading on `heads_changed`.
3. **`new_view` and `restore_view_state` trust that a `ViewState` is current.** Neither checks the buffer
   version. A `ViewState` taken before an edit has stale `levels` and rows. The next follow (or `heads_changed`)
   can then index out of bounds or splice the list wrongly. The doc comment ("taken since its last edit") is the
   only guard. Before 4a exposes `new_view`, store the version in `ViewState` and rebuild with `carry_folds` when
   it differs, or at least `debug_assert`. Cheap hardening: compute `heads_changed` with `.get(..)` and count
   "missing" as changed. The same out-of-sync state arises from `set_defaults`/`replace_document` with a second
   view open; that is 3b's job.
4. **The `.ok()` comment overstates its cover.** `other.update(..).ok()` absorbs only a dropped view. A follower
   leased by an outer update (an `apply` reached from inside another view's update) would still panic in gpui.
   No 3a path does this, and the Global Constraint forbids it. Say so in the comment so 4a/4c callers know.
5. **`find_end(true)` on a follower.** It replaces any mark B already had with the find's start. It also echoes
   "Mark saved where search started" while the user is typing in A. The behaviour is as the plan specifies, but
   en-app should drop or redirect that message once two panes exist, and close the follower's find bar (its
   editor's `find` is now `None`; `find_update`/`find_step` handle that).
6. **`map_view_point` clones every splice, insert strings included.** It does this up to three times per
   follower per edit, so a large yank pays O(insert) extra per view. Filter by reference (or skip the matching
   index) instead of collecting owned `Splice`s.
7. **`view_count()` counts views that are closing but not yet dropped.** 4a's "last view of a dirty file" logic
   should count views in panes, not live weak handles.
