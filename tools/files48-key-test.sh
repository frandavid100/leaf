#!/usr/bin/env bash
# Rename a document with the keyboard and work with its tables.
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
"${command[@]}" --files48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'FILES48_READY rename'
window=$(xdotool search --onlyvisible --name '^Leaf Files48$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
shot rename
xdotool key ctrl+a; xdotool type renamed; xdotool key Return
wait_for 'FILES48_READY sort'; shot sort
wait_for 'FILES48_READY copy'; shot copy
wait_for FILES48_UI_OK
wait "$pid"; pid=
echo FILES48_OK
