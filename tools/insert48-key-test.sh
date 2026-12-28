#!/usr/bin/env bash
# Press the symbol, date and full screen keys in the real window.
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
"${command[@]}" --insert48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'INSERT48_READY symbol'
window=$(xdotool search --onlyvisible --name '^Leaf Insert48$' | head -n1)
xdotool windowfocus --sync "$window"
xdotool key ctrl+period; shot symbols
wait_for 'INSERT48_READY date'
xdotool key alt+shift+d; shot dates
wait_for 'INSERT48_READY fullscreen'
xdotool key F11
wait_for 'INSERT48_READY preferences'
shot preferences
wait_for INSERT48_UI_OK
wait "$pid"; pid=
echo INSERT48_OK
