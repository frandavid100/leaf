#!/usr/bin/env bash
# Press the page, search and tab keys, and drag a text file onto the real window.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
source_runner=${LEAF35_NATIVE_SOURCE:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d); export LEAF48_FOLDER=$folder
log=$folder/log source_log=$folder/source-log
pid= source_pid=
cleanup() { kill ${pid:-} ${source_pid:-} 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$2" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$2" || { cat "$log"; exit 1; }
}
"${command[@]}" --finding48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'FINDING48_READY page' "$log"
window=$(xdotool search --onlyvisible --name '^Leaf Finding48$' | head -n1)
xdotool windowfocus --sync "$window"
xdotool key ctrl+g; sleep 1; xdotool type 3; xdotool key Return
wait_for 'FINDING48_READY next' "$log"
xdotool key F3; sleep .5; xdotool key F3
wait_for 'FINDING48_READY previous' "$log"
xdotool key ctrl+shift+F3
wait_for 'FINDING48_READY again' "$log"
xdotool key F3
wait_for 'FINDING48_READY back' "$log"
xdotool key shift+F3
wait_for 'FINDING48_READY forward' "$log"
xdotool key F3
wait_for 'FINDING48_READY reopen' "$log"
xdotool key ctrl+shift+t
wait_for 'FINDING48_READY drop' "$log"
LEAF35_DROP_FILE="$folder/notes.txt" "$source_runner" --workflows35-drag-source > "$source_log" 2>&1 &
source_pid=$!
wait_for '^WORKFLOWS35_SOURCE ' "$source_log"
read -r _ sx sy < <(grep '^WORKFLOWS35_SOURCE ' "$source_log" | tail -n1)
source_window=$(xdotool search --onlyvisible --name '^Leaf Workflows35 Source$' | head -n1)
xdotool windowmove "$window" 0 200 windowmove "$source_window" 1150 0
sleep .5
xdotool mousemove --window "$source_window" "$sx" "$sy" mousedown 1
sleep .3; xdotool mousemove_relative --sync 20 0
sleep .3; xdotool mousemove --sync --window "$window" 600 500
sleep .3; xdotool mousemove_relative --sync 10 10
sleep .8; xdotool mouseup 1
wait_for FINDING48_UI_OK "$log"
wait "$pid"; pid=
echo FINDING48_OK
