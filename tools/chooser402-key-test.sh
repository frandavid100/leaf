#!/usr/bin/env bash
# Open the font and language choosers and type at once, then leave them with Escape.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
log=$(mktemp)
pid=
cleanup() { [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; rm -f "$log"; }
trap cleanup EXIT
wait_for() {
  for _ in $(seq 1 1200); do
    grep -q "$1" "$log" && return
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
  done
  grep -q "$1" "$log" || { cat "$log"; exit 1; }
}
"${command[@]}" --chooser402-ui-test > "$log" 2>&1 &
pid=$!
for step in font-1280 language-1280 font-480 language-480 toolbar row; do
  wait_for "CHOOSER402_READY $step "
  text=$(sed -n "s/^CHOOSER402_READY $step //p" "$log")
  window=$(xdotool search --onlyvisible --name '^Leaf Chooser402$' | head -n1)
  xdotool windowfocus --sync "$window" 2>/dev/null || true
  xdotool type --delay 60 "$text"
  wait_for "CHOOSER402_TYPED $step"
  [[ -z "${LEAF402_SHOTS:-}" ]] || scrot -o "$LEAF402_SHOTS/$step.png"
  xdotool key Escape
done
wait_for CHOOSER402_UI_OK
wait "$pid"; pid=
echo CHOOSER402_OK
