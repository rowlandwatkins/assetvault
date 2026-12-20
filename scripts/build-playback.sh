#!/usr/bin/env bash
# Opt-in experiment only. Builds shared libraries in a fresh scratch
# directory; does not change the system, Cargo config, app or release workflow.
set -euo pipefail
usage() { echo 'usage: bash scripts/build-playback.sh NEW-DIRECTORY [--windows|--private-macos] [--offline SOURCES]' >&2; exit 2; }
[[ $# -gt 0 && $1 != -* ]] || usage
work=$1
shift
target=native
case ${1:-} in
    --windows) target=windows; shift ;;
    --private-macos) target=private-macos; shift ;;
esac
offline=
if (( $# )); then
    [[ $# == 2 && $1 == --offline && -n $2 && -d $2 && ! -L $2 ]] || usage
    offline=$(cd -P -- "$2" && pwd -P)
fi
meson_opts=(--wrap-mode=nofallback)
if [[ -n $offline ]]; then meson_opts=(--wrap-mode=nodownload); fi
ff_opts=(--enable-zlib)
case "$(uname -s):$target" in
    Linux:native) tls=gnutls; audio=(-Dpulse=enabled -Dalsa=enabled) ;;
    Darwin:private-macos) [[ $(uname -m) == arm64 ]] || usage; tls=securetransport; audio=(-Dcoreaudio=enabled) ;;
    Darwin:native) tls=securetransport; audio=(-Dcoreaudio=enabled) ;;
    Linux:windows) tls=schannel; audio=(-Dwasapi=enabled -Dwin32-threads=enabled) ;;
    *) usage ;;
esac
jobs=${JOBS:-6}
[[ "$jobs" =~ ^[1-9][0-9]*$ ]] || exit 1
scripts=$(cd "$(dirname "$0")" && pwd -P)
umask 077
mkdir -- "$work"
cd -P -- "$work"
if [[ "$PWD" =~ [[:space:]] ]]; then
    echo 'Use a build path without whitespace for FFmpeg.' >&2
    exit 1
fi
prefix="$PWD/runtime"
fetch() {
    local archive=$1 url=$2 expected=$3 actual
    if [[ -n $offline ]]; then
        [[ -f $offline/$archive && ! -L $offline/$archive ]] || {
            echo "Missing or redirected offline source: $archive" >&2; exit 1
        }
        cp "$offline/$archive" "$archive"
    else
        curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 "$url" -o "$archive"
    fi
    if command -v sha256sum >/dev/null; then
        actual=$(sha256sum "$archive")
    else
        actual=$(shasum -a 256 "$archive")
    fi
    [[ "${actual%% *}" == "$expected" ]] || { echo "Bad digest: $archive" >&2; exit 1; }
    if [[ $# == 4 ]]; then
        tar -xf "$archive" --no-same-owner --strip-components=1 -C "$4"
    else
        tar -xf "$archive" --no-same-owner
    fi
}
fetch ffmpeg-9.1.tar.xz https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz \
    1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
fetch mpv-0.42.0.tar.gz https://codeload.github.com/mpv-player/mpv/tar.gz/refs/tags/v0.42.0 \
    bcfebbfa2b65a6d88dc97ea18117831072373e38b5785a2afb874ed4df5070dd

if [[ $tls == securetransport ]]; then
    # CoreAudio needs the CFString helpers even without the Cocoa/Swift UI.
    patch -d mpv-0.42.0 -p1 < "$scripts/mpv-0.42.0-coreaudio.patch"
fi
fetch libplacebo-v7.387.0.tar.bz2 https://code.videolan.org/videolan/libplacebo/-/archive/v7.387.0/libplacebo-v7.387.0.tar.bz2 \
    14ceeeb14d1c08fcdb1a782a06129da11f842c6fddbf3a43c1c4061406ad03d2
# Both libplacebo's stubs and mpv's public headers can consume Vulkan headers.
vk=libplacebo-v7.387.0/3rdparty/Vulkan-Headers
fetch Vulkan-Headers-vulkan-sdk-1.4.363.0.tar.gz https://codeload.github.com/KhronosGroup/Vulkan-Headers/tar.gz/refs/tags/vulkan-sdk-1.4.363.0 \
    4a078be12bef21cfebc09d878b77a63cff9d68f899254a0b00d0e37ef73e7f7e "$vk"
export SOURCE_DATE_EPOCH=1767225600 LC_ALL=C TZ=UTC
logical=/runtime
stage=$PWD
if [[ $tls == schannel ]]; then
    source "$scripts/playback-mingw.sh"
    meson_opts+=("-Dc_args=-I../$vk/include" "-Dcpp_args=-I../$vk/include")
else
    # Explicit Meson c_args override CFLAGS. Supply both options together,
    # without recording the absolute build path in meson.build_options().
    export CFLAGS="-I../$vk/include -ffile-prefix-map=$PWD=. ${CFLAGS:-}"
    export CXXFLAGS="-I../$vk/include -ffile-prefix-map=$PWD=. ${CXXFLAGS:-}"
    if [[ $tls == securetransport ]]; then
        ff_opts+=(--install-name-dir=@loader_path --extra-ldflags=-Wl,-headerpad_max_install_names)
    fi
fi
# Only the development metadata needs to point to this particular scratch root.
relocate_pc() {
    python3 - "$prefix" "$@" <<'PY'
from pathlib import Path
import sys
for name in sys.argv[2:]:
    path = Path(name)
    path.write_text(path.read_text().replace('=/runtime', '=' + sys.argv[1]))
PY
}
install_meson() {
    local build=$1 name=$2 dylib=$3
    meson install -C "$build" --destdir "$stage"
    relocate_pc "$prefix/lib/pkgconfig/$name.pc"
    if [[ $tls == securetransport ]]; then
        install_name_tool -id "@loader_path/$dylib" "$prefix/lib/$dylib"
        codesign --force --sign - "$prefix/lib/$dylib"
    fi
}
if [[ $target == private-macos ]]; then
    source "$scripts/playback-private-macos.sh"
fi
# mpv needs libplacebo even for the software render API, but not its GPU backends.
meson setup plbuild libplacebo-v7.387.0 --prefix="$logical" --libdir=lib --buildtype=release \
    "${meson_opts[@]}" -Dauto_features=disabled -Ddemos=false -Dvulkan=disabled \
    -Dopengl=disabled -Dd3d11=disabled -Dshaderc=disabled -Dglslang=disabled -Dlcms=disabled
meson compile -C plbuild -j "$jobs"
install_meson plbuild libplacebo libplacebo.387.dylib
for feature in VULKAN OPENGL D3D11 SHADERC GLSLANG LCMS; do
    grep -qx "#undef PL_HAVE_$feature" "$prefix/include/libplacebo/config.h" || {
        echo "Unexpected libplacebo feature configuration: $feature" >&2
        exit 1
    }
done

mkdir ffbuild
(
    cd ffbuild
    ../ffmpeg-9.1/configure --prefix="$logical" --enable-shared --disable-static \
        --disable-autodetect --disable-gpl --disable-version3 --disable-nonfree \
        --disable-doc --disable-programs --disable-debug --disable-avdevice \
        --disable-everything --enable-"$tls" --enable-libdav1d "${ff_opts[@]}" \
        --enable-protocol=file,http,https,tcp,tls \
        --enable-demuxer=mov,matroska,yuv4mpegpipe \
        --enable-decoder=h264,hevc,vp8,vp9,libdav1d,rawvideo,wrapped_avframe,aac,mp3float,opus,vorbis,flac,pcm_s16le \
        --enable-parser=h264,hevc,av1,vp8,vp9,aac,mpegaudio,opus,vorbis,flac \
        --enable-filter=buffer,buffersink,abuffer,abuffersink,format,aformat,aresample,scale,anull,null,volume,pan,atempo,transpose,hflip,vflip,crop,split,asplit \
        --enable-bsf=av1_frame_split,av1_frame_merge,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata
    for flag in GPL VERSION3 NONFREE; do grep -qx "#define CONFIG_$flag 0" config.h; done
    for flag in HTTPS_PROTOCOL H264_DECODER VP9_DECODER LIBDAV1D_DECODER AAC_DECODER OPUS_DECODER; do
        grep -qx "#define CONFIG_$flag 1" config_components.h
    done
    make -j"$jobs"
    make install DESTDIR="$stage"
)
relocate_pc "$prefix"/lib/pkgconfig/lib{av*,sw*}.pc
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
for lib in libplacebo libavcodec libavfilter libavformat libavutil libswresample libswscale; do
    [[ "$(pkg-config --variable=prefix "$lib")" == "$prefix" ]] || exit 1
done
if [[ $tls == schannel ]]; then
    # libplacebo assertions embed wide __FILE__ strings. Meson records all
    # command-line options inside mpv, so expand the root in a machine file.
    printf '%s\n' '[binaries]' "c = ['x86_64-w64-mingw32-gcc', '-ffile-prefix-map=@DIRNAME@=.']" > mpv-paths.ini
    meson_opts+=(--cross-file mpv-paths.ini)
fi
meson setup mpbuild mpv-0.42.0 --prefix="$logical" --libdir=lib --buildtype=release \
    "${meson_opts[@]}" -Dauto_features=disabled -Dgpl=false -Dbuild-date=false \
    -Dcplayer=false -Dlibmpv=true -Dlua=disabled -Dgl=disabled "${audio[@]}"
for flag in GPL LUA JAVASCRIPT CPLUGINS; do grep -qx "#define HAVE_$flag 0" mpbuild/config.h; done
if [[ $tls != schannel ]]; then
    # Meson strips this on install, too late to prevent layout and ID changes.
    python3 "$scripts/playback-repro.py" --prepare-link "$PWD"
fi
meson compile -C mpbuild -j "$jobs"
install_meson mpbuild mpv libmpv.2.dylib
python3 "$scripts/playback-repro.py" --headers "$PWD" > vulkan-headers.json
if [[ $target == private-macos ]]; then
    python3 "$scripts/playback-repro.py" --audit-private "$prefix/lib" > private-loads.json
fi
if [[ $tls == securetransport ]]; then
    nm -m "$prefix/lib/libmpv.2.dylib" > mpbuild/symbols.txt
    if grep 'dynamically looked up' mpbuild/symbols.txt; then
        echo 'Unresolved flat-namespace symbols in libmpv' >&2
        exit 1
    fi
fi
if [[ $tls == schannel ]]; then
    grep -qx '#define CONFIG_SCHANNEL 1' ffbuild/config.h
    grep -qx '#define HAVE_W32THREADS 1' ffbuild/config.h
    grep -qx '#define HAVE_WASAPI 1' mpbuild/config.h
    grep -qx '#define HAVE_WIN32_THREADS 1' mpbuild/config.h
    test -s "$prefix/lib/libmpv.dll.a"
    printf 'Windows test DLLs: %s/bin (stage with scripts/playback-pe.py)\n' "$prefix"
fi
printf 'Experimental libraries: %s/lib\nInspect resolved dependencies before use. Not a distribution package.\n' "$prefix"
