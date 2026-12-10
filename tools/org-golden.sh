#!/usr/bin/env bash
# Regenerate the Emacs 30.2 golden outputs (*.after.org) for crates/org-core/tests/golden/todo.
# Emacs runs only here; the gate never needs it.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-core/tests/golden/todo"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for f in "$dir"/*.before.org; do
  echo "golden: $(basename "$f" .before.org)"
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden.el" "$f" </dev/null
done
