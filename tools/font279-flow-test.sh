#!/usr/bin/env bash
# Missing-font notice in a clean home: no fonts, no font viewer and a proxy that fails or hangs.
set -euo pipefail
binary=$(realpath "${1:-target/release/wordcraft-gnome}")
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
cleanup() { kill "${proxy:-}" 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT
export HOME="$work/home" LEAF279_WORK="$work"
export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_STATE_HOME="$HOME/.local/state"
unset XDG_DATA_HOME SSL_CERT_FILE
mkdir -p "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME"
# A viewer installed on the test host must not answer for this account.
cat > "$XDG_CONFIG_HOME/mimeapps.list" <<'MIME'
[Removed Associations]
font/ttf=org.gnome.font-viewer.desktop;
font/sfnt=org.gnome.font-viewer.desktop;
application/x-font-ttf=org.gnome.font-viewer.desktop;
MIME
python3 "$root/tools/font279-proxy.py" "$work" &
proxy=$!
for _ in $(seq 1 50); do test ! -s "$work/port" || break; sleep 0.1; done
export HTTPS_PROXY="http://127.0.0.1:$(cat "$work/port")"
timeout -k 5s 120s "$binary" --font279-flow-ui-test 2>&1 | tee "$work/leaf.log"
grep -q FONT279_FLOW_OK "$work/leaf.log"
