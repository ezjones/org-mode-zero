#!/usr/bin/env bash
# check-toolchain.sh: fail when the Rust in use differs from rust-toolchain.toml's channel.
#   tools/check-toolchain.sh             compare `rustc -V`
#   tools/check-toolchain.sh --windows   also compare Windows `cargo.exe --version`, run from the repo root
# Env: RUSTC_CMD (default rustc), EN_TOOLCHAIN_FILE (default <repo>/rust-toolchain.toml),
#      EN_CARGO_WIN (default as tools/run-windows.sh). A missing cargo.exe is skipped, not a failure.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
file="${EN_TOOLCHAIN_FILE:-$ROOT/rust-toolchain.toml}"
want=$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$file" 2>/dev/null | head -n1)
[[ -n "$want" ]] || { echo "toolchain: no channel in $file" >&2; exit 1; }

have=$(${RUSTC_CMD:-rustc} -V 2>/dev/null | awk '{print $2}')
if [[ "$have" != "$want" ]]; then
  echo "toolchain: rustc is '${have:-missing}', rust-toolchain.toml pins $want." >&2
  echo "  Fix (Linux): install $want and hold it: sudo dnf install rust-$want cargo-$want, then sudo dnf versionlock add rust cargo clippy rustfmt" >&2
  echo "  Fix (Windows): rustup toolchain install $want" >&2
  exit 1
fi
echo "toolchain: rustc $have ok"

if [[ "${1:-}" == --windows ]]; then
  winuser="${EN_WINUSER:-$(powershell.exe -NoProfile -Command '$env:USERNAME' 2>/dev/null | tr -d '\r\n' || true)}"
  winuser="${winuser:-${USER:-}}"
  cargo_win="${EN_CARGO_WIN:-/mnt/c/Users/${winuser}/.cargo/bin/cargo.exe}"
  if [[ ! -x "$cargo_win" ]]; then echo "toolchain: Windows cargo not found at $cargo_win, skipped"; exit 0; fi
  wver=$(cd "$ROOT" && "$cargo_win" --version 2>/dev/null | tr -d '\r' | awk '{print $2}')
  if [[ "$wver" != "$want" ]]; then
    echo "toolchain: Windows cargo is '${wver:-unknown}', rust-toolchain.toml pins $want." >&2
    echo "  Fix (Windows): rustup toolchain install $want (rustup honours rust-toolchain.toml in the repo root)" >&2
    exit 1
  fi
  echo "toolchain: Windows cargo $wver ok"
fi
