#!/bin/sh
# Run on a bare system (only libxcb1 added): every library the app links must resolve, from the AppDir or the system.
# Usage: check-libs.sh APPDIR
set -eu
out=$(ldd "$1/usr/bin/orgzero")
echo "$out"
if echo "$out" | grep -q 'not found'; then echo "the AppImage is missing a library"; exit 1; fi
if ! echo "$out" | grep -q 'usr/bin/\.\./lib/libxkbcommon-x11'; then echo "libxkbcommon-x11 is not the bundled one"; exit 1; fi
