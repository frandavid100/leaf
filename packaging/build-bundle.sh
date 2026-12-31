#!/usr/bin/env bash
# GitHub alpha bundle from the tested native build. Not a Flathub manifest.
set -euo pipefail
app_id=io.github.frandavid100.leaf
runtime_version=51
version=0.1.0-beta.2
# The Rust binary, the runtime and the package all follow the machine that builds.
arch=$(uname -m)
binary=${1:?Usage: build-bundle.sh TESTED_BINARY}
work=flatpak-build
repo=flatpak-repo
out=dist
python tools/release_metadata.py --check
mkdir -p "$out"
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak --user install -y --noninteractive flathub "org.gnome.Platform//$runtime_version"
# No SDK compilation is performed here; the tested Ubuntu-built executable is staged.
flatpak build-init "$work" "$app_id" org.gnome.Platform org.gnome.Platform "$runtime_version"
bash packaging/stage-files.sh "$binary" "$work/files"
# The packaging host need not have GTK: inspect the staged binary in its runtime.
flatpak build "$work" /app/bin/leaf --language-data-licenses > "$work/files/share/licenses/$app_id/LANGUAGE_DATA.txt"
test -s "$work/files/share/licenses/$app_id/LANGUAGE_DATA.txt"
# Portals grant individual documents. Network is used only for explicit font downloads.
mapfile -t permissions < packaging/flatpak-permissions.txt
flatpak build-finish --command=leaf "${permissions[@]}" "$work"
# FlatPark extracts these /app contents at /app/extra/leaf; keep the archive root
# at bin/ and share/. Resource lookup must remain relative to the executable.
tar -C "$work/files" -cJf "$out/Leaf-$version-flatpark-$arch.tar.xz" .
flatpak build-export "$repo" "$work" alpha
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo "$repo" "$out/Leaf-$version-$arch.flatpak" "$app_id" alpha
if test -f prior-release/Leaf-0.1.0-alpha.38-x86_64.flatpak; then
  flatpak --user install -y --noninteractive prior-release/Leaf-0.1.0-alpha.38-x86_64.flatpak
  # Seed persistent data without starting a document portal outside the smoke-test bus.
  mkdir -p "$HOME/.var/app/$app_id/data"
  printf retained > "$HOME/.var/app/$app_id/data/upgrade-test"
fi
flatpak --user install -y --noninteractive "$out/Leaf-$version-$arch.flatpak"
if test -f prior-release/Leaf-0.1.0-alpha.38-x86_64.flatpak; then
  grep -q retained "$HOME/.var/app/$app_id/data/upgrade-test"
  echo FLATPAK_UPGRADE_OK
fi
flatpak --user info --show-metadata "$app_id" > "$out/flatpak-metadata.txt"
flatpak --user info --show-runtime "$app_id" > "$out/runtime.txt"
flatpak --user remote-info --show-commit flathub "org.gnome.Platform//$runtime_version" > "$out/runtime-commit.txt"
printf '%s\n' "${LEAF_SOURCE_COMMIT:-${GITHUB_SHA:-local-build}}" > "$out/source-commit.txt"
cp packaging/INSTALL.md "$out/INSTALL.md"
