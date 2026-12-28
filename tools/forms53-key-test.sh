#!/usr/bin/env bash
# Fill in a protected form with the keyboard and the pointer, and lift its protection.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d)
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
click() {
  wait_for "FORMS53_POINT $1 "
  read -r _ _ x y < <(grep "FORMS53_POINT $1 " "$log")
  xdotool mousemove --window "$window" "$x" "$y"; sleep .2; xdotool click 1; sleep .7
}
"${command[@]}" --forms53-ui-test > "$log" 2>&1 &
pid=$!
wait_for 'FORMS53_READY entry'
window=$(xdotool search --onlyvisible --name '^Leaf Forms53$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
shot form-empty
xdotool key Tab; sleep .7; xdotool type Ana; shot form-text
xdotool key Tab; sleep .7; xdotool key space
click city; shot form-list; xdotool key Down; xdotool key Down; xdotool key Return
click member
click size; xdotool key Down; xdotool key Return
click day; shot form-date
xdotool key Return
wait_for 'FORMS53_READY refused'; xdotool type xyz; shot form-refused
wait_for 'FORMS53_READY password'; xdotool type river; shot form-password
xdotool key Return
wait_for 'FORMS53_READY free'; xdotool type 'Now '
wait_for FORMS53_UI_OK
wait "$pid"; pid=
echo FORMS53_OK
