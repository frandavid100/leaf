#!/usr/bin/env bash
# Leaf's test package: the same program with its own identity, so that it installs beside
# the published one with separate settings and recovery copies. See docs/CANDIDATES.md.
#
#   packaging/devel-bundle.sh target/release/wordcraft-gnome
#   packaging/devel-bundle.sh Leaf-0.1.0-beta.5-flatpark-x86_64.tar.xz
#
# It needs the flatpak command, and neither the GNOME runtime nor Flathub.
set -euo pipefail
source=$(realpath "${1:?Usage: devel-bundle.sh BINARY_OR_FLATPARK_ARCHIVE [OUTPUT_FOLDER]}")
out=${2:-dist}
mkdir -p "$out"
out=$(realpath "$out")
cd "$(dirname "$0")/.."
published=io.github.frandavid100.leaf
app_id=$published.Devel
runtime=$(sed -n 's/^runtime_version=//p' packaging/build-bundle.sh)
temporary=$(mktemp -d)
trap 'rm -rf "$temporary"' EXIT
work=$temporary/build
files=$work/files
share=$files/share
mkdir -p "$files" "$work/var"
case $source in
  *.tar.xz)
    version=$(basename "$source" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+(-(alpha|beta|rc)\.[0-9]+)?' | head -1)
    tar -xJf "$source" -C "$files" --no-same-owner
    ;;
  *)
    version=$(sed -n 's/^version=//p' packaging/build-bundle.sh)
    bash packaging/stage-files.sh "$source" "$files"
    strip --strip-unneeded "$files/bin/leaf"
    "$source" --language-data-licenses > "$share/licenses/$published/LANGUAGE_DATA.txt"
    ;;
esac
test -s "$share/licenses/$published/LANGUAGE_DATA.txt"
# An older program would ask for the published name on the bus, which Flatpak refuses.
grep -aqF "$app_id" "$files/bin/leaf" || { echo "This Leaf can't run as $app_id: it is older than its test package." >&2; exit 1; }
# Without file types it never becomes the default application, and it is still offered in
# Open With, under all the applications.
sed -e "s/^Icon=.*/Icon=$app_id/" -e 's/^Name=Leaf$/Name=Leaf Test\nName[es]=Leaf Prueba/' -e '/^MimeType=/d' \
  "$share/applications/$published.desktop" > "$share/applications/$app_id.desktop"
sed -e "s|<id>$published</id>|<id>$app_id</id>|" -e "s|$published.desktop|$app_id.desktop|" \
  -e 's|^  <name>Leaf</name>|  <name>Leaf Test</name>\n  <name xml:lang="es">Leaf Prueba</name>|' \
  "$share/metainfo/$published.metainfo.xml" > "$share/metainfo/$app_id.metainfo.xml"
grep -Fxq 'Name[es]=Leaf Prueba' "$share/applications/$app_id.desktop"
test "$(grep -c "$app_id" "$share/metainfo/$app_id.metainfo.xml")" = 2
rm "$share/applications/$published.desktop" "$share/metainfo/$published.metainfo.xml"
icons=$share/icons/hicolor
rm "$icons/scalable/apps/$published.svg"
install -Dm0644 "data/icons/devel/$app_id.svg" "$icons/scalable/apps/$app_id.svg"
mv "$icons/symbolic/apps/$published-symbolic.svg" "$icons/symbolic/apps/$app_id-symbolic.svg"
case $(file -b "$files/bin/leaf") in
  *x86-64*) arch=x86_64 ;;
  *aarch64*) arch=aarch64 ;;
  *) echo 'Unknown architecture' >&2; exit 1 ;;
esac
cat > "$work/metadata" <<METADATA
[Application]
name=$app_id
runtime=org.gnome.Platform/$arch/$runtime
sdk=org.gnome.Platform/$arch/$runtime
METADATA
mapfile -t permissions < packaging/flatpak-permissions.txt
flatpak build-finish --command=leaf "${permissions[@]}" "$work"
flatpak build-export --arch="$arch" "$temporary/repo" "$work" test
bundle=$out/Leaf-test-$version-$arch.flatpak
flatpak build-bundle --arch="$arch" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$temporary/repo" "$bundle" "$app_id" test
echo "$bundle"
