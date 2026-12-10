#!/usr/bin/env bash
# test-cargo-shim.sh: self-test of tools/cargo-shim/cargo. A stub stands in for the real cargo and every folder is a
# tempdir (fake worktrees, target dir, HOME), so nothing compiles and no real target folder is touched.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SHIM_DIR="$ROOT/tools/cargo-shim"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
fails=0
ok() { echo "ok: $1"; }
bad() { echo "FAIL: $1" >&2; fails=$((fails + 1)); }
check() { local name="$1"; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }

if [[ ! -x "$SHIM_DIR/cargo" ]]; then
  echo "FAIL: $SHIM_DIR/cargo is missing or not executable" >&2
  exit 1
fi

# The fake real cargo: logs its arguments and target dir, simulates a build by stamping a fingerprint unit of package
# "demo", and sleeps STUB_SLEEP seconds when asked.
mkdir -p "$T/bin" "$T/home"
cat >"$T/bin/cargo" <<'STUB'
#!/usr/bin/env bash
echo "args=$* target=${CARGO_TARGET_DIR:-}" >>"${STUB_LOG:?}"
[[ -n "${STUB_SLEEP:-}" ]] && sleep "$STUB_SLEEP"
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
  mkdir -p "$CARGO_TARGET_DIR/debug/.fingerprint/demo-0123abcd"
  touch "$CARGO_TARGET_DIR/debug/.fingerprint/demo-0123abcd/invoked.timestamp"
fi
STUB
chmod +x "$T/bin/cargo"
export STUB_LOG="$T/stub.log"
export HOME="$T/home"
export PATH="$SHIM_DIR:$T/bin:$PATH"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

mkwt() {  # <dir> <lib.rs content>: a fake worktree holding one package
  mkdir -p "$1/src"
  git init -q "$1"
  printf '[package]\nname = "demo"\nversion = "0.0.0"\nedition = "2021"\n' >"$1/Cargo.toml"
  printf '%s\n' "$2" >"$1/src/lib.rs"
  printf 'same\n' >"$1/src/same.rs"
}
mkwt "$T/A" 'pub const X: u32 = 1;'
mkwt "$T/B" 'pub const X: u32 = 2;'
mt() { stat -c %.Y "$1"; }

# (a) default target dir, args passed through
unset CARGO_TARGET_DIR
out=$(cd "$T/A" && cargo build -p demo --release 2>&1)
check "a: default CARGO_TARGET_DIR is ~/.cache/<repo>/target" grep -q "target=$T/home/.cache/A/target\$" "$STUB_LOG"
check "a: args reach the real cargo" grep -q 'args=build -p demo --release ' "$STUB_LOG"

export CARGO_TARGET_DIR="$T/target"

# (d) the lock file
(cd "$T/A" && cargo check >/dev/null 2>&1)
check "d: .cargo-shim.lock exists in the target dir" test -f "$T/target/.cargo-shim.lock"

# (c) same worktree: repeat builds touch nothing
before=$(mt "$T/A/src/lib.rs")
sleep 0.1
(cd "$T/A" && cargo check >/dev/null 2>&1)
check "c: same-worktree repeat build touches nothing" test "$before" = "$(mt "$T/A/src/lib.rs")"

# (c) switch A -> B: B's files are older than the recorded build; the differing one must become newer
touch -d '2000-01-01 00:00:00' "$T/B/src/lib.rs" "$T/B/src/same.rs" "$T/B/Cargo.toml"
unit_ts=$(mt "$T/target/debug/.fingerprint/demo-0123abcd/invoked.timestamp")
(cd "$T/B" && cargo check >/dev/null 2>&1)
newer() { awk -v a="$1" -v b="$2" 'BEGIN { exit !(a + 0 > b + 0) }'; }
check "c: differing file of the entered worktree gets an mtime newer than the recorded build" \
  newer "$(mt "$T/B/src/lib.rs")" "$unit_ts"
check "c: owner is now B" grep -qx "$T/B" "$T/target/.cargo-shim.owner"
b_lib=$(mt "$T/B/src/lib.rs")
sleep 0.1
(cd "$T/B" && cargo check >/dev/null 2>&1)
check "c: B's repeat build touches nothing" test "$b_lib" = "$(mt "$T/B/src/lib.rs")"

# (b) two runs at once serialise
: >"$T/err1"; : >"$T/err2"
(cd "$T/B" && STUB_SLEEP=2 cargo check 2>"$T/err1") &
p1=$!
sleep 0.7
(cd "$T/B" && STUB_SLEEP=0 cargo check 2>"$T/err2")
wait "$p1"
check "b: the second run prints 'waiting'" grep -q waiting "$T/err2"
check "b: the first run does not wait" bash -c '! grep -q waiting "$1"' _ "$T/err1"

if ((fails)); then echo "test-cargo-shim: $fails FAILED" >&2; exit 1; fi
echo "test-cargo-shim: all passed"
