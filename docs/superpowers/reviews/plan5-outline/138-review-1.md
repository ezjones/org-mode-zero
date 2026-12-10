# Review: #138, Plan 5 Task 12a-1, the move engine: references, basis, same-file and closed-to-closed moves (round 1)

Diff: `deb4748~1..1b5da3d`, which includes the test commit (deb4748 tests, 1b5da3d implementation): `crates/en-app/src/outline_move.rs` (new),
`crates/en-app/src/saving.rs` (`Why::Refile`), `crates/en-app/src/lib.rs`, `crates/en-app/tests/refile_across.rs` (new).
Spec: plan 5 Task 12a-1, Global Constraints, Review Focus 1-3, Shared interfaces (en-app, the four-case table, "Buffer
changes are computed live", "A file opened during a move", Messages), architect-1 (B6, minors 2, 14, 15, 18).

Bar: blocking = breaks behaviour or tests, or the safety boundary (every write through the atomic door with the hash
check never skipped; Emacs locks honoured; never lost, duplication the only allowed failure; the guard; no test writes
outside a tempdir; no main-thread disk reads). Everything else is a minor. Scope: 12a-1 only; the open-side cross-file
rows returning `Refused("not yet")` are by design.

## Verdict: APPROVED WITH MINORS

No blocking findings.

## What was checked

- **One door, hash never skipped.** Every engine write is `org_store::save` (same file, closed) or
  `org_store::save_pair` (two closed files), with `Expect::File(load.disk)` from the one `load_side` load, `lossy:
  false`, `ignore_lock: false`. `save_pair` re-runs `check` (lossy, guard, lock, verify) on both sides before writing
  and `save` again per side. No `std::fs` write, rename or remove in `outline_move.rs`; the gate's fs-write grep is
  untouched and clean (gate log `20261121-192402`: build, 10/10 `refile_across` tests and the grep pass).
- **Open files are never door-written.** `move_heading` sends an open same-file move to `move_in_buffer`
  (`apply_moved`, one undo step, saved later by the normal path) and returns `Refused("not yet")` for any cross-file
  move with an open side. A panel without an editor (`find_tab` but not `find_tab_editor`) falls to the closed path and
  is then refused by `opened_since`, which re-checks `find_tab` on the main thread just before each door dispatch.
- **Never lost.** `save_pair(target, source)`: target first. `FirstOnly` → `Duplicated` with the Messages text
  (`<title> is now in both <T> and <S>: <S> was not saved (<reason>)`), the target's entry refreshed and the source's
  left as is. `Neither` (preflight or the first `save`) → `Refused`, nothing written. No path removes the subtree from
  the source unless the target write already returned `Ok`.
- **Basis.** `Buffer(v)` must equal `editor.version()` for both `from` and `to`; `Disk { len, mtime }` must equal the
  load's `len` and `(secs, nanos)` (same representation as `org-index/src/scan.rs`). Then `heading_matching(offset,
  olpath)`; offsets are never re-found by path. `extract_subtree(from.offset)` lands on the same heading, since
  `heading_matching` proved a headline starts exactly there. A mismatch refreshes the index: closed via `file_entry` of
  the load already made on `background_spawn` + `set_entry` (never `Index::update_file`, architect minor 2), open via
  `refresh_from_buffer`. `indexed_heading_ref` gives `None` for an open file with no `indexed_version` (B6).
- **Preflight order (disk side):** basis, Emacs lock (read off-thread in `load_side`, plus `save`'s own re-check),
  lossy, guard (`EMACSNEXT_WRITE_GUARD` via `std::env::var` at run time). `closed_source_locked_writes_nothing` checks
  bytes and mtimes.
- **Off the UI thread.** Loads (`org_store::load`, `emacs_lock`, `Document::parse`), door writes and `file_entry` all run
  on `background_spawn`; the main-thread steps read no user file (`before_door` is the test hook; the guard
  preflight's `canonicalize` is minor 11).
- **Index, corpus, sidebar after a write.** `entry_after_write` builds the entry from the written text and the `Disk`
  returned by `save`, and `closed_entry_landed` drops it on a re-index (`index_gen`) or when the file is open now
  (`indexed_version` owns it). `closed_to_closed_moves` proves `resolve_id` follows to `b.org`.
- **Tests vs Step 1.** All ten named tests exist and match their bullets; every write, `create_dir_all`, `symlink` and
  `set_permissions` line is in a tempdir and marked `// gate: allowed`; nothing touches the user's org folders.

## Minors

1. **`same_file_open_buffer_one_undo` calls `e.undo(cx)` directly** rather than dispatching `ctrl-/` as the bullet
   says. The key binding itself is covered by plan 4, so this only weakens the "one step through the key" proof.
2. **`closed_source_unwritable_dir_duplicates` checks a prefix and a `)` suffix,** not the exact message the bullet
   asks for (the reason is the OS's `Io` text). Acceptable; the test also assumes a non-root user (0555 does not stop
   root).
3. **The index refresh on a basis mismatch is untested.** `disk_changed_since_index_refused` and
   `stale_buffer_basis_refused` assert the refusal and unchanged bytes, but not that the entry was rebuilt (so the
   retry works); `stale_buffer_basis_refused` also does not assert the disk bytes ("nothing changed").
4. **A save-time `Conflict` does not refresh the entry.** In `same_written`/`pair_written` (`Neither`, or the hook case),
   the index keeps the stale entry, so the next attempt is refused again at preflight, which then refreshes. Self-heals
   on the second try; refreshing from a fresh off-thread load here would save the user one refusal.
5. **`closed_entry_landed` has no ordering guard.** Two quick door writes to one closed file can land their entries out
   of order, leaving the older one installed. Safe (the next move's basis mismatches, is refused and refreshes), but a
   spurious refusal. It also does not update `corpus_status` (count unchanged, cosmetic).
6. **`write_log` grows without bound in production.** The thread-local `LOG` appends a `PathBuf` on every engine door
   write and is never cleared; tiny, but it is a test hook compiled into the release app. Consider `cfg(test)`-style
   gating via a feature, a clear, or a cap. `set_before_door_write` is likewise callable in release (harmless: unset).
7. **`Why::Refile` is declared but not yet given its semantics** in `save_file`/`landed`: it is "not Command" (silent,
   and composing only pauses `Autosave|Blur`), which matches the doc comment today. No caller in 12a-1; 12a-2 should
   add a test that `save_file(_, Why::Refile)` is neither echoed nor paused by a composition, since nothing proves it
   yet.
8. **Echo texts outside the Messages table:** `Could not read <name>: <e>; nothing was moved` (load failure),
   `Could not save <name>: <e>; nothing was moved` (`Io` refusal), the guard's raw message for `Protected`,
   `Buffer is read-only`, and `window closed`. Reasonable; record them in the ledger or the table.
9. **Main-thread CPU for closed files.** `plan_same`/`plan_pair` run `move_to`/`extract_subtree`/`insert_at` and
   `apply_splices` on the main thread (O(file) copies; the parse already ran off-thread). Not a disk read, so not
   blocking; moving them into the load job would keep a corpus-sized closed-file move entirely off the UI thread.
10. **One file under two paths** (a symlink or hard link inside the root, indexed twice) is treated as two files: the
    pair's second `save` sees the first write's hash and conflicts, giving `Duplicated` with both copies in the one
    file. Safe by the bar (duplication, echoed); noted for Task 15a/16.
11. **The guard preflight does filesystem work on the main thread.** `preflight_disk` runs inside `this.update` and,
    when `EMACSNEXT_WRITE_GUARD=1`, calls `check_not_protected`, whose `normalize` runs `canonicalize` and whose
    `dirs::document_dir()` reads `user-dirs.dirs` on Linux. Not blocking: it runs only under the gate/cargo env (not a
    normal launch), it is metadata and a tiny config read, not a user-file read, and `save`/`save_pair` re-run the
    guard off-thread anyway. Moving this check into the `load_side` job would make "no main-thread disk I/O" exact.
