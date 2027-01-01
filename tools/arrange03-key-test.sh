#!/usr/bin/env bash
# Select several shapes with Shift, move, order, group and delete them with the pointer.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
folder=$(mktemp -d); export LEAF03_FOLDER=$folder
log=$folder/log
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -rf "$folder"; }
trap cleanup EXIT
shot() { [[ -z "${LEAF03_SHOTS:-}" ]] || { sleep .7; scrot -o "$LEAF03_SHOTS/$1.png"; }; }
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
"${command[@]}" --arrange03-ui-test > "$log" 2>&1 &
pid=$!
drag() {
  wait_for "ARRANGE03_POINT $1 "
  read -r _ _ ax ay bx by < <(grep "ARRANGE03_POINT $1 " "$log")
  xdotool mousemove --window "$window" "$ax" "$ay"; sleep .2
  [[ "$1" != shift-* ]] || xdotool keydown shift
  xdotool mousedown "${2:-1}"; sleep .1
  if [[ "$ax $ay" != "$bx $by" ]]; then
    xdotool mousemove --window "$window" $(((ax + bx) / 2)) $(((ay + by) / 2)); sleep .1
    xdotool mousemove --window "$window" "$bx" "$by"; sleep .2
  fi
  xdotool mouseup "${2:-1}"
  [[ "$1" != shift-* ]] || xdotool keyup shift
}
wait_for 'ARRANGE03_POINT first '
window=$(xdotool search --onlyvisible --name '^Leaf Arrange03$' | head -n1)
xdotool windowfocus --sync "$window" 2>/dev/null || true
drag first; drag shift-second; drag shift-third; drag shift-leave; sleep .3; shot arrange-several
drag move; shot arrange-moved
drag first2
drag menu 3; sleep .6; shot arrange-menu
wait_for 'ARRANGE03_READY menu'; xdotool key Escape; sleep .2; xdotool key Escape
drag shift-again
wait_for 'ARRANGE03_READY grouped'; shot arrange-grouped
drag outside; drag group
wait_for 'ARRANGE03_READY delete'; xdotool key Delete
wait_for ARRANGE03_UI_OK
wait "$pid"; pid=
echo ARRANGE03_OK
