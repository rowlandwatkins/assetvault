# Sourced only for the experimental Apple Silicon private dependency profile.
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig" PKG_CONFIG_PATH=
unset CPATH LIBRARY_PATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH PKG_CONFIG_SYSROOT_DIR

mac_dependency() {
    local name=$1 stem=$2 pin url digest library build
    shift 2
    build=build-$name
    pin=$(python3 -c 'import json, sys
with open(sys.argv[1]) as f:
    entry = json.load(f)[sys.argv[2]]
print(entry["source"], entry["sha256"])' "$scripts/../docs/playback-macos.json" "$name")
    read -r url digest <<< "$pin"
    mkdir "$name"
    fetch "${url##*/}" "$url" "$digest" "$name"
    meson setup "$build" "$name" --wrap-mode=nodownload --buildtype=release \
        --prefix="$logical" --libdir=lib -Dauto_features=disabled -Ddefault_library=shared "$@"
    if [[ $name == libass ]]; then
        python3 "$scripts/playback-repro.py" --prepare-ass "$PWD"
    fi
    meson compile -C "$build" -j "$jobs"
    meson install -C "$build" --destdir "$stage"
    relocate_pc "$prefix"/lib/pkgconfig/*.pc
    library="$prefix/lib/lib$stem.dylib"
    test -L "$library"
    library="$prefix/lib/$(readlink "$library")"
    install_name_tool -id "@loader_path/${library##*/}" "$library"
    codesign --force --sign - "$library"
}

mac_dependency dav1d dav1d -Denable_tools=false -Denable_tests=false
# FreeType's combo option ignores auto_features and can discover Homebrew
# HarfBuzz through CMake even with an isolated pkg-config search path.
mac_dependency freetype freetype -Dzlib=system -Dharfbuzz=disabled
mac_dependency fribidi fribidi -Ddocs=false -Dbin=false -Dtests=false
mac_dependency harfbuzz harfbuzz -Dtests=disabled -Dutilities=disabled -Dsubset=disabled \
    -Draster=disabled -Dvector=disabled -Dgpu=disabled
mac_dependency libass ass -Dcoretext=enabled
for dep in dav1d freetype2 fribidi harfbuzz libass; do
    [[ $(pkg-config --variable=prefix "$dep") == "$prefix" ]] || exit 1
done
