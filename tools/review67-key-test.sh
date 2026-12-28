#!/usr/bin/env bash
# Read a document without the marks of its changes, and reject one change alone.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d)
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
shot() { [[ -z "${LEAF48_SHOTS:-}" ]] || { xdotool mousemove 5 5; sleep 1; scrot -o "$LEAF48_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
click() {
  wait_for "REVIEW67_POINT $1 "
  read -r _ _ x y < <(grep "REVIEW67_POINT $1 " "$log")
  xdotool mousemove --window "$window" "$x" "$y"; sleep .2; xdotool click 1; sleep .7
}
"${command[@]}" --review67-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'REVIEW67_READY marked'
window=$(xdotool search --onlyvisible --name '^Leaf Review67$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
shot review-marked
click review-marks
wait_for 'REVIEW67_READY clean'; shot review-clean
click review-marks
wait_for 'REVIEW67_READY reject'
click "$(grep -o 'review-reject-[0-9]*' "$log" | tail -n1)"
wait_for 'REVIEW67_READY rejected'; shot review-rejected
wait_for REVIEW67_UI_OK
wait "$pid"; pid=
echo REVIEW67_OK
