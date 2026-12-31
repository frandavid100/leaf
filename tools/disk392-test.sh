#!/usr/bin/env bash
# Another program changes the open file: notice, reloading, and saving over it.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d); export LEAF392_FOLDER=$folder
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
shot() { [[ -z "${LEAF392_SHOTS:-}" ]] || { sleep .7; scrot -o "$LEAF392_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 2400); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
"${command[@]}" --disk392-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'DISK392_READY notice'; shot notice
wait_for 'DISK392_READY reload-file cancel'; shot reload
wait_for 'DISK392_READY file-changed cancel'; shot overwrite
wait_for 'DISK392_READY paused'; shot paused
wait_for DISK392_UI_OK
wait "$pid"; pid=
echo DISK392_OK
