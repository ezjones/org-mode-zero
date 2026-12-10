# Review of #76 (plan 4 Task 1, org-store), round 1

Range: `main..1bd3513` (`9544d4e` tests, `1bd3513` implementation) on `loop/plan4-editing`.
Read: `crates/org-store/**`, `tools/gate.sh`, `.cargo/config.toml`, `crates/en-app/src/open.rs`, `crates/en-app/Cargo.toml`, `CLAUDE.md` diff, `org-index/src/protect.rs`, ezwrite's `ezw-core/src/store/atomic.rs` (the port source), the plan (lines 55-142, 377-411) and `architect-1.md`.

**Bar.** A finding is blocking only if it breaks behaviour or tests, or the plan's one safety boundary: no write without the hash check, the protected-path guard, the lossy refusal, an atomic write that leaves no temp and keeps symlink and mode, and a correct gate grep. Everything else is a minor. Accepted up front and not raised here: no lock step yet (Task 2), `len == 8` (the plan's arithmetic was wrong), and `File::create` followed by `set_permissions` (as in ezwrite).

## Verdict: APPROVED

No blocking findings.

## What was checked

- **Order in `save`** matches the plan, all in one synchronous call: lossy, then the guard, then `verify` (a full read and blake3 hash), then `write_atomic`, then a fresh stat. Nothing goes between the check and the rename. For `Expect::Absent`, a missing file counts as `Same` and an existing one as `Changed`. For `Expect::File` and a missing file the result is `Missing`. Other I/O errors are `Err`/`SaveError::Io`.
- **`write_atomic`** is ezwrite's function, line for line. Only the temp suffix changed (`.<name>.<pid>-<n>.emacsnext-tmp`, which the index's leading-dot and `.emacsnext-tmp` rules both ignore). It canonicalizes, puts the temp in the target's own directory, runs `sync_all`, copies the Unix mode, renames, fsyncs the directory (best effort) and removes the temp on failure. It creates no directory. `pub(crate)`, as in the plan.
- **The guard** reads `std::env::var` at run time and calls `check_not_protected(path, &[])`. That function's `normalize` resolves symlinks through the deepest existing ancestor, so a tempdir symlink into `~/org` is also refused. If the guard were broken, the test paths would still fail at `File::create` (their parent directories do not exist), so the test cannot write.
- **`.cargo/config.toml` really delivers the guard.** `env -u EMACSNEXT_WRITE_GUARD cargo test -p org-store guard_refuses` passes, so a bare `cargo test` or `cargo run` is guarded even without the gate's export.
- **The gate grep is correct.** I copied the exact `fs-write-grep` string out of `tools/gate.sh` and ran it through `bash -c` in a scratch tree under `/tmp`. It reported unmarked `symlink(`, `.persist(` and `set_permissions` lines in another crate, and an unmarked `fs::write` in `org-store/src/lib.rs`. It skipped only `org-store/src/atomic.rs`. On the real tree it finds nothing. The plan's Step 4 grep (`fs::rename\|File::create`) lists only `cache.rs`, `app_data.rs` and `atomic.rs`.
- **Tests.** `tools/gate.sh` passed (`.superpowers/gate/20261119-030040`). The 11 integration tests in `tests/store.rs` and the 2 crate-internal tests (`no_temp_left_on_failure`, `concurrent_saves_never_mix`) all ran and passed. Each test does what the plan's Step 1 says. The failure half of `no_temp_left` uses a directory as the target, so the rename fails with EISDIR after the temp exists. That is a real test of the cleanup.
- **`open.rs`** now reads through `org_store::load`. The lossy decoding and the `OpenError::Io` message are as before, `Opened` gains `disk`, and there is no other constructor.

## Minors (none blocking)

1. **`load` reads the bytes, then stats.** If a writer lands between the two, `Disk.mtime` and `len` belong to a newer version than `hash`. A later `quick_check` could then say `Same` for bytes the buffer never saw. This is not data loss: `save`'s `verify` hashes. But a stat taken *before* the read, or `File::open` + `metadata()` + `read_to_end` on the one handle, would make `quick_check` re-verify in that case. This is the load-side twin of ledgered architect minor 18.
2. **`Disk.len` deviates from the plan.** `save` returns `len: bytes.len()`, while the plan's step 6 says len comes from a fresh stat. This is harmless, and arguably more consistent with `hash`. Fold it into architect minor 18.
3. **Dangling symlinks.** `write_atomic` falls back to the raw path when `canonicalize` fails. A save through a dangling symlink, which only `Expect::Absent` allows, therefore replaces the link with a regular file. Existing links are kept and tested. Ledger this for Task 15b: "Keep mine" on a symlinked file whose target was deleted takes exactly this path.
4. **A write-protected file is overwritten.** A 0444 file is replaced by rename, since only the directory needs write permission, and it stays 0444. Emacs would refuse to save it ("File is write-protected"). The plan does not ask for this check. Note it for a later plan or the spec.
5. **Gaps in the grep.**
   - The whole-file exclusion of `org-store/src/atomic.rs` also exempts its `#[cfg(test)]` module (harmless today: its one writing test line is a tempdir `fs::create_dir`).
   - The pattern does not catch `create_dir(` (without `_all`), Windows `symlink_file(`/`symlink_dir(`, or `tempfile::NamedTempFile` creation without `persist`. This matters for Task 2's Windows lock tests.
6. **Stale text.**
   - `tools/gate.sh`'s comment above the grep still says "files are written only by the index cache".
   - CLAUDE.md's Plan 2 and Plan 3 sections still say "Read-only … writers are only `app_data.rs` and `cache.rs`". The new Plan 4 section says those rules otherwise stand, so a fresh agent sees a contradiction. One clause in each saying "(until plan 4; see below)" would remove it.
7. **Missing derives on `SaveRequest`.** It is public without the `Debug, Clone, PartialEq, Eq` derives that CLAUDE.md requires of public types. The plan's interface omits them too. It can derive all four, since it holds only references.
8. **`[env]` does not override a variable already set.** It has no `force = true`, so a shell that exports `EMACSNEXT_WRITE_GUARD=0` turns the guard off for `cargo test`. `guard_refuses_protected_paths` asserts the variable first, so this fails loudly, not silently.
9. **`quick_check` and a missing mtime.** With `mtime: None` (a platform without mtimes), `quick_check` treats a same-length change as `Same`. All target platforms have mtimes. This is noted only for completeness.
