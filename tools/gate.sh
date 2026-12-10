#!/usr/bin/env bash
# gate.sh: the check a task must pass before it lands. Stops at the first failure; each stage's log goes under
# $GATE_LOG_DIR (default .superpowers/gate/<time>), so the caller reads the log, not the whole output.
#
#   tools/gate.sh          the quick tier, per task
#   tools/gate.sh --full   the quick tier, then the slow checks (per plan's last task, or as loop.conf's GATE_FULL_WHEN says)
# Exit 0 passed, 1 a stage failed (its log is named). Written from a template by the tyson skill's init.sh:
# the stages below are what this repo's CLAUDE.md / README / CI say its checks are.
set -uo pipefail
export WAYLAND_DISPLAY=   # GPUI panics on WSLg Wayland
export EMACSNEXT_WRITE_GUARD=1   # org_store::save refuses ~/org and the Windows org folder (also set by .cargo/config.toml)

ROOT=$(git rev-parse --show-toplevel)   # the checkout it runs in, so a worktree gates its own tree
cd "$ROOT" || exit 1
full=0
[[ "${1:-}" == --full ]] && full=1
logs="${GATE_LOG_DIR:-$ROOT/.superpowers/gate/$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$logs"
# What this run tests: HEAD and the working tree's snapshot tree, recorded again at the end (see last-pass-sha below).
start_head="$(git rev-parse HEAD)"; start_tree="$(tools/gate-snapshot.sh)"

stage() {  # <name> <command…>
  local name="$1"; shift
  local t0=$SECONDS
  if "$@" >"$logs/$name.log" 2>&1; then
    echo "$name,$((SECONDS - t0))" >>"$logs/times.csv"
    echo "gate: $name ok ($((SECONDS - t0)) s)"
  else
    echo "$name,$((SECONDS - t0))" >>"$logs/times.csv"
    echo "gate: $name FAILED ($((SECONDS - t0)) s); log: $logs/$name.log" >&2
    tail -n 20 "$logs/$name.log" >&2
    exit 1
  fi
}

# The plan's checks (docs/superpowers/plans/2026-11-17-emacsnext-plan1-core-index.md, Task 1 Step 2).
export PATH="$ROOT/tools/cargo-shim:$PATH"   # one shared build folder, safe across worktrees (tools/cargo-shim/cargo)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/emacsnext/target}"
if [[ ! -f Cargo.toml ]]; then echo "gate: no Cargo.toml yet (Task 1 creates the workspace)" >&2; exit 1; fi
# Pinned Rust (rust-toolchain.toml): fails first, before a build with the wrong compiler.
stage toolchain tools/check-toolchain.sh
# Scope (tools/affected.sh): the quick tier builds and tests only what the change can affect; --full always the whole
# workspace. pkgs is an array (words like "-p" "a"); any doubt in affected.sh already printed --workspace.
if (( full )); then scope="--workspace"; else scope="$(tools/affected.sh)"; fi
[[ -n "$scope" ]] || scope="--workspace"
read -r -a pkgs <<<"$scope"
echo "gate: scope: $scope"
if [[ "$scope" == none ]]; then
  echo "gate: docs-only change: cargo-build and cargo-test skipped"
else
  stage cargo-build cargo build "${pkgs[@]}" --all-targets
  # nextest runs every test binary (profile task, .config/nextest.toml); it does not run doctests, so those run apart.
  tests() { cargo nextest run "${pkgs[@]}" --profile task && cargo test "${pkgs[@]}" --doc; }
  stage cargo-test tests
fi
# The plan's safety boundary: files are written only by the index cache (and lines marked "// gate: allowed").
stage fs-write-grep bash -c '! grep -rnE "fs::write|File::create|File::options|OpenOptions|fs::rename|\\brename\\(|hard_link|create_dir_all|remove_file|remove_dir|fs::copy|symlink\\(|persist\\(|set_permissions|renameat2|MoveFileEx" crates --include=*.rs | grep -v "^crates/org-index/src/cache.rs" | grep -v "^crates/en-app/src/app_data.rs" | grep -v "^crates/org-store/src/atomic.rs" | grep -v "^crates/org-store/src/rename.rs" | grep -v "// gate: allowed"'
# Plan 11: one door for export output. `write_export(` and `write_new(` are spelled only where listed, and
# org-export (once it exists) runs nothing, reads no file and fetches nothing.
export_door() {
  local bad=0
  if grep -rl --include=*.rs 'write_export(' crates | grep -vxE 'crates/org-store/src/export\.rs|crates/org-store/tests/it/export\.rs|crates/en-app/src/export_run\.rs'; then
    echo "write_export( outside the export door's callers"; bad=1
  fi
  if grep -rl --include=*.rs 'write_new(' crates | grep -vxE 'crates/org-store/src/(atomic|export|lib)\.rs'; then
    echo "write_new( outside atomic.rs, export.rs and lib.rs"; bad=1
  fi
  if [[ -d crates/org-export/src ]] && grep -rnE 'std::process|Command::new|std::fs|\bfs::|std::\{[^}]*\bfs\b|std::net|File::open|read_to_string|typst_kit' crates/org-export/src; then
    echo "org-export/src runs, reads or fetches"; bad=1
  fi
  if [[ -f crates/org-export/Cargo.toml ]] && grep -nE 'typst-kit|ureq|reqwest' crates/org-export/Cargo.toml; then
    echo "org-export/Cargo.toml has a fetching dependency"; bad=1
  fi
  return "$bad"
}
stage export-door export_door
# Plan 8: every motion duration, spring and bezier lives in motion/tokens.rs. Literal-millisecond
# durations, `SpringConfig::new(` and bezier literals elsewhere under en-app/src fail (identifiers
# such as `from_millis(FADE_MS)` pass: they come from a token); a genuinely non-motion timer says so
# with `// gate: allowed`.
stage motion-tokens-grep bash -c '! grep -rnE "from_millis\\([0-9]|SpringConfig::new\\(|(^|[^:A-Za-z_])Bezier\\(|const (DURATION_MS|FADE_MS): [a-z0-9]+ = [0-9]" crates/en-app/src --include=*.rs | grep -v "^crates/en-app/src/motion/tokens.rs" | grep -v "// gate: allowed"'
if (( full )); then
  stage toolchain-windows tools/check-toolchain.sh --windows
  # One test at a time (#321, #347): run together on 24 threads the timed tests slowed each other past their budgets.
  stage perf cargo nextest run --release --workspace --profile nightly --run-ignored ignored-only --test-threads 1
  # corpus: en-cli check over the user's real Org folders (read only; a root that does not exist is skipped).
  corpus() {
    cargo build --release -p en-cli || return 1
    local roots=() r
    for r in "$HOME/org" /mnt/c/Users/*/Documents/org; do [[ -d "$r" ]] && roots+=("$r"); done
    if (( ${#roots[@]} == 0 )); then echo "corpus: no root exists, skipped"; return 0; fi
    "$CARGO_TARGET_DIR/release/orgsidian-cli" check "${roots[@]}"
  }
  stage corpus corpus
  # Windows is the target the user runs (Task 11 creates tools/run-windows.sh).
  [[ -x tools/run-windows.sh ]] && stage windows-build tools/run-windows.sh --build
fi
# The next quick gate's base for tools/affected.sh (.superpowers/ is gitignored).
# Only when HEAD and the working-tree snapshot are what they were at the start: what passed is what is recorded.
end_head="$(git rev-parse HEAD)"; end_tree="$(tools/gate-snapshot.sh)"
if [[ -n "$end_tree" && "$end_head" == "$start_head" && "$end_tree" == "$start_tree" ]]; then
  mkdir -p "$ROOT/.superpowers/gate" && printf '%s\n%s\n' "$end_head" "$end_tree" >"$ROOT/.superpowers/gate/last-pass-sha"
else
  echo "gate: HEAD or the working tree changed during the run: base not advanced"
fi
echo "gate: passed ($SECONDS s), logs in $logs"
