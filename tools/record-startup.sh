#!/usr/bin/env bash
# Write packaging/startup-functions.txt again: the functions of Leaf that run as it opens, and then
# as documents are opened, written in and saved (see tools/link_in_order.py).
#
#   cargo rustc --release --locked --features gui --bin wordcraft-gnome -- -C strip=none
#   tools/record-startup.sh target/release/wordcraft-gnome DOCUMENT...
#
# Give it documents of several kinds: a letter, a long one, one with pictures, one with tables, an
# ODT. They are copied first. Needs x86-64 Linux, gcc, Xvfb, openbox, xdotool and D-Bus.
set -euo pipefail
program=$(readlink -f "${1:?Usage: record-startup.sh PROGRAM DOCUMENT...}"); shift
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -r -- "${work:?}"' EXIT
gcc -O2 -o "$work/record" "$here/tools/record_functions.c"
python3 "$here/tools/link_in_order.py" --addresses "$program" > "$work/addresses"

# run NUMBER SECONDS [DOCUMENT]
run() {
  local home="$work/$1"; mkdir -p "$home"
  local document=()
  if [ $# = 3 ]; then cp "$3" "$home/"; document=("$home/$(basename "$3")"); fi
  env HOME="$home" XDG_CONFIG_HOME="$home/c" XDG_DATA_HOME="$home/d" XDG_STATE_HOME="$home/s" \
    XDG_RUNTIME_DIR="$home" GSK_RENDERER=cairo WORK="$work" RUN="$1" \
    xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- bash -c '
      openbox > /dev/null 2>&1 &
      sleep 1
      if [ $# = 3 ]; then
        (
          sleep 9
          xdotool mousemove 800 500 click 1; sleep 1
          xdotool type --delay 120 "Hello wrld, this is a test. "
          xdotool key Return BackSpace ctrl+b
          xdotool type --delay 120 "bold"
          xdotool key ctrl+z Page_Down Page_Down Up; sleep 2
          xdotool key ctrl+s
        ) &
      fi
      "$WORK/record" "$WORK/addresses" "$WORK/$RUN.run" "$@"' _ "$2" "$program" "${document[@]}" \
    > /dev/null 2>&1 || true
  echo "$(wc -l < "$work/$1.run") functions: ${3:-an empty document}"
}

run 00 12
runs=("$work/00.run")
number=1
for document; do
  name=$(printf %02d "$number"); number=$((number + 1))
  run "$name" 28 "$document" &
  runs+=("$work/$name.run")
  [ $((number % 4)) != 0 ] || wait
done
wait
python3 "$here/tools/link_in_order.py" --names "$program" "${runs[@]}" > "$work/list"
cp "$work/list" "$here/packaging/startup-functions.txt"
wc -l "$here/packaging/startup-functions.txt"
