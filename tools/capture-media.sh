#!/usr/bin/env bash
# capture-media.sh [--dry-run] [--help] <script.demo>...
# Retakes the README screenshots and the tour video from docs/demo/scripts/ with the Windows build.
#
# For each script: copies docs/demo into %USERPROFILE%\emacsnext-scratch\demo with tools/demo-dates.sh (never ~/org),
# starts orgzero.exe (tools/run-windows.sh app) with --root there, a fresh --data-dir and --demo-script, records the
# window with Windows ffmpeg (gdigrab, title="Org Mode Zero"), and cuts one PNG per `demo-mark <name> <ms>` the app prints.
#   PNGs      docs/media/<mark>.png
#   raw video .superpowers/media/<script>.mkv (untracked)
# The window is the app's fixed 1200x800. Build first: tools/run-windows.sh --build.
# Env: EN_FFMPEG (default ffmpeg.exe), EN_FFMPEG_LAG_MS (recording start lag, default 600), EN_CAPTURE_DAY
# (the day the demo dates are moved to, default today).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/.." && pwd)"
dry=0
scripts=()
usage() { sed -n '2,13p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }
for a in "$@"; do
  case "$a" in
    -h|--help) usage; exit 0 ;;
    --dry-run) dry=1 ;;
    -*) echo "capture-media: unknown option $a" >&2; exit 2 ;;
    *) scripts+=("$a") ;;
  esac
done
[[ ${#scripts[@]} -gt 0 ]] || { usage >&2; exit 2; }
for s in "${scripts[@]}"; do [[ -f "$s" ]] || { echo "capture-media: no script $s" >&2; exit 2; }; done

ffmpeg="${EN_FFMPEG:-ffmpeg.exe}"
lag_ms="${EN_FFMPEG_LAG_MS:-600}"
day="${EN_CAPTURE_DAY:-$(date +%F)}"
winuser="${EN_WINUSER:-$(powershell.exe -NoProfile -Command '$env:USERNAME' 2>/dev/null | tr -d '\r\n' || true)}"
winuser="${winuser:-${USER}}"
scratch="/mnt/c/Users/${winuser}/emacsnext-scratch"
scratch_win="C:\\Users\\${winuser}\\emacsnext-scratch"
media="$repo/docs/media"
raw="$repo/.superpowers/media"

run() { if (( dry )); then echo "+ $*"; else "$@"; fi; }

if (( ! dry )); then
  command -v "$ffmpeg" >/dev/null || { echo "capture-media: $ffmpeg not found (set EN_FFMPEG)" >&2; exit 1; }
  [[ -d "/mnt/c/Users/${winuser}" ]] || { echo "capture-media: no Windows profile for ${winuser}" >&2; exit 1; }
fi
mkdir -p "$media" "$raw"

capture_one() {
  local script="$1" stem; stem="$(basename "$script" .demo)"
  local demo="$scratch/demo" data="$scratch/data-$stem" video="$scratch/$stem.mkv" log="$scratch/$stem.stderr"
  echo "==> $stem"
  # Only ever this one folder under emacsnext-scratch is emptied.
  [[ "$demo" == */emacsnext-scratch/demo ]] || { echo "capture-media: refusing $demo" >&2; exit 1; }
  run rm -rf "$demo" "$data" "$video" "$log"
  run mkdir -p "$scratch"
  run "$repo/tools/demo-dates.sh" "$demo" "$day"
  if (( dry )); then
    echo "+ tools/run-windows.sh app --root ${scratch_win}\\demo --data-dir ${scratch_win}\\data-$stem --demo-script $(wslpath -w "$script" 2>/dev/null || echo "$script")"
    echo "+ $ffmpeg -f gdigrab -framerate 30 -i title=Org Mode Zero ${scratch_win}\\$stem.mkv"
    echo "+ one PNG per 'demo-mark <name> <ms>' into docs/media/, video to .superpowers/media/$stem.mkv"
    return 0
  fi

  # The app's stderr is stamped with the wall clock, line by line, so a mark can be placed on the video.
  local t_app t_rec
  : > "$log"
  "$repo/tools/run-windows.sh" app --root "${scratch_win}\\demo" --data-dir "${scratch_win}\\data-$stem" \
    --demo-script "$(wslpath -w "$script")" 2>&1 | while IFS= read -r line; do printf '%s %s\n' "$(date +%s%3N)" "${line%$'\r'}" >> "$log"; done &
  local app_pid=$!
  t_app=$(date +%s%3N)

  # gdigrab needs the window: retry until ffmpeg stays up.
  local fifo; fifo="$(mktemp -u)"; mkfifo "$fifo"
  local ff_pid=""
  for _ in $(seq 1 20); do
    "$ffmpeg" -y -loglevel error -f gdigrab -framerate 30 -i "title=Org Mode Zero" -c:v libx264 -preset ultrafast -pix_fmt yuv420p \
      "$(wslpath -w "$video")" < "$fifo" 2>>"$log.ffmpeg" &
    ff_pid=$!
    exec 3>"$fifo"
    t_rec=$(date +%s%3N)
    sleep 1
    if kill -0 "$ff_pid" 2>/dev/null; then break; fi
    exec 3>&-; ff_pid=""
    sleep 1
  done
  [[ -n "$ff_pid" ]] || { echo "capture-media: could not record the window (see $log.ffmpeg)" >&2; rm -f "$fifo"; exit 1; }

  # Wait for the script to end (the app prints demo-done and quits), at most 5 minutes.
  for _ in $(seq 1 600); do
    grep -q ' demo-done$' "$log" && break
    kill -0 "$app_pid" 2>/dev/null || break
    sleep 0.5
  done
  grep -q ' demo-done$' "$log" || { echo "capture-media: $stem did not finish; see $log" >&2; }
  printf 'q' >&3 || true
  exec 3>&-
  wait "$ff_pid" 2>/dev/null || true
  wait "$app_pid" 2>/dev/null || true
  rm -f "$fifo"
  grep -q ' demo-mark ' "$log" || { echo "capture-media: no demo-mark in $log" >&2; exit 1; }

  # One PNG per mark: wall time of the line, minus the recording's start, minus its start-up lag.
  local ts name ms at sec
  while read -r ts _ name ms; do
    at=$(( ts - t_rec - lag_ms ))
    (( at < 0 )) && at=0
    sec="$(awk -v ms="$at" 'BEGIN { printf "%.3f", ms / 1000 }')"
    "$ffmpeg" -y -loglevel error -ss "$sec" -i "$(wslpath -w "$video")" -frames:v 1 "$(wslpath -w "$scratch/$name.png")"
    cp -f "$scratch/$name.png" "$media/$name.png"
    echo "    $name at ${sec}s (app mark ${ms} ms) -> docs/media/$name.png"
  done < <(grep ' demo-mark ' "$log" | awk '{print $1, $2, $3, $4}')
  cp -f "$video" "$raw/$stem.mkv"
  echo "    video -> .superpowers/media/$stem.mkv (app started at $t_app)"
}

for s in "${scripts[@]}"; do capture_one "$s"; done
