#!/usr/bin/env bash
# Build en-cli and en-app with Windows cargo from this WSL tree, or run a built exe.
#   tools/run-windows.sh --build        build both (release); no launch
#   tools/run-windows.sh app [args]     launch orgsidian.exe in Session 1
#   tools/run-windows.sh <en-cli args>  run orgsidian-cli.exe
set -euo pipefail

WINUSER="${EN_WINUSER:-$(powershell.exe -NoProfile -Command '$env:USERNAME' 2>/dev/null | tr -d '\r\n' || true)}"
WINUSER="${WINUSER:-${USER}}"
CARGO_WIN="${EN_CARGO_WIN:-/mnt/c/Users/${WINUSER}/.cargo/bin/cargo.exe}"
WIN_TARGET="${EN_WIN_TARGET:-C:\\Users\\${WINUSER}\\emacsnext-target}"
TARGET=x86_64-pc-windows-msvc
OUT="/mnt/c/Users/${WINUSER}/emacsnext-target/${TARGET}/release"

# Pick the interop socket whose spawned processes land in Session 1. Session 0 is the services session: the
# window would be created and nobody could see it. Neither "oldest" nor "newest" socket identifies Session 1, and
# the inherited WSL_INTEROP goes stale, so probe by spawning a process and asking it for its own session.
session_of() {
  [[ -n "${1:-}" ]] || return 1
  WSL_INTEROP="$1" powershell.exe -NoProfile -Command '(Get-Process -Id $PID).SessionId' \
    2>/dev/null | tr -d '"'"'\r\n'"'"'
}
use_session1() {
  if [[ "$(session_of "${WSL_INTEROP:-}" || true)" != "1" ]]; then
    local sock
    for sock in /run/WSL/*_interop; do
      [[ -S "${sock}" ]] || continue
      if [[ "$(session_of "${sock}" || true)" == "1" ]]; then
        export WSL_INTEROP="${sock}"
        echo "==> WSL_INTEROP -> ${sock} (Session 1)"
        break
      fi
    done
  fi
  [[ "$(session_of "${WSL_INTEROP:-}" || true)" == "1" ]] || {
    echo "!! No interop socket lands in Session 1 -- the window would be invisible." >&2
    echo "   Sockets tried: $(echo /run/WSL/*_interop)" >&2; exit 1; }
}

if [[ "${1:-}" == "--build" ]]; then
  [[ -x "${CARGO_WIN}" ]] || { echo "!! Windows cargo not found at ${CARGO_WIN}" >&2; exit 1; }
  cd "$(dirname "${BASH_SOURCE[0]}")/.."   # workspace root
  # gpui-pre-windows's build.rs needs fxc.exe; pass the newest SDK one if not on PATH.
  if [[ -z "${GPUI_FXC_PATH:-}" ]]; then
    FXC="$(ls -d /mnt/c/Program\ Files\ \(x86\)/Windows\ Kits/10/bin/10.0.*/x64/fxc.exe 2>/dev/null | sort -V | tail -1 || true)"
    if [[ -n "${FXC}" ]]; then
      export GPUI_FXC_PATH="$(wslpath -w "${FXC}")"
      export WSLENV="${WSLENV:+${WSLENV}:}GPUI_FXC_PATH/p"
    fi
  fi
  # No personal paths in the exe: rustc writes the build machine's paths (cargo registry, target folder) into
  # panic messages, and the linker writes the .pdb's full path. Remap the Windows home; name the .pdb by file only.
  # An EN_WIN_TARGET outside the home needs its own prefix here.
  export RUSTFLAGS="${RUSTFLAGS:+${RUSTFLAGS} }--remap-path-prefix=C:\\Users\\${WINUSER}=C:\\build -Clink-arg=/PDBALTPATH:%_PDB%"
  export WSLENV="${WSLENV:+${WSLENV}:}RUSTFLAGS"
  echo "==> building release for ${TARGET} (Windows cargo, WSL sources)"
  "${CARGO_WIN}" build -p en-cli -p en-app --target "${TARGET}" --target-dir "${WIN_TARGET}" --release
  for exe in orgsidian-cli.exe orgsidian.exe; do
    [[ -x "${OUT}/${exe}" ]] || { echo "!! no exe at ${OUT}/${exe}" >&2; exit 1; }
  done
  # Licence notices ship next to the exe.
  mkdir -p "${OUT}/licenses"
  cp -f "$(cd "$(dirname "$0")/.." && pwd)/crates/en-app/licenses/"* "${OUT}/licenses/"
  echo "==> built ${OUT}/orgsidian-cli.exe ${OUT}/orgsidian.exe"
  exit 0
fi

if [[ "${1:-}" == "app" ]]; then
  shift
  [[ -x "${OUT}/orgsidian.exe" ]] || { echo "!! ${OUT}/orgsidian.exe missing; run tools/run-windows.sh --build" >&2; exit 1; }
  use_session1
  exec "${OUT}/orgsidian.exe" "$@"
fi

[[ -x "${OUT}/orgsidian-cli.exe" ]] || { echo "!! ${OUT}/orgsidian-cli.exe missing; run tools/run-windows.sh --build" >&2; exit 1; }
exec "${OUT}/orgsidian-cli.exe" "$@"
