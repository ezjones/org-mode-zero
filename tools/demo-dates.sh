#!/usr/bin/env bash
# demo-dates.sh <out-dir> [YYYY-MM-DD]: copy docs/demo/ to <out-dir> with every date moved into the week of the given
# day (default: today), so the agenda week is full.
#
# Shift rule: docs/demo/ is written around one anchor week, Monday 2026-12-07 to Sunday 2026-12-13. The script finds
# the Monday of the target's week and shifts every date by that many whole days. The difference is a multiple of 7,
# so weekdays never change. Shifted: active <..> and inactive [..] timestamps (SCHEDULED, DEADLINE, CLOSED, ranges),
# keeping times, repeaters (+1w, .+1d, ++1m) and warnings (-2d); the weekday name after a date is regenerated.
# Datetree: year (`* 2026`) and month (`** 2026-12 December`) headings of a journal are dropped and rebuilt from the
# shifted day headings (`*** 2026-12-07 Monday`), so a shift across a month or year edge stays consistent.
# Only *.org files are changed; everything else (images) is copied as is. docs/demo/ itself is never written.
# Refuses a protected out-dir (~/org, any /mnt/<drive>/Users/<name>/Documents/org, anything inside them, and any
# /home/<name>/org) and a non-empty out-dir. Needs bash, coreutils (GNU date) and awk.
set -euo pipefail
ANCHOR=2026-12-07
here="$(cd "$(dirname "$0")" && pwd)"
src="$here/../docs/demo"
die() { echo "demo-dates: $*" >&2; exit 1; }
[[ $# -ge 1 && $# -le 2 ]] || die "usage: demo-dates.sh <out-dir> [YYYY-MM-DD]"
out_arg="$1"; day="${2:-$(date +%F)}"
[[ "$day" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] && date -d "$day" +%F >/dev/null 2>&1 || die "bad date: $day"
[[ -d "$src" ]] || die "no $src"

out="$(realpath -m -- "$out_arg")"
src_real="$(realpath -- "$src")"
lc() { printf '%s' "$1" | tr 'A-Z' 'a-z'; }
protected() {  # <path>: true when it is inside a protected org folder
  local p; p="$(lc "$1")"
  local h; h="$(lc "$(realpath -m -- "${HOME:-/nonexistent}")")"
  [[ "$p" == "$h/org" || "$p" == "$h/org/"* ]] && return 0
  [[ "$p" =~ ^/home/[^/]+/org(/|$) ]] && return 0
  [[ "$p" =~ ^/mnt/[a-z]/users/[^/]+/documents/org(/|$) ]] && return 0
  return 1
}
protected "$out" && die "refusing to write inside a protected org folder: $out"
[[ "$out" == "$src_real" || "$out" == "$src_real/"* ]] && die "refusing to write inside docs/demo: $out"
if [[ -e "$out" ]]; then
  [[ -d "$out" ]] || die "not a directory: $out"
  [[ -z "$(ls -A -- "$out")" ]] || die "refusing: $out is not empty"
fi

# whole days from the anchor's Monday to the Monday of the target week
monday_of() { local d="$1" w; w="$(date -d "$d" +%u)"; date -d "$d -$((w - 1)) days" +%F; }
a="$(date -d "$(monday_of "$ANCHOR")" +%s)"; b="$(date -d "$(monday_of "$day")" +%s)"
shift_days=$(( (b - a) / 86400 ))

mkdir -p -- "$out"
cp -a -- "$src/." "$out/"

shift_awk() {  # reads one .org file on stdin, writes it shifted on stdout
  awk -v shift="$shift_days" '
  function days(y, m, d,   a, yy, mm, era, yoe, doy, doe) {  # days since 1970-01-01
    yy = y - (m <= 2); era = int((yy >= 0 ? yy : yy - 399) / 400)
    yoe = yy - era * 400; mm = m + (m > 2 ? -3 : 9)
    doy = int((153 * mm + 2) / 5) + d - 1; doe = yoe * 365 + int(yoe / 4) - int(yoe / 100) + doy
    return era * 146097 + doe - 719468
  }
  function civil(z,   era, doe, yoe, y, doy, mp, d, m) {  # sets Y, M, D
    z += 719468; era = int((z >= 0 ? z : z - 146096) / 146097); doe = z - era * 146097
    yoe = int((doe - int(doe / 1460) + int(doe / 36524) - int(doe / 146096)) / 365)
    y = yoe + era * 400; doy = doe - (365 * yoe + int(yoe / 4) - int(yoe / 100))
    mp = int((5 * doy + 2) / 153); d = doy - int((153 * mp + 2) / 5) + 1; m = mp + (mp < 10 ? 3 : -9)
    Y = y + (m <= 2); M = m; D = d
  }
  BEGIN {
    split("Sun Mon Tue Wed Thu Fri Sat", ab, " "); split("Sunday Monday Tuesday Wednesday Thursday Friday Saturday", full, " ")
    split("January February March April May June July August September October November December", mon, " ")
  }
  function shifted(y, m, d,   z) { z = days(y, m, d) + shift; civil(z); return z }
  function dow(z) { return ((z + 4) % 7 + 7) % 7 }
  function p2(n) { return sprintf("%02d", n) }
  # shift every [<[]YYYY-MM-DD( Abc)? in the line
  function shift_line(s,   res, pre, rest, y, m, d, z, tail, mark) {
    res = ""
    while (match(s, /[<\[][0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/)) {
      res = res substr(s, 1, RSTART - 1)
      mark = substr(s, RSTART, 1)
      y = substr(s, RSTART + 1, 4) + 0; m = substr(s, RSTART + 6, 2) + 0; d = substr(s, RSTART + 9, 2) + 0
      rest = substr(s, RSTART + 11)
      if (match(rest, /^ [A-Za-z][a-z][a-z]/)) rest = substr(rest, 5)
      z = shifted(y, m, d)
      res = res mark Y "-" p2(M) "-" p2(D) " " ab[dow(z) + 1]
      s = rest
    }
    return res s
  }
  /^\* [0-9][0-9][0-9][0-9]$/ { next }
  /^\*\* [0-9][0-9][0-9][0-9]-[0-9][0-9] [A-Z][a-z]+$/ { next }
  /^\*\*\* [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9] [A-Z][a-z]+day$/ {
    z = shifted(substr($2, 1, 4) + 0, substr($2, 6, 2) + 0, substr($2, 9, 2) + 0)
    if (Y != curY) { print "* " Y; curY = Y; curM = "" }
    if (M != curM) { print "** " Y "-" p2(M) " " mon[M]; curM = M }
    print "*** " Y "-" p2(M) "-" p2(D) " " full[dow(z) + 1]
    next
  }
  { print shift_line($0) }'
}

find "$out" -type f -name '*.org' -print0 | while IFS= read -r -d '' f; do
  shift_awk < "$f" > "$f.tmp" && mv -- "$f.tmp" "$f"
done
echo "demo-dates: wrote $out (shift $shift_days days, week of $(monday_of "$day"))"
