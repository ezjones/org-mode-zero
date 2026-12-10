# Review: #129, Plan 5 Task 5, org-store `move_file` (round 1)

Diff: `047c272..e060ab3` (commits 1964180, e060ab3). Spec: plan 5 Task 5, Shared interfaces (`move_file` steps 1-6),
Global Constraints "File moves", architect-1 minor 6.

Bar: blocking = breaks behaviour, tests, or the safety boundary (never overwrites, never crosses volumes, never leaves
root, never moves a locked file; one door). Everything else is a minor.

## Verdict: APPROVED

No blocking findings.

## What was checked

- **Steps and order** match Shared interfaces: guard on both paths, `NotFound` from `symlink_metadata(from)`, canonical
  root / `to_dir` / `from`'s parent with `from`'s name joined (never `from` itself), `to_dir` must be a directory,
  `emacs_lock`, early `Exists`, then `rename_noreplace` with `AlreadyExists` → `Exists`, EXDEV / 17 → `OtherVolume`,
  else `Io`.
- **No-clobber.** Linux `renameat2(AT_FDCWD, .., AT_FDCWD, .., RENAME_NOREPLACE)`; `EEXIST` maps to
  `ErrorKind::AlreadyExists`. Fallback only on `EINVAL`/`ENOSYS`: `hard_link` (linkat flags 0, so a symlink is linked,
  not followed) refuses an existing target atomically, and gives EXDEV across mounts. EXDEV is checked by the VFS
  before the filesystem sees the flag, so a cross-mount rename never reaches the fallback path wrongly; either way it
  ends `OtherVolume`. No `std::fs::rename`, no copy.
- **Windows** (read, and `cargo.exe check -p org-store --all-targets --target x86_64-pc-windows-msvc` with
  `-D warnings`: clean). `MoveFileExW(from, to, 0)`: no `MOVEFILE_REPLACE_EXISTING`, no `MOVEFILE_COPY_ALLOWED`.
  80 (`ERROR_FILE_EXISTS`) and 183 (`ERROR_ALREADY_EXISTS`) → `AlreadyExists`; 17 (`ERROR_NOT_SAME_DEVICE`) →
  `OtherVolume`. Constants and signature match windows-sys 0.61.2 (`MOVE_FILE_FLAGS = u32`, `BOOL = i32`).
- **Root containment.** `starts_with` is component-wise (`/root2` is not inside `/root`). A symlinked folder (as
  `to_dir` or as `from`'s parent) pointing outside root canonicalizes outside and is refused. A symlinked `from`
  pointing outside root moves only the link.
- **Guard.** Both paths go through `check_not_protected`, whose `normalize` resolves symlinks through the deepest
  existing ancestor, so a symlinked route into `~/org` is still refused. Runs first, before any fs access.
- **Lock.** `emacs_lock(from_c)` checks beside the path and beside its canonical target (covers a symlinked file).
- **Gate grep.** Pattern adds `renameat2|MoveFileEx`; allow-list adds exactly `crates/org-store/src/rename.rs`.
  CLAUDE.md writer list updated in the same commit. Test writing lines are marked.
- **Deps.** `libc` (linux only) and `windows-sys 0.61` (windows only) were already in `Cargo.lock`; no new packages.
- **Tests.** All 9 named tests exist and pass. `move_across_devices_refused` really ran here (no `skipped` line:
  `/dev/shm` and `/tmp` are different tmpfs mounts).

## Minors

1. **Windows build step not run.** Step 4 asks for `tools/run-windows.sh --build`; the Windows exes (15:39) and the
   Windows `org_store` rlib (14:46) predate `rename.rs` (16:05). The reviewer's `cargo.exe check` above covers the
   compile; the coordinator may still want the full build before Task 16.
2. **Fallback leaves both names on a failed unlink.** In `link_then_unlink`, if `remove_file(from)` fails after the
   link succeeded, the file has two names and `move_file` returns `Io`, so callers believe nothing moved. Safe
   (no bytes lost), but a `remove_file(to)` rollback (same inode, `from` still holds it) would restore "nothing moved".
3. **Fallback race with an external rename-save.** If another editor replaces `from` (rename-to-backup, write new)
   between `hard_link` and `remove_file`, the new file is unlinked. Window is microseconds and only on filesystems
   without `RENAME_NOREPLACE`; the fallback is plan-mandated. Comparing `(dev, ino)` of `symlink_metadata(from)` and
   `symlink_metadata(to)` before unlinking would narrow it.
4. **Returned path is canonical**, not `to_dir/<name>` as the caller spelled it: symlink-resolved on Linux,
   `\\?\`-verbatim on Windows. Hand-off note for Task 15a: derive the new rel path against the canonical root.
5. **No file-type check on `from`.** A directory is moved too. Moving the root or a folder into its own subfolder
   gets EINVAL → fallback → EPERM (`Io`), so it is safe; the UI never passes a folder (folders are not dragged).
6. **The fallback is not covered by the gate's runs**, because tmpfs honours `RENAME_NOREPLACE`. The reviewer ran it
   by hand on drvfs (see "Extra runs"). A test that calls `link_then_unlink` directly would keep it covered.
7. Trivial: `tests/rename.rs` marks a `symlink_metadata` line `// gate: allowed (read only)`; the grep's `symlink\(`
   does not match it, so the marker is unneeded.

## Extra runs

- **Fallback on drvfs (9p).** On `/mnt/c/Users/<user>/AppData/Local/Temp` (`df -T`: 9p), `renameat2(.., RENAME_NOREPLACE)`
  returns `EINVAL` and `link()` works (probed with ctypes in a scratch tempdir). With `TMPDIR` there, all 8 integration
  tests and `rename_noreplace_refuses_existing` pass, so the hard-link path ran: a move succeeds with identical bytes,
  and a link onto an existing file gives `AlreadyExists` with both files intact.
- **Windows no-replace.** `cargo.exe test -p org-store --lib rename` (msvc target) passes on the default NTFS `%TMP%`,
  so the 80/183 → `AlreadyExists` mapping really fires. It passes again with `TMP=\\wsl.localhost\<distro>\tmp`
  (confirmed reaching the Windows process), so `MoveFileExW(.., 0)` over WSL's 9P share also refuses an existing target
  and leaves both files intact (the non-race case; the 9P server's atomicity under a race was not tested).
