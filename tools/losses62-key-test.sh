#!/usr/bin/env bash
# Read the notice of what a file loses, and save over the file.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d)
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
click() {
  wait_for "LOSSES62_POINT $1 "
  read -r _ _ x y < <(grep "LOSSES62_POINT $1 " "$log")
  xdotool mousemove --window "$window" "$x" "$y"; sleep .2; xdotool click 1; sleep .7
}
"${command[@]}" --losses62-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'LOSSES62_POINT button'
window=$(xdotool search --onlyvisible --name '^Leaf Losses62$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
click button
wait_for 'LOSSES62_READY open'; shot losses-open
xdotool key Escape
wait_for 'LOSSES62_READY type'; sleep .3; xdotool type 'Our '
wait_for 'LOSSES62_READY save'; xdotool key ctrl+s
for file in foreign own older; do
  wait_for "LOSSES62_READY $file-closed"
  # In the page first: Xvfb can keep the pointer grabbed after Escape closes a popover.
  xdotool mousemove --window "$window" "$((x - 300))" "$((y + 400))"; sleep .2; xdotool click 1; sleep .3
  click button
  wait_for "LOSSES62_READY $file-open"; shot "losses-$file"
  xdotool key Escape
done
wait_for LOSSES62_UI_OK
wait "$pid"; pid=
echo LOSSES62_OK
