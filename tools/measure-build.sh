#!/usr/bin/env bash
# measure-build.sh <out.md> [--list] [--only S1,S3] [--extras]: fixed build-speed scenarios in the current checkout.
# Writes <out.md> (table) and <out>.csv; the CSV is appended to, so scenarios can run in pieces (--only) and the
# table is rebuilt from the CSV. --extras runs only the extras block (no scenarios); the full run does both. Never cleans or deletes a target folder. Scenarios:
SCENARIOS=(
  "S1 no-op: cargo build --workspace --all-targets"
  "S2 one-line change in org-core, then the gate's build and test stages (2 runs)"
  "S3 churn: touch every file under crates/ (content unchanged), then S1; dependency crates recompiled must be 0"
  "S4 the S2 change in crates/en-app/src (2 runs)"
  "S5 flag mismatch: after a gate build, plain cargo build -p en-app and cargo test -p org-core --no-run, no env"
  "S6 wrong-code proof: two throwaway worktrees, shared target, B has older mtimes; does B see B's constant"
  "S7 Windows: tools/run-windows.sh --build timed (skipped when Windows cargo is absent)"
)
ALL=(S1 S2 S3 S4 S5 S6 S7)
ONLY=()

parse_only() {  # <comma list or empty> -> ONLY
  ONLY=()
  if [[ -z "${1:-}" ]]; then ONLY=("${ALL[@]}"); return 0; fi
  local s a ok
  IFS=, read -ra req <<<"$1"
  for s in "${req[@]}"; do
    ok=0; for a in "${ALL[@]}"; do [[ "$a" == "$s" ]] && ok=1; done
    (( ok )) || { echo "unknown scenario: $s" >&2; return 1; }
  done
  for a in "${ALL[@]}"; do for s in "${req[@]}"; do [[ "$a" == "$s" ]] && ONLY+=("$a"); done; done
  return 0
}

classify_compiling() {  # <cargo output file> -> "dep=N ws=M" (a Compiling line with a "(/path)" is a workspace crate)
  local dep ws
  ws=$(grep -cE '^ *Compiling .* \(/' "$1")
  dep=$(grep -E '^ *Compiling ' "$1" | grep -vcE ' \(/')
  echo "dep=$dep ws=$ws"
}

[[ -n "${MEASURE_SOURCE_ONLY:-}" ]] && return 0 2>/dev/null

set -uo pipefail
out="" list=0 only="" want_extras=0
while (( $# )); do
  case "$1" in
    --list) list=1 ;;
    --only) shift; only="${1:-}" ;;
    --extras) want_extras=1 ;;
    --only=*) only="${1#--only=}" ;;
    *) out="$1" ;;
  esac
  shift
done
parse_only "$only" || exit 2
if (( want_extras )); then
  [[ -z "$only" ]] || { echo "--extras runs no scenarios; do not combine with --only" >&2; exit 2; }
  ONLY=()
fi
if (( list )); then
  for line in "${SCENARIOS[@]}"; do
    id=${line%% *}
    for o in "${ONLY[@]}"; do [[ $o == "$id" ]] && echo "$line"; done
  done
  echo "extras (with the full run, or alone with --extras): gate stage times, nextest slowest 10, linker, link-time estimate, deps/ size"
  exit 0
fi
[[ -n "$out" ]] || { echo "usage: $0 <out.md> [--list] [--only S1,S3] [--extras]" >&2; exit 2; }

ROOT=$(git rev-parse --show-toplevel); cd "$ROOT" || exit 1
export WAYLAND_DISPLAY= EMACSNEXT_WRITE_GUARD=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/emacsnext/target}"
csv="${out%.md}.csv"; extras="${out%.md}.extras.txt"
work=$(mktemp -d); touch "$extras"
[[ -f "$csv" ]] || echo 'scenario,run,wall_s,deps_compiled,ws_compiled,load,pgrep' >"$csv"
scrub() { sed -e "s#$HOME#~#g" -e "s#$ROOT#<repo>#g"; }
LASTLOG=""

wait_quiet() {  # wait up to 20 min for no other cargo build
  local i
  for ((i = 0; i < 120; i++)); do
    pgrep -a -x 'cargo|rustc' >/dev/null || return 0
    sleep 10
  done
  echo "WARNING: another cargo was still running after 20 min; timing is not clean" >&2
  return 1
}

# run <scenario> <run> <env-mode: gate|plain> <cmd...>: waits for quiet, times it, appends a CSV row.
run() {
  local sc="$1" rn="$2" mode="$3"; shift 3
  local clean=ok log="$work/$sc-$rn.log" t0 secs cls pg load
  wait_quiet || clean="not-quiet"
  pg=$(pgrep -a -x 'cargo|rustc' | scrub | tr '\n' '|' | tr ',' ';'); [[ -n "$pg" ]] || pg=none
  load=$(cut -d' ' -f1-3 /proc/loadavg)
  t0=$(date +%s.%N)
  env -u RUSTFLAGS "$@" >"$log" 2>&1   # gate and plain are one config now (warnings are denied by workspace lints)
  local rc=$?
  secs=$(awk -v a="$(date +%s.%N)" -v b="$t0" 'BEGIN{printf "%.1f", a-b}')
  cls=$(classify_compiling "$log")
  local dep=${cls#dep=}; dep=${dep%% *}; local ws=${cls##*ws=}
  printf '%s,%s,%.1f,%s,%s,%s,"%s%s%s"\n' "$sc" "$rn" "$secs" "$dep" "$ws" "$load" "$pg" \
    "$([[ $clean == ok ]] || echo ' [not-quiet]')" "$([[ $rc == 0 ]] || echo ' [FAILED rc='$rc']')" >>"$csv"
  echo "$sc/$rn: ${secs}s dep=$dep ws=$ws rc=$rc"
  LASTLOG="$log"
}

BUILD=(cargo build --workspace --all-targets)
TEST=(cargo test --workspace)

# bump_run <scenario> <file>: change the file by one appended const line, run build+test twice, always restore.
bump_run() {
  local sc="$1" f="$2" bak n
  bak="$work/$sc.bak"
  cp "$f" "$bak"
  trap "cp '$bak' '$f'" EXIT INT TERM   # expanded now: the locals are gone when the trap fires
  for n in 1 2; do
    printf '\npub const MEASURE_PROBE_%s: u32 = %s;\n' "$sc" "$n$RANDOM" >>"$f"
    run "$sc" "$n-build" gate "${BUILD[@]}"
    run "$sc" "$n-test" gate "${TEST[@]}"
    cp "$bak" "$f"
  done
  trap - EXIT INT TERM
  cp "$bak" "$f"
  "${BUILD[@]}" >/dev/null 2>&1   # rebuild unmeasured after restoring
}

en_app_file() { for f in crates/en-app/src/lib.rs crates/en-app/src/main.rs; do [[ -f $f ]] && { echo $f; return; }; done; }

sel() { local o; for o in "${ONLY[@]}"; do [[ $o == "$1" ]] && return 0; done; return 1; }

if sel S1; then
  "${BUILD[@]}" >/dev/null 2>&1   # warm, unmeasured
  run S1 1 gate "${BUILD[@]}"
fi
if sel S2; then bump_run S2 crates/org-core/src/lib.rs; fi
if sel S3; then
  "${BUILD[@]}" >/dev/null 2>&1
  find crates -type f -exec touch {} +
  run S3 1 gate "${BUILD[@]}"
fi
if sel S4; then bump_run S4 "$(en_app_file)"; fi
if sel S5; then
  "${BUILD[@]}" >/dev/null 2>&1
  run S5 build-en-app plain cargo build -p en-app
  run S5 test-org-core plain cargo test -p org-core --no-run
fi
if sel S6; then
  wt="$work/wt"; mkdir -p "$wt"
  cleanup6() { git worktree remove --force "$wt/A" 2>/dev/null; git worktree remove --force "$wt/B" 2>/dev/null; git worktree prune; }
  trap cleanup6 EXIT INT TERM
  res="not run"
  if git worktree add -q --detach "$wt/A" HEAD && git worktree add -q --detach "$wt/B" HEAD; then
    for w in A B; do
      v=1; [[ $w == B ]] && v=2
      printf '\npub const MEASURE_PROBE_S6: u32 = %s;\n#[cfg(test)]\n#[test]\nfn measure_probe_s6() {\n    assert_eq!(MEASURE_PROBE_S6, %s);\n}\n' "$v" "$v" >>"$wt/$w/crates/org-core/src/lib.rs"
    done
    wait_quiet
    (cd "$wt/A" && cargo test -p org-core --no-run >"$work/s6a.log" 2>&1)
    find "$wt/B/crates" -type f -exec touch -d '2 hours ago' {} +   # B older than A's artifacts
    (cd "$wt/B" && cargo test -p org-core measure_probe_s6 >"$work/s6b.log" 2>&1) && res="B saw B's constant (safe)" \
      || res="B did NOT see B's constant (WRONG CODE RAN)"
  fi
  cleanup6; trap - EXIT INT TERM
  echo "S6: $res" | tee -a "$extras"
fi
if sel S7; then
  if [[ -x tools/run-windows.sh ]] && { command -v powershell.exe >/dev/null 2>&1; }; then
    run S7 1 gate tools/run-windows.sh --build
  else
    echo "S7: not run (no Windows cargo reachable)" | tee -a "$extras"
  fi
fi

run_extras() {
  {
    echo "== gate stage times (latest .superpowers/gate/*/times.csv)"
    last=$(ls -d .superpowers/gate/*/ 2>/dev/null | tail -1)
    if [[ -n "$last" && -f "$last/times.csv" ]]; then cat "$last/times.csv"; else echo "none yet (run tools/gate.sh)"; fi
    echo "== nextest slowest 10"
    if cargo nextest --version >/dev/null 2>&1; then
      wait_quiet
      cargo nextest run --workspace --no-fail-fast --status-level pass 2>&1 | grep -E '^ *PASS \[' \
        | sed -E 's/^ *PASS \[ *([0-9.]+)s\] */\1 /' | sort -rn | head -10
    else echo "not run (cargo-nextest not installed)"; fi
    echo "== linker"
    exe=$(ls -t "$CARGO_TARGET_DIR"/debug/deps/en_app-* 2>/dev/null | grep -vE '\.(d|rlib|rmeta|so)$' | head -1)
    if [[ -n "$exe" ]] && command -v readelf >/dev/null; then readelf -p .comment "$exe" 2>&1 | head -5; else echo "no en-app test executable found"; fi
    echo "== link time estimate (test --no-run wall minus check --tests wall, after a one-line en-app change)"
    f=$(en_app_file); cp "$f" "$work/link.bak"
    printf '\npub const MEASURE_PROBE_LINK: u32 = %s;\n' "$RANDOM" >>"$f"
    t0=$(date +%s.%N); cargo check -p en-app --tests >/dev/null 2>&1; t1=$(date +%s.%N)
    cargo test -p en-app --no-run >/dev/null 2>&1; t2=$(date +%s.%N)
    cp "$work/link.bak" "$f"
    echo "check $(awk -v a="$t1" -v b="$t0" 'BEGIN{printf "%.1f", a-b}') s; test --no-run $(awk -v a="$t2" -v b="$t1" 'BEGIN{printf "%.1f", a-b}') s (estimate only; the second includes codegen)"
    echo "== deps/ disk"
    du -sh "$CARGO_TARGET_DIR/debug/deps" 2>/dev/null
    echo "test executables over 100 MB: $(find "$CARGO_TARGET_DIR/debug/deps" -maxdepth 1 -type f -perm -u+x -size +100M ! -name '*.so' 2>/dev/null | wc -l)"
  } 2>&1 | scrub >>"$extras"
}
if (( want_extras || ${#ONLY[@]} == ${#ALL[@]} )); then run_extras; fi

{
  echo "# Build speed measurements"
  echo
  echo "| scenario | run | wall s | dependency crates compiled | workspace crates compiled | load (1/5/15) | cargo processes seen |"
  echo "|---|---|---|---|---|---|---|"
  tail -n +2 "$csv" | awk -F, '{ pg=$7; for(i=8;i<=NF;i++) pg=pg","$i; gsub(/"/,"",pg); print "| "$1" | "$2" | "$3" | "$4" | "$5" | "$6" | "pg" |" }'
  echo
  cat "$extras" | sed 's/^== \(.*\)/\n### \1/'
} >"$out"
rm -rf "$work"
echo "wrote $out and $csv"
