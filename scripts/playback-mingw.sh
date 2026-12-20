# Sourced by build-playback.sh only for Linux -> Windows x86-64.
# Keep target pkg-config isolated from Linux libraries and disable Meson downloads.
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig" PKG_CONFIG_PATH=
# mpv embeds Meson's command line. Keep the cross file and logical install
# prefix independent of both checkout and build paths.
cp "$scripts/mingw64.ini" mingw64.ini
meson_opts=(--cross-file mingw64.ini --wrap-mode=nodownload --strip)
logical=/runtime
stage=$PWD
# Use explicit linker controls even on binutils without reproducible defaults.
meson_opts+=("-Dc_link_args=['-Wl,--no-insert-timestamp']" "-Dcpp_link_args=['-Wl,--no-insert-timestamp']")
ff_opts=(--disable-zlib --enable-cross-compile --cross-prefix=x86_64-w64-mingw32-
         --pkg-config=pkg-config --target-os=mingw32 --arch=x86_64
         --extra-ldflags=-Wl,--no-insert-timestamp)

build_dependency() {
    local name=$1 pin url digest
    shift
    # Reuse upstream tarball digests only, not the Mac formulae or build IDs.
    pin=$(python3 -c 'import json, sys
with open(sys.argv[1]) as f:
    entry = json.load(f)[sys.argv[2]]
print(entry["source"], entry["sha256"])' "$scripts/../docs/playback-macos.json" "$name")
    read -r url digest <<< "$pin"
    mkdir "$name"
    fetch "${url##*/}" "$url" "$digest" "$name"
    meson setup "build-$name" "$name" "${meson_opts[@]}" --buildtype=release \
        --prefix="$prefix" --libdir=lib -Dauto_features=disabled -Ddefault_library=shared "$@"
    meson compile -C "build-$name" -j "$jobs"
    meson install -C "build-$name"
}

build_dependency dav1d -Denable_tools=false -Denable_tests=false
build_dependency freetype -Dzlib=internal
build_dependency fribidi -Ddocs=false -Dbin=false -Dtests=false
build_dependency harfbuzz -Dtests=disabled -Dutilities=disabled -Dsubset=disabled \
    -Draster=disabled -Dvector=disabled -Dgpu=disabled
build_dependency libass -Ddirectwrite=enabled
