#!/usr/bin/env bash
set -euo pipefail
leaf_environment=()
for variable in LANGUAGE GDK_SCALE LEAF20_ACK_DIR LEAF19_ACK_DIR LEAF19_RANGE LEAF19_NARROW LEAF19_LARGE LEAF19_REFLOW; do
  if [[ -v "$variable" ]]; then leaf_environment+=(--env="$variable=${!variable}"); fi
done
# The narrow panel needs the toolbar's default places: an earlier test of the
# same installation can have moved tools, and that is remembered.
if [[ "${1:-}" == --followup19-* && -n "${LEAF19_ACK_PARENT:-}" ]]; then
  leaf_environment+=(--env="XDG_CONFIG_HOME=$(mktemp -d "$LEAF19_ACK_PARENT/leaf19-config.XXXXXX")")
fi
exec flatpak run "${leaf_environment[@]}" --socket=x11 --nosocket=wayland io.github.frandavid100.leaf "$@"
