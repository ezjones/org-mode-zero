#!/usr/bin/env bash
# Regenerate the Emacs 30.2 (Org 9.7.11) agenda goldens: crates/org-index/tests/golden/agenda/<case>.golden from <case>.org.
# Emacs runs only here; the gate never needs it. The clock is pinned to 2026-11-21 14:03 UTC (a Saturday) by tools/org-golden-clock.el,
# which self-checks the pin (also against 2001-01-01) and exits non-zero on a mismatch.
#
# Driver settings: org-agenda-files = the case input, org-agenda-start-on-weekday 1, time grid off, default sorting strategy.
# Optional <case>.args (key=value lines): span=day|week|fortnight|month|N (default week), start=YYYY-MM-DD (default: today).
# With the Monday start, week = 2026-11-16..22 and fortnight = 2026-11-16..29.
#
# Golden line: date<TAB>kind<TAB>lead<TAB>keyword<TAB>title<TAB>time, in Emacs's buffer order (sorted per day as Org sorts).
#   date    the agenda day the row is under (YYYY-MM-DD)
#   lead    Org's leader (text property `extra') with trailing spaces trimmed, e.g. "Sched. 3x:", "In   9 d.:"; empty for plain stamps
#   keyword the heading's TODO keyword (done ones included), title without keyword, priority cookie and tags
#   time    the time text Org shows ("10:00-11:30", "08:15"), empty if none
#   kind    Emacs's `type' property, raw. Mapping to the engine's RowKind:
#             scheduled                         -> Scheduled
#             deadline                          -> Deadline
#             upcoming-deadline                 -> Upcoming   (lead "In %3d d.:")
#             past-deadline                     -> Overdue    (lead "%2d d. ago:")
#             past-scheduled, lead "Sched.%2dx:"-> Overdue    (on today only)
#             past-scheduled, lead "Scheduled:" -> Org shows an undone past item under its own day too; the engine must match
#             timestamp / block                 -> Timestamp
#           Done is not an Emacs type: a row whose keyword is a done keyword is RowKind::Done in the engine.
#
# `--match`: instead make crates/org-index/tests/golden/match/<case>.golden from <case>.org and <case>.matches (one match string per
# line): the headings `org-map-entries` finds for each, as `match<TAB>title | title`, or `match<TAB>ERROR: text` (see the .el).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/crates/org-index/tests/golden/agenda"
if [ "${1:-}" = "--match" ]; then dir="$root/crates/org-index/tests/golden/match"; export OGA_MODE=match; fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for f in "$dir"/*.org; do
  base="${f%.org}"
  rm -f "$base.golden"
  echo "golden: $(basename "$base")"
  HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org \
    -l "$root/tools/org-golden-agenda.el" "$f" </dev/null
  [ -f "$base.golden" ] || { echo "no golden for $base" >&2; exit 1; }
done
