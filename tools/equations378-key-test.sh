#!/usr/bin/env bash
# Press the equation keys and write one in the real window.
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
"${command[@]}" --equations378-ui-test > "$log" 2>&1 &
pid=$!
ready() { wait_for "EQUATIONS378_READY $1$"; }
picture() { ready "$1"; shot "$1"; }
ready open
window=$(xdotool search --onlyvisible --name '^Leaf Equations378$' | head -n1)
xdotool windowfocus --sync "$window"
xdotool key alt+equal
picture empty
ready latex; xdotool type --delay 30 '\frac{a+b}{c}='
picture structures
picture slots
ready fill
xdotool type --delay 30 'i=1'; xdotool key Tab
xdotool type --delay 30 'n'; xdotool key Tab
xdotool type --delay 30 'x_i'
picture signs
picture unicodemath
ready insert; xdotool key Return
ready open-again; xdotool key alt+equal
picture wrong
ready names; xdotool type --delay 30 '\alpha /\beta '
picture dark
picture dark-structures
picture document
ready undo; xdotool key ctrl+z
wait_for EQUATIONS378_UI_OK
wait "$pid"; pid=
echo EQUATIONS378_OK
