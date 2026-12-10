#!/usr/bin/env bash
# Regenerate the Emacs 30.2 capture goldens (<case>.after.org from <case>.before.org + <case>.spec) in crates/org-core/tests/golden/capture.
# Usage: org-golden-capture.sh [case ...]   (default: every case)
# Emacs runs only here; the gate never needs it. The clock is pinned to 2026-11-21 14:03 UTC (a Saturday) by tools/org-golden-clock.el.
# Spec format: see the header of tools/org-golden-capture.el. The driver writes only into its mktemp dir and the golden dir.
# At the end it lists the cases where Emacs removed or changed existing lines (candidates for KNOWN_DIFFS in tests/capture.rs).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-core/tests/golden/capture"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
files=("$dir"/*.before.org)
if [ $# -gt 0 ]; then files=(); for c in "$@"; do files+=("$dir/$c.before.org"); done; fi
changed=()
for f in "${files[@]}"; do
  base="${f%.before.org}"
  rm -f "$base.after.org" "$base.error"
  echo "golden: $(basename "$base")"
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden-capture.el" "$f" "$tmp/target.org" </dev/null
  [ -f "$base.after.org" ] || [ -f "$base.error" ] || { echo "no golden for $base" >&2; exit 1; }
  [ -f "$base.after.org" ] || continue
  if [ -n "$(diff --old-line-format='<%L' --new-line-format='' --unchanged-line-format='' "$f" "$base.after.org")" ]; then
    changed+=("$(basename "$base")")
  fi
done
echo "emacs removed or changed existing lines in: ${changed[*]:-none}"
