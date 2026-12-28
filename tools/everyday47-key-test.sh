#!/usr/bin/env bash
# Press the word, page break and word count shortcuts in the real window.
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
"${command[@]}" --everyday47-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'EVERYDAY47_READY back'
window=$(xdotool search --onlyvisible --name '^Leaf Everyday47$' | head -n1)
xdotool windowfocus --sync "$window"
xdotool key ctrl+BackSpace
wait_for 'EVERYDAY47_READY forward'
xdotool key ctrl+Delete
wait_for 'EVERYDAY47_READY break'
xdotool key ctrl+Return
wait_for 'EVERYDAY47_READY count'
xdotool key ctrl+shift+g
wait_for EVERYDAY47_UI_OK
wait "$pid"; pid=
echo EVERYDAY47_OK
