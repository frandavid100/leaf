#!/usr/bin/env bash
# Save a file from a folder that refuses writing, as a browser download opened in Flatpak.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
app=${1:-$root/target/release/wordcraft-gnome}
work=$(mktemp -d)
trap 'chmod -R u+w "$work"; rm -rf "$work"' EXIT
mkdir "$work/source"
python3 "$root/tools/create_launch_fixture.py" "$work/source/read-only.docx"
chmod 400 "$work/source/read-only.docx"
chmod 500 "$work/source"
if touch "$work/source/probe" 2>/dev/null; then
  echo "This check needs a user that permissions apply to, not root." >&2
  exit 1
fi
XDG_CONFIG_HOME="$work/config" XDG_STATE_HOME="$work/state" GSK_RENDERER=cairo timeout 90s \
  "$app" --save-read-only-test "$work/source/read-only.docx" 2>&1 | tee "$work/log"
grep -q SAVE_READ_ONLY_UI_OK "$work/log"
