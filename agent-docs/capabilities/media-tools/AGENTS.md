# Media Tools Capability — Agent Memory

Scope: `desktop.mediaTools.available/run/notice`, declared by
`package.json` `"chain.mediaTools"`. Requested by chronos
(`docs/chain-sdk-requests/01-bundled-media-tools.md` in the chronos repo).

## Decided

- **LGPL FFmpeg** (the user's decision, 5 Dec 2026): no GPL, nonfree or version3. No
  software H.264 or HEVC encoder as a result; macOS uses VideoToolbox.
- **Built by Chain from the official source release**, not downloaded from a third
  party. BtbN publishes LGPL builds for Windows and Linux only, its `latest`
  tag floats and dated tags expire after about two weeks, so a pinned URL and
  checksum breaks. macOS has no official LGPL build at all.
- **Tauri `bundle.externalBin` sidecars**: tauri-build copies `<name>-<triple>`
  beside the executable, in dev as in release. Sidecars are named
  `chain-ffmpeg` and `chain-ffprobe`, so a Linux package can't collide with
  `/usr/bin/ffmpeg`.
- **Resolved beside `current_exe()`, gated on the compiled `CHAIN_MEDIA_TOOLS`
  list, never `PATH`.** The shared dev target dir can hold another app's tool, so
  "the file exists" isn't enough.
- **Reuses `process-runner`'s run/kill-tree/bytes/`cwd` grant check**, with the
  command fixed to the bundled tool so a call can never reach `PATH`.
- **macOS slice first**; Windows and Linux wait for a place to host builds.
- Build flags are in `packages/cli/scripts/media-tools/build-ffmpeg-macos.sh`
  (research/MACOS.md explains each).

## Status

- [x] Contract (`CONTRACT.md`, `contract.ts`, `component.json`).
- [x] `build-ffmpeg-macos.sh` run (5 Dec 2026): LGPL, only system libraries,
      VideoToolbox encoders, x86_64 runs under Rosetta, a real `h264_videotoolbox`
      encode read back by both architectures. Output goes in
      `packages/cli/asset/media-tools/macos/` (git-ignored, not yet in the npm package).
- [x] `chain.mediaTools` validation, `externalBin`, `CHAIN_MEDIA_TOOLS`, binaries copied
      into `.chain/native/binaries/` (`packages/cli/src/mediaTools.ts`).
- [x] `crates/core/src/media_tools.rs` (parsing tests), template commands in `lib.rs`
      (run delegates to `process_runner_run`), `packages/sdk/src/media-tools.ts`.
- [x] A debug build with both tools declared puts `chain-ffmpeg`/`chain-ffprobe` beside
      the executable and they run (version 9.1).
- [ ] Not verified: `desktop.mediaTools.available/run` called from a running app, and which
      binary it resolved (Homebrew's ffmpeg is on this Mac's PATH).
- [ ] Verify tauri-bundler signs sidecars with the hardened runtime (needed for
      notarisation), and that a universal build accepts `chain-ffmpeg-universal-apple-darwin`.
- [ ] NOTICE.txt "Built with" embeds the build machine's `--prefix` path.
- [ ] Windows and Linux builds (need a host for pinned artifacts, and hardware encoder choices).
- [ ] `docs/FRAMEWORK_CANDIDATES.md` row; `npm publish` size (about 150 MB of binaries).
