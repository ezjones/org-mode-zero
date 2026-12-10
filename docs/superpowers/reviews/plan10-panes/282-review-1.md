# Review 1: #282, the branch review of plan 10 (panes with Emacs keys)

Diff `git diff main...HEAD` on `loop/plan10-panes` (merge base; HEAD `d15da51`). Read against CLAUDE.md "Rules", the
plan's Global Constraints and Review Focus 1-8. Tasks 1-4c and 8 already had their own reviews (`268`..`275`, `279`), and
their minors are filed as #364-#373. This review does not redo them. It covers how the later tasks interact with the
shared buffer, saves, closing views, quit, conflicts and locks, narrowing, and capture, refile and drag. Those tasks
had no review of their own: 5 (window commands), 6 (`C-x 4`, open in the focused pane, resize), 7 (dim and cover
motion), 9 (outline pane) and 10 (live agenda pane).

The bar: a finding blocks only if it breaks behaviour or tests, or the one-door / hash-check / never-lost boundary.
Everything else is a minor.

I argued everything from the code. Nothing was built or run, because a `gate.sh --full` was running in this
worktree. The 22 tests that Tasks 5, 6, 7, 9 and 10 list are all there (`en-ext/tests/it/keys.rs`, `en-app/tests/it/{panes_cmds,
panes_other,pane_motion,outline_pane,agenda_pane}.rs`).

## Verdict: APPROVE

None of Tasks 5-10 adds a writer or a save path, or skips a check.

- **One door, one `FileState`.** Splits, `C-x 4`, `show_here` and `show_in_other_pane` make new views only with
  `new_view_panel` (panes.rs:402), from the source view's `Buffer` and `view_state`. Nothing is read from disk.
  A file with no view goes through `read_file`, which is guarded by `pending`. `opened` (workspace.rs:2529) reveals
  an existing tab instead of building a second buffer, so a race between `other_after` and a plain open still gives
  one buffer and one `FileState`. `focused_panel` falls back to the first live panel, so `show_in_other_pane`
  reaches its "no view" arm only when no view exists. The "show both" disk copy (file_bar.rs:189) has
  `path: None`, so `views_of`/`view_for`/`buffer_of` never take it for the file's view.
- **Closing panes never closes a file (Focus 2).** `merge_pane` (panes.rs:130) moves each tab. It calls
  `close_panel` (which asks nothing) only for a view whose path the receiving pane already shows, so that view is
  never the file's last. A view's fold state is remembered before it closes. The outline pane is closed, never
  merged. `C-x 0` and `C-x 1` never reach `close_checked`, so they never discard a buffer, and the dirty last view
  goes through the plan 4 path unchanged.
- **The live agenda saves nothing (Task 10).** `restart_live_for` only runs `refresh_from_buffer`, an index and
  corpus update on the background executor. `agenda_updates_while_typing` checks that `writes()` does not rise and
  that the disk bytes are unchanged. The timer holds the buffer weakly and rereads its path when it fires, and
  `live_ticks` is rekeyed on a file move (workspace.rs:2171).
- **No re-entrant lease.** `sync_panes` calls `set_pane_active` on every view, and `sync_outline` reads the followed
  view. Both run inside `Workspace` methods or subscription callbacks, never inside an editor update. Editors only
  emit, and gpui delivers emits after the update ends. The outline's `Buffer` subscription reads its view at flush
  time. An outline click is deferred (`window.defer`) before it calls `outline_jump`. `OutlinePane` holds its view
  as a `WeakEntity` (outline_pane.rs:15), so it never keeps a closed view alive in `Buffer::views`.
- **Wrong-pane safety.** `place`, `split_pane`, `delete_pane`, `other_pane_of` and `agenda_pane` all skip the
  outline's pane (`file_side_panel`, `file_panes`, commit 8a88c0f). The `place` fix keeps a file view from becoming
  a tab of the outline.
- **Outline staleness.** A reload or re-parse bumps `version` and clears `last_change` (buffer.rs:228-229), and every
  view emits `ViewChanged` (editor.rs:660, 663). So `heard` rebuilds after a swap. A row's heading index goes through
  `.get()` everywhere (title, `jump_to_heading`), so stale rows cannot panic.
- **Motion is paint only (Task 7).** Covers and scrim fades are timers whose durations come from `tokens.rs`. No
  layout, focus or text reads them. `motion = off` returns before any effect is made (pane_motion.rs:63). The scrim
  is a plain absolute div with no id and no listener, so it has no hitbox. `remeasure_all` skips an unlaid view
  (`pane_w == 0`), which is what makes `split_lays_out_once` hold.

## Review Focus and its tests

Every pinned test is present. No later task touched the reviewed safety test files: `git diff da23a04..HEAD`
changes no line of `panes_buffer`, `panes_disk`, `panes_edits`, `views`, `buffer` or `agenda_actions`, and
`pane_drag.rs` is unchanged since `def45f1`. The only later edits to older tests are in `tabs.rs` and
`settings_page.rs`. In `tabs.rs`, Task 6 replaced `split_moves_a_tab_to_its_own_group` with its `split_pane`
equivalent, as the plan allows, and kept the "Ctrl+Tab stays inside the focused group" assertion. In
`settings_page.rs`, the field count rose by one for `dim_inactive_panes`.

1. `save_from_either_view_writes_once` (panes_buffer); `conflict_pauses_both_views` (panes_disk).
2. `close_one_view_of_dirty_file_asks_nothing`, `quit_counts_each_dirty_file_once` (panes_buffer);
   `delete_window_moves_tabs_to_neighbour` (panes_cmds).
3. `typing_in_one_view_shows_in_the_other` (en-editor views); `capture_into_file_shown_twice` (panes_edits).
4. `undo_in_either_view_one_history` (en-editor views).
5. `follower_point_maps_and_clamps` (en-editor views).
6. `capture_into_file_shown_twice`, `refile_into_open_target_with_two_views`,
   `capture_refused_when_any_view_narrowed_outside` (panes_edits).
7. `two_views_typing_budget` (en-editor perf); `split_lays_out_once` (pane_motion); `outline_typing_body_no_rebuild`
   (outline_pane).
8. `drag_between_two_files_refiles`, `stale_drag_refused`, `drop_on_own_subtree_is_no_target` (pane_drag).

## Blocking findings

None.

## Minors

1. **A live agenda refresh can overwrite a save's index entry.** Where: saving.rs:327-332 (`restart_live_for`),
   saving.rs:366 (`refresh_from_buffer`), and the tie rule at saving.rs:419 (`v > version`).
   Scenario: an agenda pane is visible and autosave is on. You type and press `C-x C-s` within `LIVE_AGENDA_MS`. The
   save's `refresh_after_save` lands an entry with the real mtime. Then the live timer fires at the same buffer
   version, and its entry (mtime `(0,0)`, from `refresh_from_buffer`) lands later and wins the tie. Nothing on the
   save path cancels `live_ticks`.
   Effect: once the file's last view closes, its index basis is `Disk { mtime: (0,0) }`. That never matches the
   disk, so index-based operations on that closed file are refused as stale until it is indexed again: an agenda
   TODO (agenda_actions.rs:434), a sidebar drag, or a refile/capture target. Nothing is written or lost, only refused.
   Closing a file does not index it again. `closed_entry_landed` (outline_move.rs:1214) runs only after a door
   write to a file that is already closed. So the stale entry lasts until an external change is seen or the app
   restarts, when the cache's mtime check makes it read the file again.
   Related case: an agenda pane is visible and an autosave is paused (lock, conflict or IME). A live refresh lands,
   then the user closes with "Close without saving". The agenda keeps showing the discarded text. Writes from it are
   still refused by the `Disk` basis mismatch.
   History: both cases already existed with autosave off (the 2,000 ms idle refresh against a manual save or a
   discard). Task 10 makes them reachable with the default settings.
   Fix: make `save_file` drop the path's `live_ticks` (and `idle` when autosave is off), or let `refresh_from_buffer`
   skip when `indexed_version` already equals the buffer version. Confirming the landing order needs a probe test:
   save, then advance past `LIVE_AGENDA_MS`, then assert the entry's mtime is non-zero.
2. **`agenda_visible` runs on every keystroke.** Where: `watch_view`'s `Edited` arm (workspace.rs:2626).
   `agenda_visible` (panes.rs:307) walks `pane_order`, and each `pane_tabs` call rebuilds `live()`, so a keystroke
   costs O(panes × panels). That is small, but it sits on the per-keystroke path. Fix: cache the flag in
   `sync_panes`, which already runs on every layout or focus change.
3. **`C-x C-s` does nothing while the outline pane is focused.** `save_active` uses `active_path`, which is the
   focused panel's path, and the outline has none (saving.rs:440, workspace.rs:2745). `file_side_panel` would give
   the followed file. The same applies to other active-file commands. Autosave is unaffected.
4. **Bounds slots leak for closed panes.** `cover` calls `pane_bounds.entry(key).or_default()` for every event,
   including `PaneClosed` for a pane that no longer exists (pane_motion.rs:80). Nothing removes a slot when its
   pane goes, so the map grows with every split ever made in the session. Each slot is tiny.
5. **Timer entries can be left behind.** If the buffer is gone when its timer fires, `restart_file_timer` returns
   before `ticks(w).remove(&path)` (saving.rs:352-356). The stale `idle`/`live_ticks` entry is harmless, because
   the next edit's tick replaces it, but it is never cleaned.
6. **`resize_pane` assumes the split's stored sizes match its children.** It indexes `s.sizes[at]` and
   `s.sizes[beside]` (panes.rs:550-555). `holds` is a child index, while `sizes` comes from the tree's stored sizes
   when they are all `Some`. If gpui-base ever stored a sizes list of a different length (for example, briefly
   after a child is removed), this would index out of bounds. A `sizes.len() == children.len()` guard would make it
   safe.
7. **`RET` on an agenda row in the agenda's own pane fills that pane.** `show_here` and then `place` put the file
   view as a tab in the agenda's pane (`file_side_panel` is the agenda panel). The view hides the agenda, and live
   refresh stops because the agenda is no longer any pane's active tab. This is what the plan says ("opens in the
   focused pane") and it matches Emacs's `org-agenda-switch-to`. The user may want `RET` from an agenda pane to use
   the other pane, as `Tab` does. Worth a question to the user, not a fix.
