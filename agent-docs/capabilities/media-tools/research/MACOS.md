# Media Tools — macOS research

## Where the binaries come from

No official LGPL macOS build exists: BtbN covers Windows and Linux only, evermeet.cx's
licence configuration is unstated, and Homebrew's ffmpeg links dozens of dylibs
and is GPL. So `build-ffmpeg-macos.sh` builds the official source tarball
(`https://ffmpeg.org/releases/`), checked against a pinned SHA-256. The PGP
signature wasn't checked (no `gpg` on the build machine), so the pin is
trust-on-first-use over HTTPS.

## Flags, and what goes wrong without each

- `--disable-autodetect` then explicit `--enable-videotoolbox --enable-audiotoolbox
--enable-zlib --enable-iconv`: without it, configure links whatever is under
  `/opt/homebrew`, and the app runs on this Mac and nowhere else.
- No `--enable-gpl`, `--enable-nonfree`, `--enable-version3`: that is what keeps it LGPL.
- `--disable-network`: a playlist or URL inside a media file can't make the
  tool fetch anything. The app only reads local files.
- `-mmacosx-version-min=12.0`, matching the app template's `minimumSystemVersion`;
  without it a binary built on a new macOS can refuse older ones.
- arm64 and x86_64 built separately and joined with `lipo`. nasm is built from
  source into the build folder, since ffmpeg's x86 assembly needs it and an
  x86_64 build without it is much slower.

## Checks before it counts as built

- `otool -L` lists only `/usr/lib` and `/System/...`.
- `ffmpeg -L` says LGPL; `ffmpeg -buildconf` has no `--enable-gpl`.
- `ffmpeg -encoders` lists `h264_videotoolbox` and `hevc_videotoolbox`.
- The x86_64 binary runs under Rosetta (`arch -x86_64`).

## Not verified

Everything above is a plan until the script has run. Also: that tauri-bundler
signs sidecars with the hardened runtime, and notarisation.
