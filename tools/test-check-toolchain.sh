#!/usr/bin/env bash
# Self-test for tools/check-toolchain.sh with a fake rustc and a fake cargo.exe in a tempdir.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
fails=0
check() { # <name> <expected exit> <expected output substring> <actual exit> <output>
  if [[ "$4" == "$2" && "$5" == *"$3"* ]]; then echo "ok: $1"; else echo "FAIL: $1 (exit $4, want $2; want '$3' in: $5)"; fails=$((fails + 1)); fi
}
fake() { printf '#!/usr/bin/env bash\necho "%s"\n' "$2" >"$1"; chmod +x "$1"; }
printf '[toolchain]\nchannel = "1.99.1"\n' >"$tmp/rust-toolchain.toml"
export EN_TOOLCHAIN_FILE="$tmp/rust-toolchain.toml"

fake "$tmp/rustc-ok" "rustc 1.99.1 (abc 2026-10-13) (Fedora 1.99.1-2.fc43)"
fake "$tmp/rustc-bad" "rustc 1.98.0 (abc 2026-08-01)"
fake "$tmp/cargo-ok.exe" "cargo 1.99.1 (abc 2026-09-01)"
fake "$tmp/cargo-bad.exe" "cargo 1.97.0 (abc 2026-06-01)"

out=$(RUSTC_CMD="$tmp/rustc-ok" "$ROOT/tools/check-toolchain.sh" 2>&1); check "matching passes" 0 "1.99.1" $? "$out"
out=$(RUSTC_CMD="$tmp/rustc-bad" "$ROOT/tools/check-toolchain.sh" 2>&1); check "differing fails with the fix" 1 "versionlock" $? "$out"
out=$(RUSTC_CMD="$tmp/rustc-ok" EN_CARGO_WIN="$tmp/cargo-ok.exe" "$ROOT/tools/check-toolchain.sh" --windows 2>&1); check "windows matching passes" 0 "1.99.1" $? "$out"
out=$(RUSTC_CMD="$tmp/rustc-ok" EN_CARGO_WIN="$tmp/cargo-bad.exe" "$ROOT/tools/check-toolchain.sh" --windows 2>&1); check "windows mismatch fails with rustup" 1 "rustup" $? "$out"
out=$(RUSTC_CMD="$tmp/rustc-ok" EN_CARGO_WIN="$tmp/none.exe" "$ROOT/tools/check-toolchain.sh" --windows 2>&1); check "windows absent is skipped" 0 "skipped" $? "$out"
(( fails == 0 )) && echo "test-check-toolchain: all passed" || { echo "test-check-toolchain: $fails failed"; exit 1; }
