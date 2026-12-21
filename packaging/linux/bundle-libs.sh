#!/bin/sh
# Copies into an AppDir or Linux tarball stage the libraries a desktop cannot be counted on to have,
# from the build machine.
# Usage: bundle-libs.sh DIR
#   AppDir layout:  DIR/usr/bin/orgzero -> DIR/usr/lib + DIR/usr/share/licenses/orgzero
#   Tarball layout: DIR/bin/orgzero     -> DIR/lib     + DIR/licenses
# libxkbcommon-x11 is often not installed; libxkbcommon goes with it because the two must be the same version,
# and libxcb-xkb is what libxkbcommon-x11 needs. libxcb itself and the graphics libraries stay the system's.
# The search path is set in the files (not LD_LIBRARY_PATH), so programs the app opens do not inherit it.
set -eu
app=$1
if [ -f "$app/usr/bin/orgzero" ]; then
  bin="$app/usr/bin/orgzero"
  libdir="$app/usr/lib"
  licenses="$app/usr/share/licenses/orgzero"
elif [ -f "$app/bin/orgzero" ]; then
  bin="$app/bin/orgzero"
  libdir="$app/lib"
  licenses="$app/licenses"
else
  echo "bundle-libs.sh: expected usr/bin/orgzero or bin/orgzero under $app" >&2
  exit 1
fi
if [ -d /usr/lib/x86_64-linux-gnu ]; then
  lib=/usr/lib/x86_64-linux-gnu
  debian=1
elif [ -d /usr/lib64 ]; then
  lib=/usr/lib64
  debian=0
else
  echo "bundle-libs.sh: cannot find system x86_64 library directory" >&2
  exit 1
fi
mkdir -p "$libdir" "$licenses"
for so in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  cp -L "$lib/$so" "$libdir/$so"
  patchelf --set-rpath '$ORIGIN' "$libdir/$so"
done
if [ "$debian" = 1 ]; then
  for pkg in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
    cp -L "/usr/share/doc/$pkg/copyright" "$licenses/$pkg.copyright"
  done
else
  for pkg in libxkbcommon libxcb; do
    if [ -d "/usr/share/licenses/$pkg" ]; then
      for f in "/usr/share/licenses/$pkg"/*; do
        [ -f "$f" ] && cp -L "$f" "$licenses/$pkg-$(basename "$f")"
      done
    fi
  done
fi
patchelf --set-rpath '$ORIGIN/../lib' "$bin"
