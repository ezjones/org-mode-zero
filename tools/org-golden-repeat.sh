#!/usr/bin/env bash
# Regenerate the Emacs 30.2 goldens (*.after.org + *.message, or *.error) for crates/org-core/tests/golden/repeat.
# Usage: org-golden-repeat.sh [case ...]   (default: every case)
# Emacs runs only here; the gate never needs it. The clock is pinned to 2026-11-21 14:03 UTC (a Saturday) by tools/org-golden-clock.el.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-core/tests/golden/repeat"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
files=("$dir"/*.before.org)
if [ $# -gt 0 ]; then files=(); for c in "$@"; do files+=("$dir/$c.before.org"); done; fi
for f in "${files[@]}"; do
  base="${f%.before.org}"
  rm -f "$base.after.org" "$base.message" "$base.error"
  echo "golden: $(basename "$base")"
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden-repeat.el" "$f" </dev/null
  [ -f "$base.after.org" ] || [ -f "$base.error" ] || { echo "no golden for $base" >&2; exit 1; }
done
