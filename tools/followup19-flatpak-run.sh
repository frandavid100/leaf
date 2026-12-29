#!/usr/bin/env bash
set -euo pipefail
leaf_environment=()
for variable in LANGUAGE GDK_SCALE LEAF20_ACK_DIR LEAF19_ACK_DIR LEAF19_RANGE LEAF19_NARROW LEAF19_LARGE LEAF19_REFLOW; do
  if [[ -v "$variable" ]]; then leaf_environment+=(--env="$variable=${!variable}"); fi
done
app_id=io.github.frandavid100.leaf
if [[ "${1:-}" == --followup19-* ]]; then
  # The narrow panel needs the toolbar's default places: an earlier test of the
  # same installation can have moved tools, and that is remembered. Flatpak
  # ignores --env=XDG_CONFIG_HOME, so it is set inside the sandbox.
  exec flatpak run "${leaf_environment[@]}" --socket=x11 --nosocket=wayland --command=sh "$app_id" \
    -c 'export XDG_CONFIG_HOME=$(mktemp -d); exec /app/bin/leaf "$@"' leaf "$@"
fi
exec flatpak run "${leaf_environment[@]}" --socket=x11 --nosocket=wayland "$app_id" "$@"
