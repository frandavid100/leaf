#!/usr/bin/env bash
# Press the heading, repeat and dash keys in the real window.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d); export LEAF48_FOLDER=$folder
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
shot() { [[ -z "${LEAF48_SHOTS:-}" ]] || { sleep .3; scrot -o "$LEAF48_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
"${command[@]}" --writing48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'WRITING48_READY heading'
window=$(xdotool search --onlyvisible --name '^Leaf Writing48$' | head -n1)
xdotool windowfocus --sync "$window"
xdotool key ctrl+alt+4
wait_for 'WRITING48_READY move'
xdotool key Down
wait_for 'WRITING48_READY repeat'
xdotool key F4
wait_for 'WRITING48_READY dash'
xdotool key ctrl+alt+minus
for name in review replacements dictionary; do
  wait_for "WRITING48_SHOT $name"; shot "$name"
done
wait_for WRITING48_UI_OK
wait "$pid"; pid=
echo WRITING48_OK
