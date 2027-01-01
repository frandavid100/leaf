#!/usr/bin/env bash
# Type in a text box, and move, resize and delete shapes with the pointer.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d); export LEAF48_FOLDER=$folder
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
shot() { [[ -z "${LEAF48_SHOTS:-}" ]] || { sleep .7; scrot -o "$LEAF48_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
"${command[@]}" --drawings48-ui-test > "$log" 2>&1 &
pid=$!
drag() {
  wait_for "DRAWINGS48_POINT $1 "
  read -r _ _ ax ay bx by < <(grep "DRAWINGS48_POINT $1 " "$log")
  xdotool mousemove --window "$window" "$ax" "$ay"; sleep .2
  xdotool mousedown 1; sleep .1
  if [[ "$ax $ay" != "$bx $by" ]]; then
    xdotool mousemove --window "$window" $(((ax + bx) / 2)) $(((ay + by) / 2)); sleep .1
    xdotool mousemove --window "$window" "$bx" "$by"; sleep .2
  fi
  xdotool mouseup 1
}
wait_for 'DRAWINGS48_READY type'
window=$(xdotool search --onlyvisible --name '^Leaf Drawings48$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
xdotool type note
drag move; shot drawing-moved
drag inside; shot drawing-inside
drag resize
wait_for 'DRAWINGS48_READY options'; shot drawing-options
drag tilt
wait_for 'DRAWINGS48_READY arrow'; shot drawing-arrow
wait_for 'DRAWINGS48_READY delete'; xdotool key Delete
wait_for 'DRAWINGS48_READY menu'; shot drawing-menu
wait_for 'DRAWINGS48_READY more'; shot drawing-more
wait_for DRAWINGS48_UI_OK
wait "$pid"; pid=
echo DRAWINGS48_OK
