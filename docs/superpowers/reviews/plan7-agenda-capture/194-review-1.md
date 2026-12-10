# Review: Plan 7 Task 13a (#194), agenda jump and closed-file TODO state change

Commits 4e946f7 (red) and 3cb2d70 (green); diff 97dea23..3cb2d70. Main code: `crates/en-app/src/agenda_actions.rs`,
`crates/en-app/tests/agenda_actions.rs`.

Bar: blocking = breaks behaviour, tests, or the plan's safety boundary (no user-file write without the hash check;
the row's heading is the one changed; refusal before any write on lock/pause/lossy/pending/saving; never lose text).
Everything else is a minor.

`cargo test -p en-app --test agenda_actions` (with `RUSTFLAGS=-D warnings`, `EMACSNEXT_WRITE_GUARD=1`,
`WAYLAND_DISPLAY=`): 13 passed.

## What holds

- **The single load.** The closed-file write is planned entirely from the commit load in `todo_commit`/`todo_plan`. That
  covers the basis (`len` + `mtime` against the row's index entry), the lock, lossy, the guard, `heading_matching` on
  offset + olpath, `next_todo`, `set_todo` and `apply_splices`. It is saved with `Expect::File(read.loaded.disk)` from
  that same load, so a change between the load and the save is a `SaveError::Conflict`. The answer is
  `<name> changed on disk; nothing was changed`, and nothing is written.
- **Changes during a prompt.** A file changed while a prompt is open fails the basis check at the commit load
  (`note_prompt_then_load` proves it). A file opened during the prompts is refused by `opened_since` after the
  `before_door` seam, so an open file is never door-written. A tab that opens after that check and before the rename
  holds the old bytes, and its own `FileState.expect` makes its next save a conflict. This is the same pattern as
  plan 5 and Task 10a.
- **Prompt dismissal writes nothing.**
  - Fast pick: there is no `restore`, so Escape drops the closures. When the last `Sender` clone drops, the task ends
    `Refused("Quit")` and nothing is written.
  - Note prompt: C-g runs `restore`, which commits without the entry. That is plan 4's rule ("`C-g` applies the
    change without the entry"), not a bug.
  - Window gone: if `later` cannot reach the window, `f` drops, and with it `tx`, so the result is the same.
  - `finish_minibuffer` runs exactly one of accept and restore, so there is no double commit.
- **Sender semantics.** The first `put` wins and `Drop` only fills an empty slot. `Rc<SenderInner>` drops once, after
  the last clone. Every write path holds a clone until it calls `put`.
- **Indexing after a write.** `entry_after_write` updates the index entry and the agenda after a write or a
  basis-mismatch refusal. `closed_entry_landed` skips files that are open. `indexed_version` is pruned when panels
  change (`workspace.rs:2492`), so a file that was opened and then closed is indexed again after an agenda write.
- **Bytes.** `no_other_bytes_changed` covers the BOM, CRLF and the next entry byte-for-byte. `state_change_closed_file`
  compares the result against `C-c C-t` in a tab.

## Findings

1. **BLOCKING: the row's own identity is not checked, so a stale row can change a different heading.**
   - `todo_start` builds the `HeadingRef` at action time: `indexed_heading_ref(&row.rel, row.offset, cx)`. That takes
     the olpath and the basis from the *current* index, not from the row.
   - The index and `self.agenda` are updated in one turn, but the agenda rows only change when `agenda_land` runs.
     With more than `SYNC_MAX` planned headings that build is on `background_spawn`, so for the length of the build
     the shown rows hold the old offsets while the index holds the new ones.
   - Example: Emacs deletes a subtree above heading A, so heading B now starts at A's old offset. The re-index lands,
     and `t` is pressed on A's row before the background build lands:
     - `indexed_heading_ref` returns B, with B's olpath and the new basis;
     - the basis check passes, `heading_matching(doc, offset, B's olpath)` finds B, and B is written through the door
       with a passing hash check.
   - The same happens in an open buffer once `indexed_version` has caught up with `version()`.
   - This breaks "the heading changed is the one the row names". The plan's Global Constraint says "Every agenda row
     carries a `HeadingRef` with its `Basis`". The code instead derives it from the index at the time of the action.
   - The window is short (the length of one build, under 50 ms), but it is new code in this diff.
   - Minimal fix (either option, plus a test that installs the new index without landing the build):
     - (a) Refuse `STALE` when `href.olpath != row.olpath`, and also refuse while a build newer than the shown rows is
       pending. For example, keep a `landed` serial next to `serial`, or set `seen` in `land` rather than in
       `agenda_request`. Then the rows' offsets are always the index's.
     - (b) Carry the file basis the row was built from (entry size and mtime, or `indexed_version`) in the row, and
       compare it with `href.basis`.
   - `jump` already uses `row.olpath` and is read-only, so it is unaffected.
2. **Minor (for 13b): the reused open path reports and applies outside the checked turn.**
   - `todo_open` calls `tx.put(Changed)` right after `todo_ui::run`, even when `run` only scheduled a prompt (fast keys
     or a note), when the pick is later dismissed, or when `finish` refuses (`apply_op` returns false).
   - After a prompt, `finish` applies `heading` (the index checked before the prompt) to whatever the buffer is then,
     without re-checking `version()` or `heading_matching`. A reload of a clean buffer while the note prompt is open
     could move the change to another heading (in the buffer only, undoable).
   - 13b's interface requires the re-check "on the live text in the same turn". Carry both points there.
3. **Minor, pre-existing door gap (for the Task 15 branch review): nothing marks a closed file's door write as in
   flight.**
   - `org_store::save` is check-then-`write_atomic`, and the window includes the fsync. Closed files have no
     `FileState.saving`, and background saves run in parallel in production.
   - Two quick `t`s on rows of one closed file, or a `t` during a capture into it, can both pass `check` against the
     same disk; the second rename then drops the first change.
   - Neither Task 10a nor plan 5 guards a closed path either, so this is not new here. A per-path "door busy" set
     refused as `<name> is being saved; try again` would close it for all three.
   - `todo_plan` also does not re-check `saving`/`moving` after the prompts; only `todo_closed` does, before them.
4. **Minor: two reads of a closed file.**
   - `todo_closed` reads the file (`read_file`, the "peek") before the prompts, to decide which prompts apply. The
     plan says it "is loaded only after every prompt is answered … loads the file once".
   - The safety property holds, because everything written comes from the commit load. Still, this departs from the
     plan's wording; either record it in the ledger or have the plan say "read to decide the prompts".
   - A related point: a basis already stale at the peek still shows the prompts, then refuses. Checking the basis on
     the peek would refuse earlier.
5. **Minor: refusal coverage.**
   - 13a's Interfaces ask for "every refusal for both paths". These are untested:
     - the open path's lock, saving/moving, lossy and read-only refusals;
     - the closed path's `pending` ("is being opened") and `saving` refusals;
     - `opened_since` after `before_door`;
     - fast-pick dismissal giving no write.
   - The code for each is present and reads correctly.
6. **Minor: check order and duplication.**
   - `todo_plan` re-implements plan 5's `preflight_disk` in the order lock, lossy, basis. Plan 5's order is basis,
     lock, lossy, guard.
   - The lock and lossy refusals skip the index refresh that a basis mismatch does. The lossy test depends on this
     order: the file's size changed, so plan 5's order would echo "changed on disk".
   - Neither difference affects safety.
7. **Minor: misreports with no data risk.**
   - If the workspace is gone when `todo_written` would run, the task ends `Refused("Quit")` although the file was
     written.
   - The fast pick's `Refused("Quit")` is not echoed. That is fine, but undocumented.
8. **Minor: a stale `jump_olpath`.** It is only cleared when an agenda jump lands, on a reset, or on an open error. A
   non-agenda `self.jump` set to the *same* file while an agenda jump is pending (for example a sidebar heading click
   during the parse) lands on the agenda's olpath instead. Clear `jump_olpath` wherever `self.jump` is set. Jumps are
   read-only.
9. **Minor: the closed-file fast selection is a minibuffer** (`Todo state:`, keys shown as annotations), not plan 4's
   `TodoSelect` popup. This is a reasonable call because the popup is bound to an editor, but it is a UX difference
   worth noting for the user's check.
10. **Minor: echo strings.**
    - The table's agenda texts are matched exactly: `STALE`, `<name> changed on disk; nothing was changed` and `No
      agenda item here`.
    - The lock, pause, lossy and saving texts adapt the capture rows to "nothing was changed".
    - `<name> is read-only; nothing was changed`, `<name> is being opened; try again` and `Could not read/save …;
      nothing was changed` are not in the table. Add them to "Messages" or the ledger.

## Verdict

CHANGES REQUIRED: finding 1 only. A fix that refuses a row that was not built from the current index (olpath equal
and no newer build pending, or a row-carried basis), with a test, closes it. Findings 2 to 10 are minors for the
ledger, and 2 is carried to Task 13b.

## Fix check (finding 1)

Fix commits 588a8d6 (red) and d1039ce (fix).

- **The refusal.** `todo_start` now refuses with `STALE` in two cases:
  - while `agenda_pending` (`landed != serial`);
  - when the index heading at the row's offset has a different olpath (`href.olpath != row.olpath`).
  It also requests a fresh build. This is in `todo_start`, so it covers both the open and the closed path, before any
  prompt or read.
- **The serials.** `landed` is set only in `agenda_land`, for the serial that landed. Every rebuild bumps `serial` at
  request time, so the window between an index update and the build that lands is now refused, including the
  repeated-olpath case. The non-agenda `land(Vec::new())` branch does not bump `serial`, so it cannot leave a false
  "pending".
- **The test.** `stale_agenda_row_cannot_change_another_heading` uses more than `SYNC_MAX` planned headings and holds
  the landing through the test seam. An insert above moves a different heading to the row's offset.
  - Result: `Refused(STALE)`, the disk, the buffer and the write log are unchanged, and the old rows are shown.
  - `cargo test -p en-app --test agenda_actions`: 14 passed.
- **Minor.** The test trips both guards at once (the olpath differs as well), so the pending guard is not proven on its
  own. A same-olpath variant would isolate it.

Verdict: APPROVED. Finding 1 is resolved.
