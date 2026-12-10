# Review: #275, Plan 10 Task 4c (capture, refile, agenda and links into a buffer shown twice)

Range `303b61d..ef1e833` on `loop/plan10-panes` (tests `6f27d86`, `b342735`, `ef1e833`; code `cad52b9`, `ad1ed6d`). Reviewer: Opus, one review (high-risk).

**Verdict: APPROVE**

The bar: a finding blocks only if it breaks behaviour, breaks tests, or loses or wrongly writes user text. No finding in this range does. Everything below is a ledgered minor. Finding 1 is a real change in what the user sees and is worth a one-line fix. Finding 2 means one Acceptance bullet is only partly met; it needs a follow-up issue.

## Findings (all minor)

1. **A datetree capture now hides the captured entry.** `capture_apply_buffer` (`capture_file.rs:592`) changed the fold range from `k + n - 1..k + n` (plan 7: the last new heading) to `k..k + n` (every new heading).
   - For a `Datetree` target, `capture_place` also creates the day, month or year headings, and those now arrive folded too. The entry is hidden under them in every view.
   - Probe: `j.org` = `* 2026\n** 2026-11 November\n`, datetree capture "buy milk". The text was right, but heading 2 (`*** 2026-11-21 Saturday`) and heading 3 (the entry) were both folded, and only 3 rows were visible. Before this range the day heading stayed open and the folded entry showed.
   - The plan asked for `fold_heads` → `fold_arrived`, not a wider range. For an entry with child headings `k..k + n` is better than the old range, which folded only the last child.
   - Fix: start the range at the entry's own heading, skipping the headings the capture created (the heading at `entry_at`, or `k + created`), and fold from there to `k + n` with `fold_arrived`.
   - No text is affected and no test pins either range.

2. **Agenda TODO changes and style picks check the narrowing of one view only.** The Global Constraint and the Acceptance bullet ("the narrowing rule holds for every view") name agenda edits, but only capture and the cross-file move engine use the new `outside_narrowing(path, ..)`. Three paths check one view:
   - **Agenda TODO.** `todo_apply_open` → `todo_ui::finish` → `apply_op` on `view_for`, which drops splices outside that one view's narrowing.
     - Probe 1: `tasks.org` has `* TODO One` and `* TODO Two`, split in two views. View B is narrowed to `Two` and view A was focused last. `t` on the `One` row applied (`* DONE One`), which is outside B's narrowing.
     - Probe 2: the same with B focused last. It was refused with an empty echo; the empty echo already happens in plan 7 with one view.
     - So the result depends on which view was focused last.
   - **`style_open`** (`file_style.rs:327`) refuses only when `view_for` is narrowed.
   - **`style_open_heading`** (`file_style.rs:399`) checks only `view_for`'s range.

   Nothing is lost or written to the wrong place: the change is the one the user asked for, made to the buffer, and every view follows it. But the any-view rule (Question 6) is not met for these three paths.
   - Fix for the agenda path: compute `set_todo`'s splices and refuse on `ws.outside_narrowing(path, &splices, cx)` before the update, in `todo_apply_open` (or a variant of `finish` used only by the agenda).
   - Do not put the check in `todo_ui::finish` itself: `C-c C-t` typed in a view must keep plan 6's drop rule.
   - The style paths can use the same helper.
   - Same-file refile and move (`move_in_buffer`, `refile_ui`'s same-file branch) also use only `view_for`'s `apply_moved` narrowing. That is architect-1's ledgered minor 11, left to Task 8.
   - Recommend a follow-up issue.

3. **Date, priority and table-size prompts apply to the asking view, not `view_for`.** This differs from the Produces bullet. It is the better choice: `ask_at` and the point belong to that view, the prompt holds it weakly, and `apply_*` checks the buffer version. One side effect: if the asking view closes while the prompt is open, `still_shown` refuses ("The outline changed; nothing was changed") even though another view of the same buffer remains. That is safe.

4. **`TodoSelect` still holds a strong `Entity<OrgEditor>`** (`todo_select.rs:11`). A view closed while the popup is up stays alive and registered as a follower until the popup closes, and `pick` applies through it. If the last view of the file was closed, the pick goes into a buffer no tab shows. No file text is at risk, but the pick is lost silently. Edge case, pre-existing (plan 4). `Held` would fit here too.

5. **Two tests beyond the plan's four:** `refile_refused_when_target_closed_before_apply` and `refile_keeps_no_closed_view_alive`. They pin the "never a strong `Entity<OrgEditor>`" Produces bullet and the closed-mid-move path, so they are justified. Ledger only.

6. **The plan's file list names `agenda_actions.rs`, `links.rs` and `file_style.rs`; none changed.** They already reach open files through `find_tab_editor` = `view_for` (Task 4a). That meets "go through `view_for(path)`" apart from finding 2. Link follows are navigation only and write nothing.

## What I checked

- **No preflight compares editors.**
  - `capture_buffer_pre` takes a `WeakEntity<Buffer>` and resolves the view with `view_of_buffer` (`view_for` filtered by buffer equality) in both turns.
  - `BufSide` holds `WeakEntity<Buffer>` plus the version. `buffer_pre` reads version, read-only and dirty from the buffer, and `buffer_live` re-resolves the view in the apply turn and compares the buffer's version.
  - `refile_ui` and `todo_ui` hold `Held` (path plus weak buffer).
  - A closed-and-reopened file is a new buffer, so it fails `view_of_buffer` and is refused.
  - The capture and refile tests move focus between preflight and apply (`set_before_door_write` hook / `panel_focused`) and still succeed.
- **Never lost in a cross-file move when a file closes mid-move.** Every path touches the second side only after re-resolving it through `buffer_live` in that turn:
  - **Open source:** `open_source_removal` and `apply_both_removal`. If the source closed, or closed and reopened, after the target write, the result is `Duplicated` ("is now in both ..."). The source's bytes stay on disk, unchanged.
  - **Open target:** `apply_open_target` and `apply_both_target`. A target closed before the arrival is refused (`STALE`) before any write; `refile_refused_when_target_closed_before_apply` shows `write_log() == []` and both files unchanged.
  - After the arrival, the source is written only on the target's `Saved`, as in plan 5.
  - No `Entity<OrgEditor>` outlives a turn in the engine; `refile_keeps_no_closed_view_alive` checks that a closed view is released.
- **Nested leases.**
  - `outside_narrowing` reads every panel and editor. All five call sites (`capture_apply_buffer`, `plan_open_source`, `remove_in_buffer`, `arrive_in_buffer`, `apply_both_target`) run in a `Workspace` update reached from a spawned task or the minibuffer, never inside an editor or panel update.
  - Capture, remove and arrive now compute and check before the single `ed.update`.
  - `fold_arrived` runs inside the applying view's update and reaches the others through `each_other_view`, the editor's own follow loop.
  - The date prompt's `still_shown` reads panels from the workspace's accept callback.
- **Capture's narrowing refusal cannot be undercut.** `outside_narrowing` is checked on the same `r.splices` that `apply_op` then applies. When no view's narrowing excludes a splice, `apply_op`'s filter drops nothing. `capture_refused_when_any_view_narrowed_outside` covers the case where the other view is narrowed and the focused view is wide.
- **Arrivals folded in every view.** `arrive_in_buffer` and capture use `fold_arrived`, which folds in the origin and calls `set_folds_quietly` on each other view with the same buffer-level heading indices. Both tests assert folded in both views. The refile test's undo from the second view leaves the subtree on that view's kill ring.
- **Agenda TODO with two views.** One `apply_op` on `view_for`, both views follow, one undo step, one autosave write (`agenda_todo_into_open_file_with_two_views`).
- **Tests.** I did not rerun the gate (the coordinator's quick gate passed). I ran three temporary probes with `cargo nextest run -p en-app --profile task -E 'test(panes_probe)'`: one datetree capture and two agenda-under-narrowing runs (findings 1 and 2). All three were reverted; the tree is clean apart from this file.

## Fix check (`ef1e833..41332b9`: tests `4ed5bbb`, fix `41332b9`)

- **Finding 1: resolved.**
  - The fold range now starts at `own`, which counts the headlines whose `line_start < entry_at`. `entry_at` is `capture_place`'s caret, `at + entry_off`, which is the entry's own line start (`landed_under` relies on the same thing). So `own` is the entry's index: the datetree headings the capture created stay open, and the entry and its children fold in every view through `fold_arrived`.
  - For a plain entry `own == k`, as before. For `EntryKind::Entry` with `n > 0`, `own < k + n` always holds.
  - `datetree_capture_folds_the_entry_not_the_new_dates` pins it in both views.
- **Finding 2, agenda part: resolved.**
  - `todo_apply_open` computes `set_todo`'s splices from the live document, with the same `now` and note that `finish` then uses. It refuses with `<name> is narrowed; widen it first; nothing was changed` when `outside_narrowing` (every view) excludes a splice, before any update.
  - It runs in a workspace turn, so there is no nested lease. `todo_ui::finish` is unchanged, so `C-c C-t` keeps plan 6's drop rule.
  - The old silent refusal, when the narrowed view was the last one focused, now has an echo.
  - `agenda_todo_refused_when_any_view_narrowed_outside` covers both focus orders, with no change and no write.
- **Not in this fix:** the style-pick part of finding 2 (`style_open`, `style_open_heading`) is still open, as a ledgered minor for a follow-up issue.
- **The fix introduced no blocking problem.**
