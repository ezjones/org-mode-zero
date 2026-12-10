# Plan: build and test speed (build-speed)

Loop label / slug: `build-speed`. Branch `loop/build-speed`, worktree `.worktrees/build-speed`. Approved by the
owner 2026-11-24 (decisions at the end); nothing here has been run. Built from the tyson skill's `rust-build-speed.md` checklist:
measure, then only the items the baseline shows a cost for, then measure again.

**Goal (owner, 2026-11-22, relayed):** "simplify and speed up the iteration process, decrease compiling and
recompiling things too often." Issues #299 (one integration-test binary per crate) and #300 (deny warnings through
workspace lints) already exist on the board with no plan doc; this plan absorbs them as Tasks 4-8 and 3 (D1); they are closed and replaced by this plan's task issues.

**High-risk (HR) tasks:** Task 2 (shared target and worktree safety: a mistake makes a build use another branch's
code) and Tasks 4-7 (test moves that could drop or silently change a test). Task 12 is the one Opus review of the
branch before it lands. Everything else lands on its gate and the coordinator's diff read.

**Targets** (warm shared target, dev PC, no other loop building; to be confirmed or corrected by Task 1's baseline):
- Touching every source file (a checkout, a worktree switch) rebuilds no dependency crate, and a worktree never builds
  another worktree's code.
- After one gate run, a plain `cargo test` or `cargo build` by hand compiles no dependency again.
- The number of test executables drops from about 170 to about 10.
- The quick gate after a one-line change in `org-core` is faster by the amount the baseline shows is recoverable
  (Task 1 sets the number; do not guess one here).

## Findings (read-only, 2026-11-24; the baseline in Task 1 turns "present/missing" into seconds)

| Checklist item | State | Evidence |
|---|---|---|
| 0. Measure script | missing | no `tools/measure-build.sh`; `tools/gate.sh` prints stage seconds but writes no CSV (`tools/gate.sh:21-27`) |
| 1. Shared target + shim, safe across worktrees | **missing, risk live** | no `tools/cargo-shim/`; `CARGO_TARGET_DIR` is set only inside `tools/gate.sh:33` (default `~/.cache/emacsnext/target`, 97 GB debug + 28 GB release). `tools/loop.conf:41` `SHARED_TARGET` only tells the sweep where it is. See "The shared-target risk" below |
| 2. Path deps outside the workspace | not applicable | root `Cargo.toml` has no `[patch]`; every `path =` dep in `crates/*/Cargo.toml` is a sibling member (`../org-core` etc.); gpui-kit comes from crates.io (`Cargo.toml:5`) |
| 3. Feature unification (gpui-kit `test-support`) | **present, unmeasured** | `crates/en-app/Cargo.toml:31` and `crates/en-editor/Cargo.toml:18` turn on `test-support` only under `[dev-dependencies]`. `cargo tree -e features -i gpui-kit` shows `test-support` reached only through dev edges. The gate builds `--workspace --all-targets` (`gate.sh:35`, dev edges on), a hand `cargo build -p en-app` / `cargo run -p en-app` (no dev edges) builds the gpui stack with another feature set. The release builds (`gate.sh:41,45`, `run-windows.sh:52`) must not carry it, and there is no gate stage that checks that |
| 4. Few test executables | **missing** | 166 `tests/*.rs` files plus 3 `tests/<dir>/` data folders: en-app 81, org-core 32, en-editor 23, org-view 8, org-index 7, en-search 5, en-cli 4, org-store 4, en-ext 1, org-fixtures 1. `cargo metadata` agrees (one test target each). Every en-app and en-editor test executable links the whole GPUI stack. About 1,560 `#[test]`-style attributes, 36 `#[ignore]` perf tests (run by `gate.sh:41`) |
| 5. mold | present | `.cargo/config.toml:6` `linker = "tools/cc-mold"` (relative path, resolves per checkout, so worktrees work); `tools/cc-mold` runs `cc -fuse-ld=mold -Wl,--thread-count=4`; `mold` is installed. Not for Windows. No task; Task 1 only records which linker ran |
| 6. nextest, profiles, sized tests | missing | no `.config/nextest.toml`; gate uses `cargo test --workspace` (`gate.sh:36`). `cargo-nextest` is installed. No env-var or cwd mutation in tests (no `set_var` anywhere), so no test groups are expected; `EMACSNEXT_WRITE_GUARD` is only read (`.cargo/config.toml:2`, `gate.sh:11`) |
| 7. Pinned toolchain | missing | no `rust-toolchain.toml`; Linux uses the Fedora `rustc 1.99.1` (no rustup); Windows uses rustup's (`run-windows.sh:9`). The dev PC's `dnf versionlock` is already done (checklist, 2026-11-24) |
| 8. Gate shape | partly | one tier plus `--full` (`gate.sh:39-53`); no fmt, no clippy stage; no scope rule. Not a speed gap yet. Task 1 will show whether build or test dominates |
| 9. Loop habits | missing | `PROJECT_RULES` (`tools/loop.conf:33`) has no "use `cargo check -p`" rule; no `docs/dev-loop.md` |
| RUSTFLAGS in the cache key | **present** | `gate.sh:34` and `run-windows.sh:52` export `RUSTFLAGS="-D warnings"`; hand builds do not. RUSTFLAGS is in every crate's fingerprint, dependencies included, so gate and hand builds never share dependency output. Issue #300 |
| `[profile.dev.package."*"] opt-level = 3` | present, unknown why | `Cargo.toml:9-10`. Every dependency (about 1,000 with GPUI) compiles at opt-level 3 in dev, which makes any cold or invalidated dependency build slow and the debug folder large. Probably deliberate (debug-speed GPUI and parser tests). See D4 |
| Windows target folder | present | `run-windows.sh:12` builds into a fixed folder outside the repo with `--release` only; no Windows test build, so no double gpui build there (unlike a plan that has `windows-test`) |
| Sweep safety | missing | the sweep skips a shared target only while a shim's `.cargo-shim.lock` is held (tyson `engine/sweep.sh`); with no shim the lock does not exist, so the sweep can run while a gate builds |

### The shared-target risk (plain answer)

**It is live by construction, and has not bitten yet only because no second checkout has been building.**
- `~/.cache/emacsnext/target` is shared through `CARGO_TARGET_DIR`, which only `tools/gate.sh` sets. Nothing records
  which worktree built last and nothing touches sources on a switch.
- Cargo names a workspace crate by its path relative to the workspace root, so `.worktrees/<label>/crates/org-core`
  and the main checkout's `crates/org-core` map to the same fingerprint. Fingerprints for path crates are decided by
  file modification time. A worktree whose files are older than the last build's recorded start can be judged fresh and
  linked against another branch's compiled output: a green gate that tested the wrong code.
- Today `git worktree list` shows only the main checkout and `PROGRESS.md` says no loop is running. The loop creates
  `.worktrees/<label>` per plan (`tools/loop.conf:17`), and a step's gate, the owner's hand builds in `main`, and a
  second plan's loop all point at the same target. The first time two of them build, it is live.
- Also: a hand `cargo` inside a worktree, without the gate, builds into that worktree's own `target/` (a full cold
  GPUI build), because the variable is not exported anywhere else.
- This is a claim from how cargo works and the rcatalog experience, not yet reproduced here. Task 2 reproduces it
  first (red), then fixes it.

## Rules for every task

- **Measure before and after** with `tools/measure-build.sh` (Task 1). Numbers go in the issue, with the output of
  `pgrep -af '[c]argo'` and the load average beside them. Measuring tasks (1, 3, 4-8 timings, 11) run only while no
  other loop is building.
- **Never `cargo clean`.** Never delete the shared target or any other target folder; only the engine's sweep trims.
- **Test counts:** every task that moves, merges or re-runs tests records the count before and after, with the same
  command: `cargo test --workspace -- --list 2>/dev/null | grep -c ': test$'` plus the doctest count from
  `cargo test --workspace --doc -- --list`, and the `#[ignore]` count (`... --ignored --list`). Before equals after, or
  the task stops and explains.
- **Safety boundary of this plan:** the quick tier keeps proving what it proves today. No test is deleted, loosened,
  shrunk or newly ignored. `tools/gate.sh` passes. Writers stay confined to the files named in `CLAUDE.md` and every
  test write keeps its `// gate: allowed` on its own line.
- **Test-first evidence** for each guard script or gate stage: a self-test or throwaway case that fails first (red),
  then passes (green), pasted in the issue.
- **No real names in committed files:** no hostnames, usernames, home paths. Write `~`, `<repo>`, `<win-target>`. The
  Windows target folder in `run-windows.sh` already derives its name from env vars; keep it that way.
- **Size:** each task fits about 30 turns. Where it may not, the task says where to stop and hand on.
- Implementers use `cargo check -p <crate>` while editing and finish with `tools/gate.sh` once.

## Task 1: The measuring script and the baseline

- `tools/measure-build.sh <out.md> [--list]` runs fixed scenarios in the current checkout and writes a table and a
  CSV. Each run records: wall seconds, the count of `Compiling` lines, which crates they were (the dependency count
  and the workspace-crate count separately), `pgrep -af '[c]argo'`, and the load average.
  - **S1** no-op `cargo build --workspace --all-targets`.
  - **S2** one-line code change (bump a `const`) in `crates/org-core/src/lib.rs`, then the gate's build and test
    stages; restore, rebuild unmeasured, run twice.
  - **S3 churn:** `touch` every file under `crates/` (content unchanged), then S1. The count of **dependency** crates
    recompiled must be 0.
  - **S4** the same S2 change in `crates/en-app/src`.
  - **S5 flag mismatch:** after a gate build, a plain `cargo build -p en-app` and a plain `cargo test -p org-core --no-run`
    with no env set. Count dependency crates compiled (proves or disproves RUSTFLAGS and feature-set splits).
  - **S6 wrong-code proof (the shared-target risk):** two throwaway worktrees with a different one-line change in
    `org-core`; build A, then B with an older mtime on its files, then run a test that returns the constant; report
    whether B saw B's constant. Written so it never touches `main`'s tree and removes its own worktrees.
  - **S7 Windows:** `tools/run-windows.sh --build` timed, if Windows cargo is present; skipped otherwise.
  - Gate stage times from `.superpowers/gate/<time>/*.log` (the script reads the `gate: <stage> ok (N s)` lines; add a
    `times.csv` write to `gate.sh` stage() as part of this task).
  - Test stage: wall time and the 10 slowest tests (`cargo nextest run --workspace` once, only to read times; no
    config needed).
  - Link time: record which linker ran (`readelf -p .comment` on one test executable) and the link time of one en-app
    test binary.
- The disk cost: `du -sh` of `deps/` before and after (count of test executables over 100 MB).
- `--list` prints the scenarios without building.
- Acceptance: the table is committed as `docs/superpowers/reviews/build-speed/2026-11-24-baseline.md`; it ends with a
  "what to do" line per later task (Tasks 3-9 go ahead only where the baseline shows a cost; the issue says which are
  dropped and why); `--list` works; S1 and S3 rows are shown in the issue; `tools/gate.sh` passes.
- Size: if S6 or S7 are not working by turn 20, commit what runs, mark them "not run" in the table, and leave the rest
  to a continuation step.

## Task 2: One shared build folder, safe across worktrees (HR)

- Needs Task 1's S6 (its red result is the proof).
- Add `tools/cargo-shim/cargo` from the tyson skill's `templates/rust/cargo-shim/cargo`, unchanged except for the repo
  name. It sets `CARGO_TARGET_DIR` to `~/.cache/emacsnext/target`, holds one flock for the whole cargo run, records
  the last worktree to build, and touches a different worktree's sources before it builds.
- `tools/loop.conf`: export the shim first on `PATH`, as rcatalog's `loop.conf` does; keep `SHARED_TARGET`. `tools/gate.sh`
  puts `tools/cargo-shim` first on `PATH` itself (hand-run gates), and keeps its own default `CARGO_TARGET_DIR` line.
  `CLAUDE.md`'s "Gate" section gets one line: a manual build is `PATH=$PWD/tools/cargo-shim:$PATH cargo ...`.
- The sweep then sees `.cargo-shim.lock` and skips the target while a build runs (confirm in the sweep's log).
- Proof, red first: S6 without the shim shows (or fails to show; say which) B built against A's code; with the shim B
  sees B's constant. If S6 cannot reproduce the wrong-code build, say so in the issue; the shim stays (the risk is
  still structural) but the claim in this plan's findings is amended.
- Second proof: two shim builds started at once serialise (the second prints its "waiting" line).
- Acceptance: S3 still shows 0 dependency crates recompiled after a touch of a worktree; a one-line change in a
  worktree is seen by that worktree's tests and not by `main`'s; `tools/gate.sh` passes from both a worktree and `main`.
- HR because a mistake here makes a gate pass on code that is not the branch's.

## Task 3: Deny warnings through workspace lints, not RUSTFLAGS (issue #300)

- Applies only if S5 shows dependency crates recompiling between a gate build and a plain build (expected: yes).
- `[workspace.lints.rust] warnings = "deny"` in the root `Cargo.toml`; `[lints] workspace = true` in all ten crates.
  Drop the `RUSTFLAGS` export from `tools/gate.sh:34` and `tools/run-windows.sh:52`. Update `CLAUDE.md`'s two
  `RUSTFLAGS="-D warnings"` lines: the rule "warnings are errors" stays, the mechanism changes.
- Proof: a deliberate unused variable fails a plain `cargo build` with no env set (show it, revert it). After one gate
  run, a plain `cargo test -p org-core` compiles no dependency (cargo's output shows only workspace crates).
- Check that `cargo doc` and `clippy` (if added later) still deny; list any lint that `warnings = "deny"` does not
  cover that `-D warnings` did (doc lints, rustdoc) and say whether it matters.
- Acceptance: S5 is re-run and shows 0 dependency crates compiled; `tools/gate.sh --full` passes (it builds the
  release corpus and the Windows build).

## Task 4: One test binary for the small crates (HR)

- Crates: `en-cli` (4), `en-ext` (1), `en-search` (5), `org-fixtures` (1), `org-store` (4), `org-view` (8). 23 files.
- Per crate: `tests/*.rs` becomes `tests/it/main.rs` with one `mod <name>;` per old file (files move to
  `tests/it/<name>.rs`, `git mv`, so history follows). Shared helpers become a `mod`. Every test keeps its name and
  assertions.
- Watch for: `include_str!` / `include_bytes!` / `CARGO_MANIFEST_DIR`-relative paths that change with the extra
  directory level; `mod` name clashes; two files each defining `fn main` or a `static`; tests that assumed a process of
  their own (cwd changes, env, a global): there are no `set_var` calls today, so list any that grep finds and
  serialise them with a mutex, never drop them. The `org-store` tests assert `EMACSNEXT_WRITE_GUARD=1`
  (`crates/org-store/tests/rename.rs:82`, `store.rs:131`): keep that.
- The gate's fs-write grep (`gate.sh:38`) still sees every writing line, and `// gate: allowed` lines stay on their lines.
- Acceptance: test counts before and after are equal (normal, ignored, doc), pasted per crate; the name list of the
  tests (`-- --list`) differs only by the `it::<file>::` prefix (diff the two lists with the prefix stripped, empty);
  `tools/gate.sh` passes.

## Task 5: One test binary for org-core and org-index (HR)

- `org-core` (32 files plus the `tests/golden` data folders) and `org-index` (7 files plus `tests/golden`).
- Same recipe and checks as Task 4. Golden folders are data, not modules: leave them where they are and make sure the
  path used to find them (`CARGO_MANIFEST_DIR/tests/golden/...`) still resolves. The goldens come from Emacs, so a
  missing file must fail, never skip: confirm by running one case with a golden temporarily renamed (red) and restoring
  it.
- Acceptance: as Task 4, plus the golden-case count (files read per golden test) before and after is equal;
  `tools/gate.sh` passes.

## Task 6: One test binary for en-editor (HR)

- `en-editor` (23 files). They use `#[gpui_kit::test]`, so also check that no test relies on GPUI's global app state
  surviving or being fresh between files: the macro builds its own context per test, but list any test that reads a
  process-wide global, and serialise those.
- Same recipe and checks as Task 4. Link time of the merged binary and `deps/` size before and after in the issue.
- Acceptance: as Task 4; `tools/gate.sh` passes.

## Task 7: One test binary for en-app, first half (HR)

- `crates/en-app/tests/`: 81 files, split into two tasks by file name (a to the middle of the alphabet here, the rest
  in Task 8) so each fits 30 turns. This task creates `tests/it/main.rs`, moves the first 40 files and any shared
  helpers; the remaining files stay as they are and still build.
- While both layouts exist, record the count after this task as well as at the end (equal to the baseline both times).
- Same recipe, watch-list and checks as Tasks 4 and 6. These tests open GPUI windows headlessly and set
  `WAYLAND_DISPLAY=` in the gate; the merged binary must still pass with the gate's environment.
- Acceptance: as Task 4.

## Task 8: One test binary for en-app, second half (HR)

- Moves the last 41 files into `tests/it/`. When done, `crates/en-app/tests/` holds only `it/` and data folders.
- Acceptance: as Task 4 for the whole crate; `cargo metadata` shows exactly one `test` target per crate (the plan's
  target of about 10 executables, counting `en-app`'s and `en-cli`'s binaries separately); `deps/` executables over
  100 MB are counted and the number is in the issue; `tools/gate.sh` passes.

## Task 9: nextest, two profiles (conditional on the baseline's test stage)

- Goes ahead only if Task 1's test stage shows more than about 30 s of wall time, or the slowest-10 list shows a tail
  that thread count or a slow-timeout would help.
- `.config/nextest.toml` with `task` (the quick gate) and `nightly` (everything, including `#[ignore]` perf tests
  in release for `--full`). Measure threads at 8, 16 and 24 and take the fastest with no failure and no memory
  pressure (the machine has 32 cores; `~/.cargo/config.toml` already caps cargo at 16 jobs); `slow-timeout` at about 5x
  the slowest test. Do not put env in `[profile.X.env]` (nextest ignores it).
- The gate's test stage becomes `cargo nextest run --workspace --profile task` plus `cargo test --workspace --doc`
  (nextest does not run doctests). `--full`'s perf stage becomes the nextest equivalent of `--ignored` in release.
- Acceptance: the list of tests that ran (`cargo nextest list --workspace`) equals the `cargo test -- --list` list from
  Task 8 (diff empty); doctest count equal; the `task` profile runs the same tests as today, and no test is skipped by
  a filter; test-stage wall time before and after is in the issue; `tools/gate.sh` passes.
- If a task-profile test needs a different size (to be done only with the owner's say): out of scope here.

## Task 10: One feature set for dev (conditional on S5)

- Goes ahead only if Task 1's S5 (after Task 3 has removed the RUSTFLAGS split) still shows gpui crates
  recompiling between the gate's build and a plain `cargo build -p en-app` / `cargo run -p en-app`.
- Fix the smallest way that gives gpui-kit one feature set in every dev profile build (for example turn
  `test-support` on in a single place that dev builds, the gate and `cargo run` all reach, without making it reachable
  from a release build). `en-app` ships to the owner, so a release must not carry it.
- Add a gate stage that fails when `cargo tree -e features -p en-app --release -i gpui-kit` shows `test-support`
  (self-test: a throwaway edit that adds it fails the stage; red first).
- Acceptance: after one gate run, `cargo build -p en-app` compiles 0 gpui-stack crates (show cargo's output); the new
  stage passes; `tools/gate.sh --full` passes.
- HR in spirit (it changes what gets shipped); covered by Task 12's review.

## Task 11: Pinned toolchain

- `rust-toolchain.toml` with `channel = "1.99.1"` (the version Linux has today) and the clippy and rustfmt
  components. Fedora's rustc ignores the file; Windows rustup honours it (the first Windows build after this
  installs it: allow the step the time).
- A first gate stage `toolchain` that fails when `rustc -V` differs from the file's channel, with a message naming the
  fix (versionlock or rustup), and a self-test with a fake `rustc`. In `--full`, also compare the Windows `cargo.exe
  --version` run from the repo root.
- Owner wait, not blocking: confirm `dnf versionlock` is held for `rust cargo clippy rustfmt` (done on the dev PC
  2026-11-24 per the checklist).
- Acceptance: `tools/gate.sh` passes; the Windows version printed is 1.99.1.

## Task 11b: Build and test only the crates a change can affect (HR; owner, 2026-11-24: unconditional)

- The owner's rule: a small change must not rebuild and retest the whole workspace in the quick gate. Spec: item 10 of
  the loop skill's Rust build-speed checklist (`~/.claude/skills/tyson/rust-build-speed.md`); its template
  `templates/rust/affected.sh` and `templates/rust/test-affected.sh` are the starting point. Runs after Task 2 (the
  shim) and the test merges, so the package set maps onto the final test binaries.
- `tools/affected.sh` prints the quick tier's package args: `-p ...` (the changed workspace packages plus every
  workspace package that depends on them, dev-dependencies included), `--workspace`, or `none` (docs-only: build and
  test stages skipped with a line saying so). Base: `.superpowers/gate/last-pass-sha`, written when the gate passes;
  changed = committed since the base, staged, unstaged, untracked.
- `--workspace` on any doubt: no, unknown or non-ancestor base; a changed non-doc file outside every member (root
  `Cargo.toml`, `Cargo.lock`, `.cargo/`, `rust-toolchain.toml`, `.config/nextest.toml`, `tools/`, CI files); a failing
  git or `cargo metadata` call. Test data folders under a crate's `tests/` belong to that crate.
- The quick tier's build, test and `en-cli check` stages take the set (`en-cli check` runs when `en-cli` or anything it
  depends on is selected); `--full` always runs the whole workspace.
- Acceptance (test first): `tools/test-affected.sh` covers each doubt case, a dependent-crate case (an `org-core` edit
  selects every crate depending on it), a leaf-crate edit (`en-search` alone), docs-only and an untracked file; the
  quick gate after a one-line leaf-crate edit and after a docs-only edit, timed before and after.

## Task 12: Measure after, the loop rules, and the one review

- Re-run `tools/measure-build.sh` with every scenario; table committed as
  `docs/superpowers/reviews/build-speed/2026-11-24-after.md`, side by side with the baseline and against the targets.
- `tools/loop.conf` `PROJECT_RULES`: implementers use `cargo check -p <crate>` and `cargo nextest run -p <crate> -E
  'test(<name>)'` (if Task 9 ran) while editing; the coordinator runs the gate once. Say that loop.conf is read from
  `main`, so the rule applies once the branch has landed.
- `docs/dev-loop.md`: the layers (check, test one crate, gate quick, gate full, Windows build) with their warm times
  from the after table, and `PATH=$PWD/tools/cargo-shim:$PATH` for manual builds.
- `tools/gate.sh --full` passes, and it is the last task of the plan, so the full tier runs here.
- One Opus review of the whole branch, with the bar stated up front: blocking = a test dropped or weakened, a build
  that can use another branch's code, a release build that carries `test-support`, a loosened safety grep; everything
  else is a ledgered minor. The reviewer reads `git diff main...HEAD`, the test-count evidence from Tasks 4-9, and
  S6's result.

## Owner decisions

All decided by the owner, 2026-11-24 (yes to every recommendation):

1. **D1: Fold the open issues #299 and #300 into this plan.** Owner, 2026-11-24: yes. The plan splits #299 into Tasks
   4-8 (166 files is too big for one step) and keeps #300 as Task 3, with the baseline and the shim first. #299 and
   #300 are closed as superseded and the plan's tasks are filed as new "Build speed: Task N: ..." issues.
2. **D2: Build the shim (Task 2) now,** even though no second worktree builds today. Owner, 2026-11-24: yes. The risk
   is structural and the cost of being wrong is a gate that tests the wrong code.
3. **D3: The baseline decides the conditional tasks** (3, 9 and 10: lints, nextest, one feature set). Owner,
   2026-11-24: yes. They run only where Task 1 shows a cost.
4. **D4: Leave `[profile.dev.package."*"] opt-level = 3` alone.** Owner, 2026-11-24: yes. Reconsidering it would be a
   separate measured task (cold build and test time with it at 0 and 1), not part of this plan.
5. **D5: Pin Rust `1.99.1`** (what Linux has today) with a gate stage (Task 11). Owner, 2026-11-24: yes.
6. **D6: Order.** This plan runs before other emacsnext work. Owner, 2026-11-24: yes.
7. **D7: The full gate for the last task stays on the dev PC** (`tools/loop.conf` already does; the perf budgets are
   valid only there). Owner, 2026-11-24: yes.
8. **D8: No fmt or clippy stages in this plan.** Owner, 2026-11-24: yes. A separate issue, "Gate: add fmt and clippy
   stages", carries it.
