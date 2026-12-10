#!/usr/bin/env bash
# Regenerate the Emacs 30.2 goldens for crates/org-core/tests/golden/link. Usage: org-golden-link.sh parse|search
# Emacs runs only here; the gate never needs it.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-core/tests/golden/link"
mode=${1:-}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
run() {
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden-link.el" --eval "$1" </dev/null
}
case "$mode" in
  parse) echo "golden: link parse"; run "(ogl-parse \"$dir/parse.org\" \"$dir/parse.txt\")" ;;
  search) echo "golden: link search"; run "(ogl-search \"$dir/search.org\" \"$dir/search.cmd\" \"$dir/search.txt\")" ;;
  *) echo "usage: $0 parse|search" >&2; exit 2 ;;
esac
