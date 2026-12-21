#!/bin/sh
# Run on a bare system (only libxcb1 added): every library the app links must resolve, from the bundle or the system.
# Usage: check-libs.sh DIR
#   Supports both AppDir (DIR/usr/bin/orgzero) and tarball stage (DIR/bin/orgzero).
set -eu
if [ -f "$1/usr/bin/orgzero" ]; then
  bin="$1/usr/bin/orgzero"
  expect='usr/bin/\.\./lib/libxkbcommon-x11'
elif [ -f "$1/bin/orgzero" ]; then
  bin="$1/bin/orgzero"
  expect='bin/\.\./lib/libxkbcommon-x11'
else
  echo "check-libs.sh: expected usr/bin/orgzero or bin/orgzero under $1" >&2
  exit 1
fi
out=$(ldd "$bin")
echo "$out"
if echo "$out" | grep -q 'not found'; then echo "the bundle is missing a library"; exit 1; fi
if ! echo "$out" | grep -q "$expect"; then echo "libxkbcommon-x11 is not the bundled one"; exit 1; fi
