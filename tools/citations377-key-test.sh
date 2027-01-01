#!/usr/bin/env bash
# Cite sources, list them and change their style in the real window.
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
"${command[@]}" --citations377-ui-test > "$log" 2>&1 &
pid=$!
for step in form article several bibliography edit panel numbered sources; do
  wait_for "CITATIONS377_READY $step$"; shot "citations-$step"
done
wait_for CITATIONS377_UI_OK
wait "$pid"; pid=
echo CITATIONS377_OK
