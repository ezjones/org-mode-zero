# Review 1: build-speed branch (issue #312, Task 12, whole branch)

Scope: `git diff main...HEAD` (main = merge base 13e72fc), plan `docs/superpowers/plans/2026-11-24-emacsnext-build-speed.md`
(Rules, Tasks 1-12), the loop evidence under `<repo>/.superpowers/loop/20261124-092121/step-*`, issue comments, and
`2026-11-24-after.md`. No cargo builds were run.

Bar: BLOCKING only if the branch (a) drops or weakens a test, (b) lets a build use another branch's code
(`tools/cargo-shim`), (c) lets a release build carry gpui-kit `test-support`, or (d) loosens a safety grep (the gate's
fs-write grep). Everything else is a minor.

## Verdict: APPROVED

## Checked and sound

- **(a) Tests.** 163 test files moved as 100% renames. The 4 that differ (`org-core` `move_to`, `ops`, `property`,
  `refile`) only swap `mod common;` / `use common::*;` for `use crate::common::*;`. In all 10 crates, every
  `tests/it/main.rs` holds exactly one plain `mod <name>;` per file in `tests/it/` and nothing else: no `cfg`, no
  `#[path]`. Counts are 81, 4, 23, 1, 5, 33 (common included), 1, 7, 4, 8, and the file lists equal main's
  `tests/*.rs`. The attribute counts match main exactly: `#[test]`/`#[gpui_kit::test]` 1559 in `tests/`, 5 in `src/`,
  `#[ignore]` 36. Task 9 evidence shows `cargo test -- --list` = `nextest list` = 1567 names with 36 ignored, and an
  empty sorted diff. The final `--full` gate (`20261124-120220`) ran 1531 + 36 skipped, and its perf stage ran the
  36 ignored tests and passed. Doctests are 0 before and after. Golden data stays in `tests/golden` and is reached
  through `CARGO_MANIFEST_DIR`, and no `include_*!` path changed. No moved test calls `set_var`, `remove_var` or
  `set_current_dir`. nextest runs each test in its own process anyway. `.config/nextest.toml` has no filter and no
  retries. Its slow-timeout kills a test at 180 s (nightly 600 s), which fails the test, never passes it. The scoped
  quick tier (`tools/affected.sh`) was reviewed and its fix check approved in `314-review-1.md`. I rely on that review.
- **(b) Shim.** `tools/cargo-shim/cargo` is byte-identical to the tyson template. `gate.sh` puts the worktree's own
  shim first on `PATH`, and the shim finds the real cargo by skipping every `cargo-shim` folder. Nested cargo
  (nextest's inner `cargo test --no-run`) passes through under `CARGO_SHIM_LOCKED`. `loop.conf` exports a shim for
  loop steps. The stub self-test `tools/test-cargo-shim.sh` went red (shim missing) and then green. It covers the
  default target, the lock, a same-tree no-op, the switch touch and serialisation.
- **(c) `test-support`.** It appears only in `[dev-dependencies]` of `en-app` and `en-editor`, with resolver 3, so a
  release build of `en-app` does not get it. The branch changes no feature. Task 10 was correctly not built: S5
  shows 0 dependency crates after the lints change.
- **(d) fs-write grep.** The line is identical to main's, and it still scans all of `crates/**/*.rs`, including
  `tests/it/`. A manual run of its pattern over the tree is clean. It runs in every tier, including the docs-only
  `none` scope.
- Lints: `[workspace.lints.rust] warnings = "deny"` with `[lints] workspace = true` in all 10 crates. The Task 3
  proof log shows a plain build failing on a deliberate warning.

## Findings

1. **Minor, but must be redone: the S6 wrong-code probe cannot fail, so it proves nothing either way.**
   - **The probe.** `tools/measure-build.sh` S6 appends `pub const MEASURE_PROBE_S6: u32 = v;` plus a test
     `assert_eq!(MEASURE_PROBE_S6, v)` to each worktree, using the same `v` twice (`printf ... "$v" "$v"`). If B ran
     A's stale binary, it would assert 1 == 1 and pass. The script would still print "B saw B's constant (safe)".
   - **Unproven claims.** These rest on no evidence:
     - the S6 rows in `2026-11-24-baseline.md` and `2026-11-24-after.md`;
     - after.md's line "also true at baseline, so the shim is a guard, not a measured fix";
     - issue #302's "S6 baseline did not reproduce wrong-code build";
     - the shim acceptance of Task 2 against real cargo ("a one-line change in a worktree is seen by that worktree's
       tests and not by main's").
   - **The shim run.** `measure-build.sh` never puts `tools/cargo-shim` on `PATH`, so the "after" S6 probably did not
     run through the shim at all.
   - **The plan.** Task 2 asked for the plan's findings (lines 42-57, "live by construction") to be amended. They
     were not.
   - **Why it does not block.** This is missing proof, not a shown leak. The shim's logic is the reviewed template,
     and the stub self-test exercises it.
   - **Fix:**
     - assert against a value the compiled code cannot carry, e.g. compare `MEASURE_PROBE_S6` with
       `std::env::var("S6_EXPECT")`, read at run time, which the script sets per worktree;
     - or grep the probe's printed value;
     - run S6 once without and once with the shim on `PATH`;
     - record both results in the after table and on #302, then amend the plan's findings.
2. **Minor: `tools/measure-build.sh` bypasses the shim while it builds into the shared folder.** It exports
   `CARGO_TARGET_DIR=~/.cache/emacsnext/target` (line 68) but calls plain `cargo`. That holds for S6's two throwaway
   `/tmp` worktrees too.
   - **The risk.** Run by hand from a worktree, it builds the shared target without the lock and without updating
     the manifest. A later shim build from the manifest's root then touches nothing.
   - **Inside the loop it is covered.** After merge, `loop.conf` puts the shim on `PATH`.
   - **Fix:** prepend `$ROOT/tools/cargo-shim` to `PATH`, as `gate.sh` does. S6's "without shim" run can then strip it
     on purpose.
3. **Minor: the `tools/loop.conf` comment is inaccurate.** It says "this file's own directory is that checkout's
   tools/, so a worktree uses its own copy". The engine sources `$repo/tools/loop.conf` (`step-loop.sh:214`), which is
   main's checkout, so loop steps get main's shim. This is harmless: the shim takes the root from the cwd or
   `--manifest-path`, `gate.sh` prepends the worktree's own shim, and both copies are identical. Reword the comment.
4. **Minor, pre-existing: in `--full`, `corpus()` runs the binary after the lock is gone.** It runs
   `cargo build --release -p en-cli` and then `$CARGO_TARGET_DIR/release/en-cli`, after the shim's lock is released.
   Another worktree's release build could replace that binary in the gap. The stage only reads.
   `cargo run --release -p en-cli -- check ...` would keep it under the lock.
5. **Minor, pre-existing: the Windows build has no shim.** `tools/run-windows.sh` builds every worktree into one
   Windows target (`C:\Users\<user>\emacsnext-target`). Nothing on this branch changes that.
6. **Minor: the scoped quick tier depends on every selected package having a lib target.** It runs
   `cargo test -p X --doc`, which errors on a bin-only package. That is true today (noted in 314-review-1), but it
   would fail loudly if a bin-only crate is added. It would not skip anything.
7. **Minor: `docs/dev-loop.md`'s Windows row is out of date.** It still shows 241 s as the warm time. The re-measure
   in after.md is 6.9 s.
