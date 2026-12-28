#!/usr/bin/env bash
# Run retest48-key-test.sh on the installed Flatpak, with the desktop portal's file chooser.
set -euo pipefail
export XDG_CURRENT_DESKTOP=GNOME
export LEAF48_APP_ID=${1:?Usage: retest48-installed-test.sh APP_ID BINARY OUTPUT}
export LEAF48_BINARY=${2:?Missing binary}
output=${3:?Missing output}
root=$(cd "$(dirname "$0")/.." && pwd)
export LEAF48_PARENT="$HOME/.var/app/$LEAF48_APP_ID/cache"
mkdir -p "$output" "$LEAF48_PARENT"
output=$(realpath "$output")
export LEAF48_EVIDENCE=$output
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT
cat > "$temporary/installed.sh" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
exec flatpak run --socket=x11 --nosocket=wayland \
  --env=LC_ALL=en_US.UTF-8 --env=LANGUAGE="${LANGUAGE:-en}" --env=GSK_RENDERER=cairo \
  --env=LEAF48_FOLDER="$LEAF48_FOLDER" --command=sh "$LEAF48_APP_ID" \
  -c 'export XDG_CONFIG_HOME="$LEAF48_FOLDER/config" XDG_STATE_HOME="$LEAF48_FOLDER/state"; exec "$@"' \
  leaf "$LEAF48_BINARY" "$@"
RUNNER
uid=$(id -u)
for language in en es; do
  session=()
  if [[ ${CI:-} == true ]]; then
    # A fresh runtime folder at the standard path, as in dictionary84-installed-test.sh.
    runtime=$(mktemp -d "${RUNNER_TEMP:-/tmp}/retest48-runtime.XXXXXX")
    session=(sudo -E unshare --mount --propagation private --
      bash -euc 'mount --bind "$1" "$2"; shift 2; exec setpriv "$@"'
      retest48-mount "$runtime" "${XDG_RUNTIME_DIR:?Missing runtime directory}"
      --reuid="$uid" --regid="$(id -g)" --init-groups --)
  fi
  mkdir -p "$output/$language"
  LEAF48_SHOTS="$output/$language" LANGUAGE=$language xvfb-run -a -s '-screen 0 1400x1100x24' \
    "${session[@]}" dbus-run-session -- timeout 240s \
    bash "$root/tools/retest48-key-test.sh" "$temporary/installed.sh"
done
echo RETEST48_INSTALLED_PORTAL_OK
