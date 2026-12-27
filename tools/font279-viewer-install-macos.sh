#!/usr/bin/env bash
# Press Install in the real macOS Font Book for each style Leaf hands over (issue 279).
set -euo pipefail
binary=${1:?Missing executable}
export LEAF279_ACK_DIR="${RUNNER_TEMP:?}/font279"
mkdir -p "$LEAF279_ACK_DIR"
log="$LEAF279_ACK_DIR/leaf.log"
installed() { find "$HOME/Library/Fonts" /Library/Fonts -name "Poppins-$1.ttf" 2>/dev/null | grep .; }
"$binary" --font279-ui-test > "$log" 2>&1 &
app=$!
trap 'kill "$app" 2>/dev/null || true; cat "$log"' EXIT
for style in Regular Bold Italic BoldItalic; do
  for _ in $(seq 1 600); do
    if test -f "$LEAF279_ACK_DIR/ready-$style"; then break; fi
    kill -0 "$app"
    sleep 0.2
  done
  test -f "$LEAF279_ACK_DIR/ready-$style"
  for _ in $(seq 1 30); do
    if installed "$style"; then break; fi
    osascript <<'OSA' || true
tell application "System Events"
  if not (exists process "Font Book") then return "Font Book is not running"
  tell process "Font Book"
    repeat with w in windows
      if exists group 1 of w then
        set found to buttons of group 1 of w
        set described to ""
        repeat with b in found
          set described to described & " [" & (name of b as text) & "|" & (description of b as text) & "]"
        end repeat
        log "Buttons of " & (name of w as text) & ":" & described
        repeat with b in found
          if (name of b as text) starts with "Install" or (description of b as text) starts with "Install" then
            click b
            return "FONT279_VIEWER_INSTALL_ACTIVATED"
          end if
        end repeat
        -- The preview exposes its two buttons without a name: Cancel, then Install.
        if (count of found) is 2 then
          click item 2 of found
          return "FONT279_VIEWER_INSTALL_ACTIVATED (second button)"
        end if
      end if
    end repeat
    return "No Install button"
  end tell
end tell
OSA
    sleep 2
  done
  if ! installed "$style"; then
    pgrep -fl 'Font' || true
    osascript -e 'tell application "System Events" to tell process "Font Book" to get entire contents of windows' || true
    echo "The system font viewer did not install $style" >&2
    exit 1
  fi
  osascript -e 'tell application "Font Book" to quit' || true
  touch "$LEAF279_ACK_DIR/installed-$style"
done
wait "$app"
grep -q 'FONT279_SYSTEM_INSTALL_OK styles=Regular,Bold,Italic,BoldItalic' "$log"
