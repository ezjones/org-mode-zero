#!/usr/bin/env bash
# Regenerate the Emacs 30.2 goldens (*.dump; *.subtree.dump where a .cmd holds line=<n>) for crates/org-export/tests/golden.
# Emacs runs only here; the gate never needs it.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-export/tests/golden"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
run() {
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org -l ox \
    -l "$root/tools/org-golden-export.el" --eval "$1" </dev/null
}
for f in "$dir"/*.org; do
  base="${f%.org}"
  rm -f "$base.dump" "$base.subtree.dump"
  echo "golden: $(basename "$base")"
  run "(oge-export \"$f\" \"$base.dump\")"
  if [[ -f "$base.cmd" ]]; then
    line=$(sed -n 's/^line=\([0-9]\+\)$/\1/p' "$base.cmd")
    run "(oge-export \"$f\" \"$base.subtree.dump\" ${line:?bad $base.cmd})"
  fi
done
