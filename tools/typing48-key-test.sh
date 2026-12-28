#!/usr/bin/env bash
# Press the tab, space, paragraph, case, spacing and page keys in the real window.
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
"${command[@]}" --typing48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'TYPING48_READY tab'
window=$(xdotool search --onlyvisible --name '^Leaf Typing48$' | head -n1)
xdotool windowfocus --sync "$window"
xdotool key Tab
wait_for 'TYPING48_READY space'
xdotool key ctrl+shift+space
wait_for 'TYPING48_READY down'
xdotool key alt+shift+Down
wait_for 'TYPING48_READY case'
xdotool key shift+F3
wait_for 'TYPING48_READY double'
xdotool key ctrl+2
wait_for 'TYPING48_READY page'
xdotool key Next
wait_for 'TYPING48_READY up'
xdotool key Prior
wait_for TYPING48_UI_OK
wait "$pid"; pid=
echo TYPING48_OK
