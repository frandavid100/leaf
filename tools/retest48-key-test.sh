#!/usr/bin/env bash
# Export, Tab in a list from Word's styles, one edit as one change, and Shift+F3, with the keys.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
root=$(cd "$(dirname "$0")/.." && pwd)
folder=$(mktemp -d "${LEAF48_PARENT:-/tmp}/retest48.XXXXXX"); export LEAF48_FOLDER=$folder
cp "$root/tests/fixtures/word-edits.docx" "$folder/"
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
fail() { cat "$log"; [[ -z "${LEAF48_EVIDENCE:-}" ]] || scrot -o "$LEAF48_EVIDENCE/retest48-failure.png"; exit 1; }
shot() { [[ -z "${LEAF48_SHOTS:-}" ]] || { sleep .7; scrot -o "$LEAF48_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || fail
}
# The file chooser belongs to GTK, or to the desktop's portal in the installed Flatpak.
choose() {
  local chooser=
  for _ in $(seq 1 300); do
    chooser=$(xdotool search --onlyvisible --name "$1" | tail -n1 || true)
    [[ -z "$chooser" ]] || break
    sleep .1
  done
  [[ -n "$chooser" ]] || { echo "No file chooser: $1" >&2; fail; }
  sleep 1.5
  xdotool windowfocus --sync "$chooser"
  if [[ -n "${2:-}" ]]; then xdotool key ctrl+a; xdotool type --delay 30 "$2"; sleep .5; fi
  shot "$3"
  xdotool key Return
}
"${command[@]}" --retest48-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'RETEST48_READY format'
window=$(xdotool search --onlyvisible --name '^Leaf Retest48$' | head -n1)
xdotool windowfocus --sync "$window"
shot format
xdotool key Return
choose '^(Export to Another Format|Exportar a otro formato)$' '' export
wait_for 'RETEST48_READY save-as'
choose 'DOCX' typed.rtf save-as
wait_for 'RETEST48_READY tab'
xdotool windowfocus --sync "$window"
shot list-before
xdotool key Tab
wait_for 'RETEST48_READY back-tab'; shot list-after
xdotool key shift+Tab
wait_for 'RETEST48_READY changes'; shot changes
wait_for 'RETEST48_READY find'
xdotool windowfocus --sync "$window"
xdotool key ctrl+f; sleep 1; xdotool type prueba; sleep 1
xdotool key ctrl+Home 2>/dev/null || true
# Close the search and go through its matches.
xdotool key Escape; sleep .7
xdotool key F3; sleep .7; xdotool key F3
wait_for 'RETEST48_READY previous'
xdotool key shift+F3
wait_for RETEST48_UI_OK
wait "$pid"; pid=
echo RETEST48_OK
