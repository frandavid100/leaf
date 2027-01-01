#!/usr/bin/env bash
# Insert, change, place and delete a chart in the real window.
set -euo pipefail
runner=${1:-./target/release/wordcraft-gnome}
command=("$runner"); [[ "$runner" != *.sh ]] || command=(bash "$runner")
while read -r line; do
  echo "$line"
  if [[ "$line" == CHARTS03_SHOT\ * && -n "${LEAF48_SHOTS:-}" ]]; then
    sleep .7; scrot -o "$LEAF48_SHOTS/${line#CHARTS03_SHOT }.png"
  fi
done < <("${command[@]}" --charts03-ui-test 2>&1; echo "EXIT $?") | tee /dev/stderr | grep -q CHARTS03_UI_OK
echo CHARTS03_OK
