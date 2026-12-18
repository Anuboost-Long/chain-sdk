#!/usr/bin/env bash
# Builds the LGPL ffmpeg and ffprobe that `chain build` bundles on macOS:
# static, no GPL or non-free code, VideoToolbox hardware encoders, for
# arm64 and x86_64, plus a universal binary of each.
#
#   build-ffmpeg-macos.sh <output folder>
#
# The result is <output>/dist: ffmpeg-<arch>, ffprobe-<arch> for
# arm64, x86_64 and universal, plus NOTICE.txt (licence, exact source and
# configure line). See agent-docs/capabilities/media-tools/research/MACOS.md
# for why each flag is here.
set -euo pipefail

FFMPEG_VERSION="9.1"
FFMPEG_SHA256="1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433"
NASM_VERSION="2.16.03"
MIN_MACOS="12.0"

OUT="${1:?usage: build-ffmpeg-macos.sh <output folder>}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
JOBS="$(sysctl -n hw.ncpu)"
SOURCE_URL="https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VERSION}.tar.xz"

fetch() {
  local url="$1" file="$2"
  [ -f "$file" ] || curl --fail --location --silent --show-error --output "$file" "$url"
}

mkdir -p "$OUT/downloads" "$OUT/tools" "$OUT/dist"

fetch "$SOURCE_URL" "$OUT/downloads/ffmpeg.tar.xz"
ACTUAL_SHA256="$(shasum -a 256 "$OUT/downloads/ffmpeg.tar.xz" | cut -d' ' -f1)"
if [ "$ACTUAL_SHA256" != "$FFMPEG_SHA256" ]; then
  echo "ffmpeg source checksum mismatch: expected $FFMPEG_SHA256, got $ACTUAL_SHA256" >&2
  exit 1
fi

# nasm is what ffmpeg's x86 assembly needs; without it an x86_64 build is much slower.
if [ ! -x "$OUT/tools/bin/nasm" ]; then
  fetch "https://www.nasm.us/pub/nasm/releasebuilds/${NASM_VERSION}/nasm-${NASM_VERSION}.tar.xz" "$OUT/downloads/nasm.tar.xz"
  rm -rf "$OUT/tools/nasm-src" && mkdir -p "$OUT/tools/nasm-src"
  tar -xf "$OUT/downloads/nasm.tar.xz" -C "$OUT/tools/nasm-src" --strip-components=1
  (cd "$OUT/tools/nasm-src" && ./configure --prefix="$OUT/tools" >/dev/null && make -j"$JOBS" >/dev/null && make install >/dev/null)
fi
export PATH="$OUT/tools/bin:$PATH"

build_arch() {
  local arch="$1"
  local src="$OUT/build/$arch/src" prefix="$OUT/build/$arch/prefix"
  [ -x "$prefix/bin/ffmpeg" ] && [ -x "$prefix/bin/ffprobe" ] && return
  rm -rf "$OUT/build/$arch" && mkdir -p "$src"
  tar -xf "$OUT/downloads/ffmpeg.tar.xz" -C "$src" --strip-components=1
  local flags="-arch $arch -mmacosx-version-min=$MIN_MACOS"
  (
    cd "$src"
    # --disable-autodetect: never link whatever Homebrew has installed, so
    # the binary runs on a Mac that has none. Everything wanted is enabled
    # by name. No --enable-gpl, --enable-nonfree or --enable-version3.
    ./configure \
      --prefix="$prefix" \
      --arch="$arch" --target-os=darwin --enable-cross-compile \
      --cc="clang $flags" \
      --extra-cflags="$flags" --extra-ldflags="$flags" \
      --extra-libs="-liconv" \
      --disable-autodetect --disable-doc --disable-debug \
      --disable-ffplay --disable-network \
      --enable-static --disable-shared \
      --enable-zlib --enable-iconv \
      --enable-videotoolbox --enable-audiotoolbox \
      > "$OUT/build/$arch/configure.log"
    make -j"$JOBS" > "$OUT/build/$arch/make.log" 2>&1
    make install > "$OUT/build/$arch/install.log" 2>&1
  )
}

build_arch arm64
build_arch x86_64

for tool in ffmpeg ffprobe; do
  for arch in arm64 x86_64; do
    cp "$OUT/build/$arch/prefix/bin/$tool" "$OUT/dist/$tool-$arch"
    strip -x "$OUT/dist/$tool-$arch"
  done
  lipo -create "$OUT/dist/$tool-arm64" "$OUT/dist/$tool-x86_64" -output "$OUT/dist/$tool-universal"
done

{
  echo "FFmpeg ${FFMPEG_VERSION}, built for Chain apps. Licensed under the GNU LGPL, version 2.1 or later."
  echo
  echo "Source:     ${SOURCE_URL}"
  echo "SHA-256:    ${FFMPEG_SHA256}"
  echo "Built with: ./configure $(grep -m1 '^configuration:' <("$OUT/dist/ffmpeg-arm64" -version) | cut -d' ' -f2-)"
  echo
  echo "This build has no GPL or non-free code. FFmpeg is a separate program that the app starts; it is not linked into the app."
  echo "To replace it with your own build of the same source, replace the chain-ffmpeg and chain-ffprobe files beside the app's executable."
  echo
  cat "$OUT/build/arm64/src/COPYING.LGPLv2.1"
} > "$OUT/dist/NOTICE.txt"

echo "Built into $OUT/dist"
