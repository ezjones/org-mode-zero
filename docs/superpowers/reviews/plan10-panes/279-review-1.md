# Review 1: #279, drag a heading between panes to refile it (plan 10, Task 8)

Diff `d120084..def45f1` on `loop/plan10-panes`. Read against the plan's Global Constraints, Review Focus 8, Task 8,
Ledgered minor 11 (coordinator ruling: a same-buffer move is refused if it reaches outside the narrowing of any view of
the buffer), both #279 comments, and CLAUDE.md.

The bar: a finding blocks only if it breaks behaviour or tests, or the safety boundary. The boundary here is: no user
text lost or duplicated, user files written only through plan 5's engine, stale or self drops change nothing, and no
gpui double-lease panic. Everything else is a minor.

Run: `cargo nextest run -p en-app --profile task -E 'test(pane_drag) | test(sidebar_drag)'`. 15 passed, including
all 5 Task 8 tests.

## Verdict: APPROVE

Nothing breaks the boundary.

- **One write path.** A drop reaches disk only through `move_heading` (pane_drag.rs `pane_drop`), so it uses plan 5's
  target-first protocol and its preflights. `drag_between_two_files_refiles` pins the write order.
- **Stale drops change nothing.** The source ref is taken at drag start with `Basis::Buffer(version)`. The start is
  also dropped if the view's version is not the bullet payload's (workspace.rs `HeadingDragStart` arm).
- **Self drops change nothing.** A drop on the carried heading's own subtree gets no destination (`resolve`, own
  subtree via `heading_matching`).
- **No double lease.** Each editor only emits, and gpui delivers emits after the editor's update ends. So
  `pane_marks` (which updates every view) and `move_in_buffer` run only from the workspace's subscription or root
  listeners, never inside an editor lease. `move_in_buffer` now plans with `ed.read`, runs `outside_narrowing`
  outside any update, then makes one `ed.update`. That is the lease rule from #279 comment 1.
- **Event arms in the right place.** The `HeadingDragStart`, `HeadingHover` and `HeadingDrop` arms are in
  `watch_view`, and `sync_active`'s subscription returns early for them (#279 comment 2).

## Findings

### 1. (a) `outside_narrowing` is a bare range test. Minor.

Confirmed. `Workspace::outside_narrowing` (outline_move.rs:261) refuses only when `s.from < r.start || s.to > r.end`.
The view's own rule, `splice_inside_narrowing` (en-editor outline.rs:61-74), also refuses a zero-width insert at
`r.end` that starts with `stars <= root_level`. `outside_narrowing` drops that star check.

The drag reaches the gap directly:
1. View A is narrowed to `* R` (with child `** C`). View B shows the same file wide and is focused. The bullet's
   `on_mouse_down` stops propagation (editor.rs:1879), so a press on A's bullet leaves focus in B.
2. Drag `** C` onto the bottom quarter of R's row. That is `After(R)`, a zero-width insert at `R.subtree_end`, which
   is A's `r.end`.
3. `outside_narrowing` passes it.
4. `move_heading` applies the move in `find_tab_editor`, which is `panel_for`, the focused view: B, not narrowed. So
   no star check runs.
5. C leaves A's narrowing. If A had been the focused view, the same drop would be refused.

So the coordinator's any-view ruling holds only for removals and for inserts strictly outside the range.

Why this is minor:
- No text is lost or duplicated. A's narrowing follows its root (`root_after`, fold.rs:513) and simply no longer
  shows C.
- #279 only tightens. Before it, no view other than the applying one was checked at all.
- The helper predates #279. Capture (`capture_file.rs:576`), agenda (`agenda_actions.rs:290`) and the cross-file
  arrival (`outline_move.rs:935`) share the same gap. The Global Constraint asks for "today's single-view rule, kept
  for each view", which none of them fully applies.

Cheap fix: make `splice_inside_narrowing` `pub` and have `outside_narrowing` ask
`!e.splice_inside_narrowing(s, cx)` for each view. One pin: in the existing
`drag_within_same_buffer_two_views_moves_once`, drop `After` the other view's narrow root.

### 2. (b) IME: an edit landing in a composing view. Minor, pre-existing, now easy to reach.

Reachable, and through the origin path, not the follow path.
1. A composes in `x.org`. A drag from any pane's bullet does not move focus (finding 1, step 1), so A stays focused
   and the platform IME keeps composing.
2. A drop that touches `x.org` goes either through `move_in_buffer` or through a cross-file side that applies in
   `find_tab_editor`, which is A.
3. `apply_carrying` sets `marked = None` for any `kind != Compose` (editor.rs:781-783) without telling the platform.
4. The IME's next `setMarkedText` arrives with no replacement range. `compose(None, ...)` then inserts at the point
   (ime.rs, `self.marked.clone().unwrap_or(point..point)`).
5. Result: the old preedit stays as plain text and the whole preedit is typed again after it. A view of the same
   buffer that only follows takes the same path at editor.rs:895.

Why minor rather than blocking:
- It is not new code. Plan 5's sidebar drop goes through the identical `move_heading`, `move_in_buffer`,
  `apply_moved` path.
- The duplicated characters are uncommitted IME input. They appear at the caret while the user types, nothing
  committed is lost or altered, and one undo removes them.
- The move itself is correct.
- I cannot prove headlessly whether a platform IME commits the composition on a mouse press first. If it does, the
  case does not occur.

Cheap guard (recommended as a follow-up or in a fix round, not required): refuse a pane drop, or the drag start,
while the source or target buffer `composing()`, as autosave already pauses. The real fix, telling the platform or
keeping the marked range mapped, belongs to en-editor's composition handling. File it as a follow-up to the #272
minor 3.

### 3. (c) Drag lifecycle. No blocker. Each case checked:

- **Drop vs. the root `on_mouse_up`.** gpui's drop listener (div.rs ~2966) takes `active_drag`, runs the listener
  and calls `stop_propagation`. Bubble listeners run child-first (window.rs ~6217, `.rev()`), so the root's
  `pane_drag_cancel` never runs on a taken drop. The row's own `cx.stop_propagation()` is redundant but harmless.
  The emit is deferred, so `pane_drop` reads `pane_drag` before anything cancels it.
- **Release over nothing** (body row, gap, sidebar, tab bar, Settings or Agenda panel). Only heading rows register
  `on_drop::<HeadingDrag>`, so the release reaches the root and `pane_drag_cancel` clears state and marks.
  `pane_dest` also needs `panel.editor()?` and `e.path(cx)?`, so a non-editor or pathless panel is never a
  destination.
- **Release outside the window, or a mouse-up stopped by a descendant.** Windows has `SetCapture`, but the root's
  `on_mouse_up` requires `hitbox.is_hovered`, so it does not fire. gpui still clears `active_drag`. `pane_drag` and
  its mark linger until the next in-window release, Escape (which it swallows once) or the next drag start.
  Harmless: a later `HeadingDrop` needs a new `HeadingDrag`, and its `HeadingDragStart` arm cancels the old state
  first. See minor 5.
- **Escape.** `capture_key_down` at the root runs before the editor and `leave_zen`. `pane_drag_escape` cancels,
  calls `stop_active_drag`, and stops propagation. gpui had already dropped the bullet's pending click when the drag
  began, so no narrowing follows.
- **A tab or buffer closed mid-drag.** `move_heading` then takes a closed path, and `preflight_disk` (outline_move.rs
  ~538) refuses a `Basis::Buffer` with STALE.
- **A reload mid-drag.** `Buffer::swap` bumps `version`, so the move is STALE.
- **Close and reopen mid-drag.** A fresh `Buffer` starts at version 0 and `Basis::Buffer` is version-only, so a drag
  begun on an unedited buffer would match a reopened one. This only happens after a keyboard close and open while
  the mouse button is held. `heading_matching` (org-core outline.rs:90) needs the exact `line_start` and the same
  outline path, so the worst case is the same-named heading at the same offset, moved through plan 5's checks. This
  is plan 5's `HeadingRef` design and is not introduced here. It does sit oddly with the Global Constraint "a
  closed-and-reopened file never passes as the same", which `BufSide`/`buffer_live` enforce only for cross-file
  sides. See minor 6.
- **Rows changed between paint and drop.** `heading_on` uses `rows().get(row)?`, so there is no panic, and
  `mark_for`'s `row + 1..` slice is in bounds. After a fold or reload in the target, the workspace hover still names
  the row. A release without moving the pointer then resolves against the rows as they are now, with a fresh
  target basis. A source change is still STALE. See minor 7.
- **Lossy, locked or paused files.**
  - Same-file: lossy is refused at outline_move.rs:455 and read-only in the plan step. Only the buffer changes,
    with no write, as plan 5's same-buffer moves already do.
  - Cross-file: `buffer_pre` (~716-747) refuses pause, saving, lossy, read-only and stale basis. `buffer_checked`
    then refuses a changed disk or an Emacs lock, and `preflight_disk` covers closed sides.

## Minors (ledger)

1. Finding 1: make `outside_narrowing` apply each view's `splice_inside_narrowing` (shared with capture, agenda and
   arrival).
2. Finding 2: guard pane drops while either buffer is composing; follow-up for platform unmark (#272 minor 3).
3. Hover is not cleared when the pointer leaves heading rows (body rows, other panels). The last mark stays drawn
   while a release there does nothing (the root cancels). Cosmetic. Emit a "no target" hover from body rows, or
   clear on a hover-less move.
4. `on_drag_move` tests `e.bounds.contains`. gpui hitbox bounds are not clipped by the content mask
   (`insert_hitbox`), so a partly scrolled-out row overflowing its pane (a strip under the next pane's tab bar) can
   also emit hover. The drop still needs the real, hovered row, so the worst case is a release that does nothing.
   Cosmetic.
5. The root cancel relies on `on_mouse_up` with `is_hovered`. Release outside the window, or over a descendant that
   stops mouse-up, leaves `pane_drag` and its mark until the next release or Escape (one Escape swallowed). The same
   holds for the sidebar drag. `on_mouse_up_out`, or clearing when `!cx.has_active_drag()`, would close it.
6. `HeadingDrag.buffer` is carried but unused. Checking the source's `Entity<Buffer>` at drop would also close the
   reopen-at-version-0 window in item 3 of finding 3.
7. The workspace hover survives a rows change that clears the editor's `drop_mark`. A release without moving the
   pointer then drops on whatever heading now sits on that row, with no mark shown. The source basis still guards
   against a stale source.
8. Tests: the `HeadingDragStart` event arm (its version filter) and `HeadingHover` via an emitted event are not
   exercised; the tests call the handlers, as the plan asks. Both are acceptable under "Few tests".
9. `refile_ui.rs` now also applies `outside_narrowing` to same-file refiles. That is consistent with the ruling,
   slightly outside Task 8's file list, and has no test. It inherits finding 1's gap.
10. `impl Eq for EditorEvent` with an `f32` field holds only because `frac` is computed after a non-zero-height
    check. That holds today; keep it if the emit site moves.
