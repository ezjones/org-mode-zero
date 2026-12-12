#!/bin/sh
# Copies into the AppDir the libraries a desktop cannot be counted on to have, from the build machine.
# Usage: bundle-libs.sh APPDIR
# libxkbcommon-x11 is often not installed; libxkbcommon goes with it because the two must be the same version,
# and libxcb-xkb is what libxkbcommon-x11 needs. libxcb itself and the graphics libraries stay the system's.
# The search path is set in the files (not LD_LIBRARY_PATH), so programs the app opens do not inherit it.
set -eu
app=$1
lib=/usr/lib/x86_64-linux-gnu
licenses="$app/usr/share/licenses/orgzero"
mkdir -p "$app/usr/lib" "$licenses"
for so in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  cp -L "$lib/$so" "$app/usr/lib/$so"
  patchelf --set-rpath '$ORIGIN' "$app/usr/lib/$so"
done
for pkg in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
  cp -L "/usr/share/doc/$pkg/copyright" "$licenses/$pkg.copyright"
done
patchelf --set-rpath '$ORIGIN/../lib' "$app/usr/bin/orgzero"
