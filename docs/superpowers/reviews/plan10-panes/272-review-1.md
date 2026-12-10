# Review: #272, Plan 10 Task 3b (reload, re-parse, moves, arrivals, folds, narrowing, composition across views)

Range `79a6847..e84cff1` (5 commits), branch `loop/plan10-panes`. Reviewer: Opus, one pass.
Bar: blocking = breaks behaviour, tests, or the safety boundary (user text lost or wrongly written; save, dirty,
expected-hash or undo state). Everything else is a ledgered minor.

## Verdict: APPROVE

No blocking findings. Seven minors below.

## What was checked

1. **Reload** (`reload_document`, `reload_tab`). `reload_tab` still sets `expect = Expect::File(l.disk)`, clears
   the pause, sets `lossy`, the lossy bar and `refresh_after_save` after the editor call, exactly as before; only
   the carry code moved into the editor. `Buffer::swap(doc, true)` clears the one history and sets saved id 0, so
   every view reads clean and `can_undo/can_redo` false. Each view carries its own folds (`carry_folds` from its
   own `View`), point (`carry_point`) and narrowing (outline path, then `line_start`), and the reload drops
   `marked`, `mark`, `quiet_mark`, `pending_scroll`, the find and its marks, `goal`, `owner`, `hovered`,
   `drag_anchor`, `last_todo`, `last_move`, effects; styler cleared, list reset. `ask_at` is not reset, but both
   its readers (`apply_date`, `apply_table_size`) refuse on a version mismatch, and `swap` bumps the version.
   `ctx_cache` is version-keyed. No stale offset is left that can reach a write.
2. **`each_other_view`.** Skips the caller by entity id; uses the unpruned `views()` so a view still inside
   `cx.new` is neither pruned nor updated (`.ok()` on its failed upgrade; `.ok()` absorbs only a dropped or
   unbuilt view, a second lease of a live one still panics in gpui); the closures (`carry_replaced`,
   `update_lit`, `set_folds_quietly`, `notify`) never reach another view, so there is no re-entrancy. en-app
   callers: `workspace.rs:910` (loop over panels, top level), `:2512-2513` (inside `cx.new`, caller registered
   and skipped), `:2156`, `capture_file.rs:219` (own buffer), `file_bar.rs:177` (inside `cx.new`),
   `saving.rs:493`, `outline_move.rs:929` (only `tgt.ed` leased). None runs while a second view of the same
   buffer is leased, and en-app makes one view per buffer today, so there is no panic path. From Task 4a on this is
   a live constraint: no code may call these (or `apply`) on one view from inside another view of the same buffer's
   update.
3. **fold.rs narrowing.** Probed with a temporary two-view test (BOM + CRLF file, B narrowed to `* B`, A editing;
   reverted): priority cookie, `M-→`/`M-←` on the root, `M-S-→`, three undos, redo, `RET` at the root's bol and
   `DEL` back all keep B narrowed to `B` with rows equal to a fresh narrowed build; `DEL` joining the root to the
   line above widens (correct). A second probe ran `org_core::set_todo` (TODO, DONE, none) on the root through
   `apply` in A, then tag edits (` :work:` typed at the headline's end; the headline replaced from `line_start`
   without its newline by `** B :home:`; then with its CRLF by `* B :x:\r\n`): B stayed narrowed to `B` with fresh
   rows each time. (The keyed `C-c C-t` in the first probe reached no handler in this harness, so TODO is covered by
   the second probe, not by a key.) Moving the root's parent up keeps a narrowing on `B1` (via `Change.moved`). The
   partial path now clips to `acc_lines`, and `lo` clamps to the root's headline line. `map_offset` pushes an
   offset past an insert at it, so `C-RET`/`M-RET` at the root's bol keeps the root. Undo/redo of a move widens a
   follower (minor 1).
4. **`moved_point`.** `move_to` always yields `[removal, insert]`; a point in the removal goes to the insert start
   plus `place_at`'s leading newline (CRLF-aware trim) plus its offset; outside the removal it uses `map_offset`
   (stays with its text); `clamp` makes any result a legal caret (char boundary, BOM, CR/LF, `> len`). The
   follower reads `head_folds(mv.from)` before `apply_edit` and writes them at `mv.to`, as the origin does.
   Level-changing moves place the point a few bytes off (minor 2).
5. **`carry_replaced` keeping a find** on a re-parse: `matches`, `start`, `saved.point` are offsets of the same
   text; `saved.view` is rebuilt over the new document with its own folds and narrowing (test
   `new_defaults_keep_an_open_find`). Follower composition: `follow` clears `marked`, so no stale range is used
   by `compose`, `marked_text_range` or `replace_text_in_range`; the platform is not told (minor 3).
6. **`Buffer::composing`** has no non-test caller; `saving.rs:110` still reads one editor's `composing()`
   (minor 5). No existing hazard.

## Minors (ledger)

1. **Undo/redo of a move widens a narrowed follower and drops its point.** `Change.moved` is empty for
   `Undo`/`Redo`, so in a follower narrowed to (or inside) the moved subtree the root headline is "removed",
   `root_after` widens, and the point maps to the removal start. Probe: B narrowed to `** B1` with its point in
   B1's body; A `M-↑` on `* B` (B keeps `B1`, point follows), A `C-/`: B widened, point 0. No text or undo state is
   affected, folds of the moved headings are not carried either (the origin's undo carries none, by the plan).
   Safer than before (the index-based rule kept a narrowing on whichever heading took the index). If wanted:
   record `moved` on the undo entry and invert it for undo/redo.
2. **`moved_point` assumes the inserted subtree has the removed bytes.** A move that re-levels (refile, `Dest::Into`)
   adds or removes stars on every heading of the subtree, so a follower's point in the subtree lands off by the
   cumulative star delta (probe: point at `tail` in `** B`'s body after a demoting move lands one byte early, on
   ` tail`). Always legal after `clamp`; can land on the neighbouring line at a line edge. The follower's `mark`
   and `quiet_mark` use `map_view_point`, so for a move they land at the removal start, not with the text.
3. **A follower's composition ends without telling the platform IME.** `follow` sets `marked = None` (as planned,
   "commits as typed"), but the platform still holds its preedit; if it continues (`replace_and_mark_text_in_range`
   with `None`), `compose` inserts the whole new preedit at B's point after the kept text (e.g. `に` then `に日本`).
   Needs an edit to land in another view while B is focused and composing (an async arrival or a reload), and is the
   same behaviour a single view already had when a non-`Compose` edit ended its composition. Not reachable from
   keys today; note for Task 4a/8.
4. **Reload with a find open leaves the find bar inert.** `carry_replaced(reload)` sets `find = None` without the
   workspace knowing; the `FindBar` stays open, `find_update`/`find_step` return empty, `close_find` restores
   nothing. Better than before (the old `replace_document` kept a find whose `start` was an offset of the old text).
5. **Autosave's composition check is still per editor** (`saving.rs:110`, `e.composing()`), and `Buffer::composing`
   panics if called while any view is leased (documented on the method). Harmless while en-app makes one view per
   buffer; Task 4a should switch the autosave check to `Buffer::composing` from a top-level context.
6. **`root_after`'s re-level exception is broad.** A splice starting at the root's headline and covering it whose
   insert starts with `*` keeps the narrowing on whatever heading now starts there. Only `move_to`'s in-place
   re-level produces that today (correct); a paste over a selection starting at the root's bol with text starting
   `*` would re-root the narrowing on the pasted heading.
7. **Pending paint effects survive a reload/follow.** `carry_replaced` and `follow` clear `fold_fx` and `reveal_fx`
   but not `list_fx`/`move_fx`; paint only, ids are ignored when stale (plan 8), so no behaviour change.

## Tests

The quick gate passed (1035 tests, per the brief; not re-run). Temporary probes were added to
`crates/en-editor/tests/it/views.rs`, run (`cargo nextest run -p en-editor --profile task probe_`, all passed with
the observations above) and reverted; the tree is clean apart from this file.
