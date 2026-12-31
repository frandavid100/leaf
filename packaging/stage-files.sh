#!/usr/bin/env bash
# The files of Leaf's Flatpak, for the published package and for the test one.
set -euo pipefail
app_id=io.github.frandavid100.leaf
binary=${1:?Usage: stage-files.sh BINARY DESTINATION}
files=${2:?Usage: stage-files.sh BINARY DESTINATION}
install -Dm0755 "$binary" "$files/bin/leaf"
python tools/update_translations.py --check --compile
mkdir -p "$files/share/locale"
cp -R po/locale/. "$files/share/locale/"
install -Dm0644 data/io.github.frandavid100.leaf.desktop "$files/share/applications/$app_id.desktop"
install -Dm0644 data/io.github.frandavid100.leaf.metainfo.xml "$files/share/metainfo/$app_id.metainfo.xml"
install -Dm0644 data/icons/hicolor/scalable/apps/io.github.frandavid100.leaf.svg "$files/share/icons/hicolor/scalable/apps/$app_id.svg"
install -Dm0644 data/icons/hicolor/symbolic/apps/io.github.frandavid100.leaf-symbolic.svg "$files/share/icons/hicolor/symbolic/apps/$app_id-symbolic.svg"
for icon in data/icons/hicolor/scalable/actions/*-symbolic.svg; do
  install -Dm0644 "$icon" "$files/share/icons/hicolor/scalable/actions/$(basename "$icon")"
done
install -Dm0644 data/icons/NAUTILUS_SOURCES.md "$files/share/licenses/$app_id/NAUTILUS_SOURCES.md"
install -Dm0644 data/icons/ICON_DEV_KIT_LICENSE.md "$files/share/licenses/$app_id/ICON_DEV_KIT_LICENSE.md"
mkdir -p "$files/share/hunspell" "$files/share/licenses/$app_id/dictionaries"
cp data/dictionaries/*.aff data/dictionaries/*.dic "$files/share/hunspell/"
cp data/dictionaries/LICENSE.md data/dictionaries/GPLv3.txt data/dictionaries/README_hunspell_es.txt data/dictionaries/SOURCE.md data/dictionaries/SHA256SUMS "$files/share/licenses/$app_id/dictionaries/"
install -Dm0644 data/THEME_SELECTOR_SOURCES.md "$files/share/licenses/$app_id/THEME_SELECTOR_SOURCES.md"
install -Dm0644 LICENSE "$files/share/licenses/$app_id/LICENSE"
install -Dm0644 docs/AI_ASSISTANCE.md "$files/share/doc/leaf/AI_ASSISTANCE.md"
cp -R --no-preserve=mode vendor/licenses/WordCraft vendor/licenses/craft-libs "$files/share/licenses/"
