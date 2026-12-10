#!/usr/bin/env bash
# test-demo-dates.sh: checks tools/demo-dates.sh (refusals, docs/demo untouched, dates land in the target week,
# weekday names match their dates, datetree stays consistent). Run: tools/test-demo-dates.sh. Exit 0 when all hold.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
demo="$here/../docs/demo"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fails=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1"; fails=$((fails + 1)); }
expect() { if "${@:2}"; then ok "$1"; else bad "$1"; fi; }

sum_before="$(cd "$demo" && find . -type f -print0 | sort -z | xargs -0 sha256sum | sha256sum)"

# refusals
mkdir "$tmp/full"; echo x > "$tmp/full/f" # gate: allowed
"$here/demo-dates.sh" "$tmp/full" 2026-12-30 >/dev/null 2>&1; rc=$?
expect "refuses a non-empty out-dir" test $rc -ne 0
expect "non-empty out-dir left alone" test "$(ls "$tmp/full")" = f
mkdir -p "$tmp/home"  # gate: allowed
HOME="$tmp/home" "$here/demo-dates.sh" "$tmp/home/org/x" >/dev/null 2>&1; rc=$?
expect "refuses inside \$HOME/org" test $rc -ne 0
expect "nothing created in \$HOME/org" test ! -e "$tmp/home/org"
"$here/demo-dates.sh" "/mnt/c/Users/someone/Documents/org/x" >/dev/null 2>&1; rc=$?
expect "refuses a Windows Documents/org path" test $rc -ne 0
"$here/demo-dates.sh" "$demo/x" >/dev/null 2>&1; rc=$?
expect "refuses inside docs/demo" test $rc -ne 0
"$here/demo-dates.sh" "$tmp/bad" 2026-13-45 >/dev/null 2>&1; rc=$?
expect "refuses a bad date" test $rc -ne 0

# a run for Wednesday 2027-01-06: the week is Mon 2027-01-04 .. Sun 2027-01-10
"$here/demo-dates.sh" "$tmp/o" 2027-01-06 >/dev/null; rc=$?
expect "runs" test $rc -eq 0
sum_after="$(cd "$demo" && find . -type f -print0 | sort -z | xargs -0 sha256sum | sha256sum)"
expect "docs/demo unchanged" test "$sum_before" = "$sum_after"
expect "image copied" cmp -s "$demo/writing/figures/workbench.png" "$tmp/o/writing/figures/workbench.png"
expect "same file list" test "$(cd "$demo" && find . -type f | sort)" = "$(cd "$tmp/o" && find . -type f | sort)"

# agenda file: every scheduled/deadline date of the main week lies in the target week

inweek=1
for d in $(sed -n '/^\* Monday/,/^\* Later/p' "$tmp/o/agenda.org" | grep -oE '[0-9]{4}-[0-9]{2}-[0-9]{2}' | sort -u); do
  [[ ! "$d" < 2027-01-04 && ! "$d" > 2027-01-10 ]] || { inweek=0; echo "  out of week: $d"; }
done
expect "agenda dates fall in the target week" test $inweek -eq 1
expect "agenda has the shifted Monday" grep -q 'SCHEDULED: <2027-01-04 Mon' "$tmp/o/agenda.org"

# weekday names match their dates, in every file
wrong=0
while IFS= read -r line; do
  d="${line%% *}"; n="${line#* }"
  [[ "$(date -d "$d" +%a)" == "$n" ]] || { wrong=1; echo "  wrong weekday: $line"; }
done < <(grep -rhoE '[<\[][0-9]{4}-[0-9]{2}-[0-9]{2} [A-Z][a-z]{2}' "$tmp/o" --include='*.org' | cut -c2- | sort -u)
expect "weekday names match dates" test $wrong -eq 0
wrong=0
while IFS= read -r line; do
  d="${line%% *}"; n="${line#* }"
  [[ "$(date -d "$d" +%A)" == "$n" ]] || { wrong=1; echo "  wrong day heading: $line"; }
done < <(grep -hoE '^\*\*\* [0-9]{4}-[0-9]{2}-[0-9]{2} [A-Z][a-z]+day' "$tmp/o/journal.org" | cut -c5-)
expect "journal day headings match dates" test $wrong -eq 0
# datetree: year and month headings agree with the day headings below them
want="$(grep -oE '^\*\*\* [0-9]{4}-[0-9]{2}' "$tmp/o/journal.org" | cut -c5- | sort -u)"
have="$(grep -oE '^\*\* [0-9]{4}-[0-9]{2}' "$tmp/o/journal.org" | cut -c4-)"
expect "journal month headings match the days" test "$want" = "$have"
expect "journal year heading is 2027" grep -qx '\* 2027' "$tmp/o/journal.org"

# a shift over a year edge, and no leftover date from the source
"$here/demo-dates.sh" "$tmp/p" 2027-01-05 >/dev/null
expect "year edge: both year headings" test "$(grep -cE '^\* 20[0-9]{2}$' "$tmp/p/journal.org")" = 2
expect "no CR introduced" test "$(grep -rlc $'\r' "$tmp/o" --include='*.org' | wc -l)" = 0
expect "shift 0 reproduces the source" bash -c "\"$here/demo-dates.sh\" \"$tmp/z\" 2026-12-09 >/dev/null && diff -r \"$demo\" \"$tmp/z\" >/dev/null"

echo; (( fails )) && { echo "$fails failed"; exit 1; } || echo "all passed"
