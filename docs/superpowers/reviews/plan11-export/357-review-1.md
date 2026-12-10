# Review: #357, Plan 11 Task 10g, org-store `Expect::Absent` never replaces (round 1)

Diff: `89e723e..baf4009` (commits b3d582e red, baf4009). Spec: plan 11 Task 10g, Global Constraints "No silent
replace", Review Focus 1; architect-2 edit 9 (dangling symlink) and minor 20 (the four callers need no change).

Bar: blocking = breaks behaviour, tests, or the safety boundary (an Absent save or the export door replacing an
existing file or link, or user data lost). Everything else is a minor.

## Verdict: APPROVE

No blocking findings.

## What was checked

- **Every Absent write goes through `write_new`.** `save` calls `publish`; `save_pair` calls `save` for both
  sides, so both routes are covered. `Expect::File` still uses `write_atomic`. The only other `write_atomic` caller
  is `export.rs`'s confirmed replace. Nothing in en-app calls `atomic` directly. No route was found by which an
  Absent save replaces a file or a link.
- **Race.** `check` (verify gives `Same` for Absent + NotFound) is followed by temp, fsync, then
  `rename_noreplace`. A file that appears in between gets `AlreadyExists` and is re-verified, giving
  `Conflict(Changed(l))` with the bytes that are actually there. `write_new` removes its temp on every error.
- **Dangling symlink (edit 9).** `fs::read` follows the link, gets NotFound, so verify gives `Same` and `check`
  passes. `renameat2` then gets EEXIST, which is `AlreadyExists`. The re-verify gives `Same`, which becomes
  `Io("<name> is a link to a missing file; nothing was written")`, never `Conflict(Same)`. The link is untouched,
  and the integration test asserts its target and that no temp is left. Before this change, `write_atomic`'s
  failed `canonicalize` fell back to the spelled path and renamed over the link, so this closes a real
  link-replace.
- **Callers on the new errors:**
  - `saving.rs` Keep mine on `Missing`:
    - A file that reappeared gives `Conflict(Changed)`. A new bar is raised, and the next Keep mine adopts
      `Expect::File(l.disk)`, so there is no loop.
    - A dangling link gives `Io`. The echo is "Could not save X: ...", the buffer stays dirty, and close asks before
      discarding (`saving.rs:586-600`).
  - `capture_file.rs` (new file via `Read::Missing`): both errors leave the panel open with its text and call
    `draft_refused`. The draft is kept.
  - `outline_move.rs:746`: the `Absent` fallback cannot be reached, because `buffer_pre` already returned when
    there is no file state. Closed-file moves always use `Expect::File`.
- **Fallbacks:**
  - Linux EINVAL/ENOSYS goes to `hard_link` + `remove_file`. A target that exists, a dangling link included, gives
    EEXIST, so the fallback is still no-replace.
  - Plan 5's review (#129 "Extra runs") already exercised drvfs/9p (EINVAL, then `link` works) and
    `MoveFileExW(..,0)` over `\\wsl.localhost` onto a regular file.
  - Probed here by hand in a `/tmp` scratch dir (since removed), from Windows PowerShell over
    `\\wsl.localhost\<distro>\tmp\...`:
    - `MoveFileExW(tmp, link, 0)` onto an absolute and onto a relative dangling WSL symlink both return 183, which
      maps to `AlreadyExists`. Both links were unchanged.
    - `CreateFileW` on those links returns error 3 (PATH_NOT_FOUND), which Rust maps to NotFound.
    - So a Windows build with a `\\wsl.localhost` root follows the same path: check passes, the publish is refused,
      and the user gets the "link to a missing file" `Io` error.
- **Tests.** `absent_save_never_replaces` covers three cases: an existing file (Conflict, old bytes kept), a missing
  path (written, no temp left) and, on Unix, a dangling link (the exact `Io` text, the link unchanged, no temp).
  The lib unit test drives `publish` directly with no early check. `atomic.rs`'s `write_new_never_replaces`
  already covers the raw `AlreadyExists`.
- **Gate.** `export-door` now allows `write_new(` in `org-store/src/lib.rs` only, as Task 10g's Files says.

## Minors (ledger)

1. **CLAUDE.md is stale.** The plan 11 line still says the gate keeps "`write_new(` to `atomic.rs` and `export.rs`".
   It should add `lib.rs` (`save` with `Expect::Absent`), matching the plan's Global Constraints line 165.
2. **The `Same`-after-`AlreadyExists` message overclaims.** It also fires when an entry appeared and vanished
   between the publish and the re-verify. It still says "is a link to a missing file", which is wrong there but
   harmless: nothing is written, and the next save succeeds.
3. **Capture echo repeats itself.** On the dangling-link case it reads "Could not save X: X is a link to a missing
   file; nothing was written; nothing was captured". This is cosmetic.
4. **Keep mine on a dangling link leaves no pause.** `file_bar::keep_mine` clears the pause before the save. After
   the `Io` error, `expect` stays `Absent` with no pause, so each later autosave (one per 2 s edit burst) echoes the
   same error. It does not loop and the buffer is kept; this is the existing behaviour for any persistent `Io`.
5. **New failure mode for Absent saves.** On a filesystem that lacks both `RENAME_NOREPLACE` and hard links
   (some FUSE mounts), an Absent save now fails with a raw OS error, where it used to succeed by plain rename.
   This is safe (nothing is written, the temp is removed) and the same as plan 5 moves and plan 11 exports there.
6. **Hard-link fallback can misreport.** If `hard_link` succeeds and `remove_file(tmp)` fails, the file is
   published but `save` returns `Io`, and a hard-linked `.emacsnext-tmp` stays behind (the index ignores it). A
   capture retry would then see `Conflict`, or, after a re-read, file a second copy. That is duplication, not loss;
   it predates this task and is very unlikely.
