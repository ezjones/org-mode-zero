#!/usr/bin/env bash
# Regenerate the Emacs 30.2 goldens (*.after.org + *.after.point, or *.error; read-date cases also *.answer) for crates/org-core/tests/golden/date.
# Emacs runs only here; the gate never needs it.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-core/tests/golden/date"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for f in "$dir"/*.before.org; do
  base="${f%.before.org}"
  rm -f "$base.after.org" "$base.after.point" "$base.error" "$base.answer"
  echo "golden: $(basename "$base")"
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden-date.el" "$f" </dev/null
done
