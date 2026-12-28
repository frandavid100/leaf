#!/usr/bin/env bash
# Type the password of a document and compare it with an earlier version.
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
"${command[@]}" --versions48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'VERSIONS48_READY compare'; shot version-compare
wait_for 'VERSIONS48_READY protect'
window=$(xdotool search --onlyvisible --name '^Leaf Versions48$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
xdotool type river; xdotool key Tab; xdotool type river
shot version-protect
xdotool key Return
wait_for 'VERSIONS48_READY wrong'; xdotool type sea; xdotool key Return
wait_for 'VERSIONS48_READY right'; shot version-again
xdotool type river; xdotool key Return
wait_for VERSIONS48_UI_OK
wait "$pid"; pid=
echo VERSIONS48_OK
