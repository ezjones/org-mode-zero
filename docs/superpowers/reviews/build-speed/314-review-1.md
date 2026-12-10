# Review 1: issue #314, Task 11b (affected-crate scope for the quick gate)

Scope: `git diff 447383c..HEAD` (tools/affected.sh, tools/test-affected.sh, tools/gate.sh, CLAUDE.md), the plan's
Task 11b and "Rules for every task". Bar: blocking = a way the gate passes without testing code that changed, or a
break of existing gate behaviour/tests; everything else is a minor.

Checked and sound: `tools/test-affected.sh` passes (23 cases). On a scratch clone of the real workspace,
`affected.sh` gives: org-core edit -> org-core + its 6 dependents; org-fixtures edit -> all 9 crates; a file with a space
-> its crate; a non-ASCII name (git quotes it) -> `--workspace`, also under `docs/`; `.gitattributes` -> `--workspace`;
a file moved between crates -> both crates and their dependents. Real `cargo metadata` dependency `path`s match the
members' manifest dirs exactly, dev-dependencies included (kind `dev`). Every jq/git/cargo failure and empty output
falls back to `--workspace`, inside affected.sh and again in gate.sh. A failing stage `exit 1`s before line 72, so a
failed gate keeps the old base, and that old base is still sound because the diff runs from it to the working tree.
Moving the base forward after a scoped pass is sound as well: a crate outside the set has not changed since a base
where it passed, and no crate it depends on has changed either. No crate test or build reads files outside its own
crate (no `build.rs`; every `include_*!` and `CARGO_MANIFEST_DIR` path stays inside the crate), and no tracked
symlinks exist, so `none` for root `*.md`/`docs/` is safe today. Every crate has a lib target and a `tests/it`, so
`cargo test -p X --doc` and `nextest -p X` do not fail on "no library"/"no tests". The `pkgs` array handling in
gate.sh is correct: it is never empty, and the words split as intended.

## Findings

1. **BLOCKING: last-pass-sha records HEAD even when the tree that passed was dirty, or when HEAD moved during the run.**
   `gate.sh:72` writes `git rev-parse HEAD` at the end. The gate tests the working tree (HEAD plus staged, unstaged and
   untracked files), not HEAD. If a tested dirty edit is later dropped (`git checkout --`, a stash, or a partial
   commit with the rest discarded), the tree goes back to a HEAD state that was never tested, and `affected.sh`
   prints `none` or too small a set. Reproduced on a scratch clone: commit an org-core change, leave an uncommitted
   en-editor edit, pass (sha = HEAD), discard the en-editor edit, and `affected.sh` prints `none`, so the build and
   tests are skipped on an en-editor that never compiled against that org-core. The same hole opens if a commit lands
   in the worktree while the gate runs: HEAD at the end is not what was built. The documented flow is "gate, then
   commit". That flow alone is safe, because the committed files show up in the next diff. The unsafe case is a
   tested dirty change that never reaches HEAD.
   Recommended fix: record the tree that was tested. At the start of the gate, take HEAD and a snapshot of the working
   tree. For the snapshot, use a temp `GIT_INDEX_FILE`: `read-tree HEAD`, then `add -A`, then `write-tree`. Store
   both. At the end, write them only if HEAD and a recomputed snapshot still match, which also covers commits and
   edits made during the run. `affected.sh` checks ancestry on the stored HEAD and diffs against the stored tree.
   `git diff --name-only <tree>` works against the working tree, and paths it over-reports only widen the set.
   A pruned tree object makes `cat-file -e` fail, so it falls back to `--workspace`.
   This also removes a slowdown in today's design. The sha is currently the pre-commit HEAD, so each gate after a
   "gate, then commit" round retests the previous task's crates as well; that is safe, but slower.
   Rejected alternative: write the base only on a clean tree. Under the plan's "gate, then commit" flow the base would
   almost never advance, and the quick tier would drift back toward `--workspace`, against the owner's rule.
   Add a test-affected case for "dirty pass, then discard the dirty edit", expecting the dropped edit's crates
   (not `none`).

## Minors (ledger, not blocking)

2. The plan's acceptance says "a leaf-crate edit (`en-search` alone)", but en-search has dependents. In the real
   workspace an en-search edit selects `-p en-app -p en-cli -p en-search`, which is correct. The real leaves are
   en-app and en-cli. The self-test uses scratch crate `c`. Time the "one-line leaf-crate edit" evidence on en-app,
   en-cli or en-search, and say which one was used.
3. The plan says "`en-cli check` runs when en-cli or anything it depends on is selected". The quick tier has no
   `en-cli check` stage; only `--full`'s corpus runs it, on the whole workspace. Nothing to wire up, but the plan
   text is stale.
4. test-affected.sh does not cover two of the plan's doubt cases: a failing git call and a missing `jq` (a fake `git`
   or a PATH without jq would do it). The code handles both. The last case is a duplicate of "file outside every
   member", and its comment says "in a subfolder" while the file is at the root.
5. A scoped build resolves features for the selected packages only (resolver 3), so a shared dependency can build
   with fewer features under `-p` than under `--workspace`. This does not hide failures in this workspace: every
   member that enables a feature on another member (for example en-app's `org-view/serde`) is a dependent, so it is
   always in the set. It can, however, make the quick tier and `--full` rebuild dependencies against each other in
   the shared target. This is the Task 10 concern, about speed only.
6. The docs-only rule (`^[^/]*\.md$`, `docs/`) is safe only while no crate reads those files. If a future
   `include_str!("../../../docs/...")`, a tracked symlink into `docs/`, or a test reading `CLAUDE.md` would be
   skipped as `none`, the CLAUDE.md scope line could say so.
7. Changes that git does not list stay invisible: ignored files (`target/` matches a dir named `target` at any depth),
   and paths marked `--assume-unchanged` or `--skip-worktree`. This is acceptable, and `--full` covers it before
   landing.
8. Two gates running at once in the same worktree race on last-pass-sha, and the last writer wins. Fix 1(a)'s
   start/end check would also cover this.

## Verdict

CHANGES REQUIRED (finding 1).

## Fix check (finding 1, `git diff 16a7147..HEAD`)

Closed. `gate.sh` takes HEAD and a snapshot of the working tree (`tools/gate-snapshot.sh`: temp index,
`read-tree HEAD`, `add -A`, `write-tree`) at the start. At the end it writes both, only when HEAD and a fresh snapshot
still match. Otherwise it says "base not advanced", and an empty end snapshot also never writes. `affected.sh` diffs
the stored tree against the current snapshot (`diff-tree`). A missing, garbled or unknown tree line, or a failing
snapshot, gives `--workspace`. The reproduced case now selects the dropped edit's crate. The self-test case
"discarded tested dirty edit is not skipped: -p c" passes, and so do the whole `tools/test-affected.sh` and the new
failing-git case. HEAD moving after a pass, with an identical tree (gate, then commit), correctly gives `none`.
Residual minors, not blocking:
- An ignored file that is staged but not in HEAD is left out of the snapshot.
- An edit made and reverted within one run is not seen.

Verdict: APPROVED.
