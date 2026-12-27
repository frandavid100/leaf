#!/usr/bin/env bash
# Press real shortcut keys while a non-Latin keyboard layout is active.
# Run it inside its own Xvfb: it replaces that display's keyboard layout.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
log=$(mktemp)
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -f "$log"; }
trap cleanup EXIT
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
# A lone layout, and one the user switched to beside a Latin layout.
for layout in il ru il,us; do
  : > "$log"
  "${command[@]}" --layout300-ui-test > "$log" 2>&1 &
  pid=$!
  # Keycodes are physical positions: 37 Ctrl, 50 Shift, 56 B and 61 slash.
  wait_for 'LAYOUT300_READY bold'
  window=$(xdotool search --onlyvisible --name '^Leaf Layout300$' | head -n1)
  xdotool windowfocus --sync "$window"
  # Switch while Leaf runs, as a user does. Without a running client Xvfb resets
  # its layout, and xdotool's own keyboard has to be the active one to change.
  xdotool key 50
  setxkbmap -layout "$layout"
  setxkbmap -query | grep -Eq "^layout: +$layout\$"
  sleep .3
  xdotool keydown 37 key 56 keyup 37
  wait_for 'LAYOUT300_READY help'
  xdotool keydown 37 keydown 50 key 61 keyup 50 keyup 37
  wait_for LAYOUT300_UI_OK
  wait "$pid"; pid=
  echo "LAYOUT300_OK $layout"
done
