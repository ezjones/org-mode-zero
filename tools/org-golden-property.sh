#!/usr/bin/env bash
# Regenerate the Emacs 30.2 goldens (*.after.org or *.error) for crates/org-core/tests/golden/property.
# Emacs runs only here; the gate never needs it.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-core/tests/golden/property"
hdir="$root/crates/org-core/tests/golden/heading_property"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for f in "$dir"/*.before.org "$hdir"/*.before.org; do
  base="${f%.before.org}"
  rm -f "$base.after.org" "$base.error"
  echo "golden: $(basename "$base")"
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden-property.el" "$f" </dev/null
done
