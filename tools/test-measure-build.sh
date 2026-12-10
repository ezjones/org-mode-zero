#!/usr/bin/env bash
# Self-test for tools/measure-build.sh and the gate's times.csv. No cargo build runs.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
fail=0
check() {  # <name> <condition exit code>
  if [[ "$2" == 0 ]]; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
M=tools/measure-build.sh
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

# --list prints S1..S7 and builds nothing.
out=$("$M" "$tmp/x.md" --list 2>&1); rc=$?
check "list exits 0" $rc
for s in S1 S2 S3 S4 S5 S6 S7; do
  grep -q "^$s " <<<"$out"; check "list has $s" $?
done
[[ ! -e "$tmp/x.md" ]]; check "list writes nothing" $?

# --only parsing.
out=$(MEASURE_SOURCE_ONLY=1 bash -c ". $M; parse_only 'S1,S3'; echo \"\${ONLY[*]}\"" 2>&1)
[[ "$out" == "S1 S3" ]]; check "--only S1,S3 parsed ($out)" $?
out=$(MEASURE_SOURCE_ONLY=1 bash -c ". $M; parse_only ''; echo \"\${ONLY[*]}\"" 2>&1)
[[ "$out" == "S1 S2 S3 S4 S5 S6 S7" ]]; check "empty --only means all ($out)" $?
"$M" "$tmp/x.md" --list --only S1,S3 2>&1 | grep -q '^S1 '; check "list accepts --only" $?
"$M" "$tmp/x.md" --list --only S9 >/dev/null 2>&1; [[ $? != 0 ]]; check "unknown scenario refused" $?

# Compiling-line classifier.
cat >"$tmp/cargo.txt" <<'EOT'
   Compiling libc v0.2.150
   Compiling serde v1.0.190
   Compiling foo v1.0.0 (/path/crates/org-core)
   Compiling en-app v0.1.0 (/path/crates/en-app)
   Compiling gpui v0.2.0 (https://github.com/zed-industries/zed?rev=abc#abc)
    Finished dev profile
EOT
out=$(MEASURE_SOURCE_ONLY=1 bash -c ". $M; classify_compiling $tmp/cargo.txt")
[[ "$out" == "dep=3 ws=2" ]]; check "classifier ($out)" $?

# gate.sh stage() writes times.csv as "stage,seconds".
fn=$(sed -n '/^stage() {/,/^}/p' tools/gate.sh)
logs="$tmp/logs"; mkdir -p "$logs"
bash -c "logs=$logs; $fn; stage alpha true; stage beta sleep 1" >/dev/null 2>&1
[[ -f "$logs/times.csv" ]]; check "times.csv exists" $?
grep -qE '^alpha,[0-9]+$' "$logs/times.csv" && grep -qE '^beta,[0-9]+$' "$logs/times.csv"; check "times.csv format" $?
[[ $(wc -l <"$logs/times.csv") == 2 ]]; check "times.csv two rows" $?
# No dependency on bc (not installed everywhere); timing uses awk.
! grep -qE '(^|[^[:alnum:]_])bc([^[:alnum:]_]|$)' tools/measure-build.sh; check "measure-build.sh does not use bc" $?

# --extras: listed, runs no scenarios, extras block is a function.
"$M" "$tmp/x.md" --list 2>&1 | grep -q -- '--extras'; check "list mentions --extras" $?
out=$("$M" "$tmp/x.md" --extras --list 2>&1); rc=$?
[[ $rc == 0 ]] && ! grep -q '^S[0-9] ' <<<"$out" && grep -q 'extras' <<<"$out"; check "--extras --list accepted, no scenarios" $?
grep -q '^run_extras() {' tools/measure-build.sh; check "extras block is a function" $?
"$M" "$tmp/x.md" --extras --only S1 >/dev/null 2>&1; [[ $? != 0 ]]; check "--extras with --only refused" $?

# bump_run under set -u: no unbound variable, file restored, also when the run dies (EXIT trap sees locals gone).
fn=$(sed -n '/^bump_run() {/,/^}/p' tools/measure-build.sh)
probe="$tmp/probe.rs"; printf 'fn a() {}\n' >"$probe"; cp "$probe" "$tmp/probe.orig"
bash -c "set -u; work=$tmp; run() { :; }; BUILD=(true); TEST=(true); $fn; bump_run S9 $probe" >"$tmp/bump.log" 2>&1; rc=$?
check "bump_run runs under set -u ($(head -c 80 "$tmp/bump.log"))" $rc
cmp -s "$probe" "$tmp/probe.orig"; check "bump_run restores the file" $?
bash -c "set -u; work=$tmp; run() { exit 3; }; BUILD=(true); TEST=(true); $fn; bump_run S9 $probe" >"$tmp/bump2.log" 2>&1
cmp -s "$probe" "$tmp/probe.orig" && ! grep -q unbound "$tmp/bump2.log"; check "bump_run restores the file when the run dies" $?
exit $fail
