#!/usr/bin/env bash
# Save Markdown and RTF files, and keep what they cannot hold by cancelling with Escape.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d); export LEAF49_FOLDER=$folder
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
shot() { [[ -z "${LEAF49_SHOTS:-}" ]] || { sleep .7; scrot -o "$LEAF49_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
"${command[@]}" --simple49-ui-test > "$log" 2>&1 &
pid=$!
for name in notes.md notes.rtf; do
  wait_for "SIMPLE49_READY $name"
  window=$(xdotool search --onlyvisible --name '^Leaf Simple49$' | head -n1)
  xdotool windowfocus --sync "$window" 2>/dev/null || true
  shot "$name"
  xdotool key Escape
done
wait_for SIMPLE49_UI_OK
wait "$pid"; pid=
echo SIMPLE49_OK
