#!/usr/bin/env bash
# Build the installed GTK library again, with AccessKit, and put it in its place.
#
# The GTK of MSYS2 and the one of Homebrew come without AccessKit, and without it the screen
# readers of Windows and macOS see nothing of what a window has. It is the same version with the
# same options, so Leaf is built as always; run this before making the package. From Posy's
# recipe for the three applications (posy-ui, packaging/gtk-accesskit.sh, fccd59b).
#
# gtk-accesskit.patch, also Posy's, lets them read the text of the page and hear the announcements,
# and keeps the program from closing or hanging with a screen reader on, as GTK 4.24 does alone.
# If it stops fitting a new GTK, this fails: bring Posy's new one rather than go without it.
#
# Needs curl, patch, meson, ninja, sassc and Rust; in MSYS2, shaderc and vulkan-headers too.
#
# Usage: gtk-accesskit.sh DIRECTORY   (it keeps the built library, for actions/cache)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
version=$(pkg-config --modversion gtk4)
case $(uname -s) in
Darwin)
    # As Homebrew's packages: for any release of this macOS.
    export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-$(sw_vers -productVersion | cut -d. -f1).0}
    installed=$(pkg-config --variable=libdir gtk4)/libgtk-4.1.dylib
    options=(-Dmacos-backend=true -Dx11-backend=false -Dmedia-gstreamer=disabled -Dvulkan=disabled) ;;
*)
    installed=$MINGW_PREFIX/bin/libgtk-4-1.dll
    options=(-Dwin32-backend=true -Dmedia-gstreamer=enabled -Dvulkan=enabled) ;;
esac
name=$(basename "$installed")
made=$out/$version/$name
if [[ ! -f $made ]]; then
    work=$(mktemp -d)
    cd "$work"
    url=https://download.gnome.org/sources/gtk/${version%.*}/gtk-$version
    curl -fsSLO --retry 3 "$url.tar.xz"
    curl -fsSL --retry 3 "$url.sha256sum" | grep "gtk-$version.tar.xz" > sum
    if command -v sha256sum > /dev/null; then sha256sum -c sum; else shasum -a 256 -c sum; fi
    tar -xJf "gtk-$version.tar.xz"
    cd "gtk-$version"
    if [[ $(uname -s) != Darwin ]]; then
        # MSYS2's own change to how letters are drawn.
        patch -Np1 -i "$here/windows/gtk-font-rendering.patch"
    fi
    patch -Np1 -i "$here/gtk-accesskit.patch"
    # GTK asks for AccessKit by its tag, which can move; the commit can't. Its Cargo.lock sets the rest.
    sed -i.bak 's/^revision = 0\.18\.0$/revision = 0c52a8ce2357bbeb927f90dc9a1c19c8ec1bd2c3/' subprojects/accesskit-c.wrap
    grep -Eq '^revision = [0-9a-f]{40}$' subprojects/accesskit-c.wrap || {
        echo "GTK $version asks for another AccessKit: write its commit here." >&2
        exit 1
    }
    meson setup build --buildtype=release --wrap-mode=nofallback --force-fallback-for=accesskit-c \
        -Daccesskit=enabled -Daccesskit-c:default_library=static \
        -Dbuild-examples=false -Dbuild-tests=false -Dbuild-testsuite=false -Dbuild-demos=false \
        -Dintrospection=disabled "${options[@]}"
    time ninja -C build "gtk/$name"
    mkdir -p "$out/$version"
    if [[ $(uname -s) == Darwin ]]; then strip -x "build/gtk/$name"; else strip "build/gtk/$name"; fi
    # Last, so that a library in the cache is always whole.
    cp "build/gtk/$name" "$made"
fi
ls -lL "$installed" "$made"
chmod u+w "$installed"
if [[ $(uname -s) == Darwin ]]; then
    id=$(otool -D "$installed" | tail -1)
    cat "$made" > "$installed"
    install_name_tool -id "$id" "$installed"
    # The paths to other libraries are whole; those to search are only for where it was built.
    # dylibbundler turns each into the same one, and macOS refuses a library that repeats it.
    otool -l "$installed" | awk '/cmd LC_RPATH/ {getline; getline; print $2}' | while read -r path; do
        install_name_tool -delete_rpath "$path" "$installed"
    done
    codesign --force --sign - "$installed"
else
    cp "$made" "$installed"
fi
summary=${GITHUB_STEP_SUMMARY:-/dev/null}
if command -v cygpath > /dev/null; then summary=$(cygpath -u "$summary"); fi
echo "GTK $version with AccessKit and gtk-accesskit.patch, for screen readers." | tee -a "$summary"
