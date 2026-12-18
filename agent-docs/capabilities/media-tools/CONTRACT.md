# Media Tools Capability — Contract

## What this is

`desktop.mediaTools` runs `ffmpeg` and `ffprobe` that ship **inside the app**,
so a user never installs them. Requested by chronos (request 01). It is
not `desktop.processRunner`, which finds programs on `PATH`, and not
`desktop.packages`, which refuses native binaries.

## Declaring tools

```json
"chain": { "mediaTools": ["ffmpeg", "ffprobe"] }
```

- Only `ffmpeg` and `ffprobe` are accepted; anything else fails the build with
  a message naming the entry. Declaring none ships none.
- `chain build` puts each declared tool beside the app's executable, signed
  with the app, for every target it builds.
- `chain dev` uses the same files, so a call behaves the same in dev and in a
  release build.
- The list is compiled into the app (`CHAIN_MEDIA_TOOLS`, like
  `CHAIN_READ_ONLY_FOLDERS`). A tool the app didn't declare is never run, even if
  a file with that name exists.

## `available(tool)`

Resolves `{ available: true, version, license, encoders, hardwareEncoders }`, or
`{ available: false, reason, why }` with `reason` `NOT_DECLARED` or
`NOT_BUNDLED` and a plain sentence for the person. It runs the tool once
(`-version`, and for ffmpeg `-encoders`) and caches the answer. An app shows
`why`, not a failed spawn. It never rejects for a missing tool.

`encoders` lists every encoder name the shipped ffmpeg has (empty for
ffprobe), so an app can pick `h264_videotoolbox` and fall back to something else
before an export starts instead of failing in the middle. `hardwareEncoders`
is the subset that uses hardware (macOS: `h264_videotoolbox`,
`hevc_videotoolbox`, `prores_videotoolbox`). Whether the machine's hardware
can use one is only known by trying; the tool's own error says so.

## `run(tool, args, onOutput, options?)`

- Starts the bundled tool with exactly `args`. Chain adds no argument, so the
  app owns every ffmpeg option (the request's "not asked for": no wrappers).
- The tool is resolved beside the app's executable. It is **never** looked up
  on `PATH`, and a different `ffmpeg` on the machine is never used.
- One argument is one argv element, never a shell string.
- File arguments are absolute paths inside a `desktop.folders` grant
  (including `appFolder("temp")`); `cwd`, if given, is checked the same
  way. The tool itself is not sandboxed: a path argument outside every grant
  is the app's mistake, and what Chain checks is `cwd` only. An app builds its
  paths from grants.
- `onOutput` gets text, or raw bytes with `output: "bytes"` (frames piped out of
  ffmpeg). Decoding, byte-splitting and backpressure are `desktop.processRunner`'s.
- The handle's `kill()` stops the tool and everything it started, and
  rejects `TIMEOUT` if any of it outlives 5 s. `exited` resolves
  `{ code, killed }` however the tool ends and never rejects. A killed export
  leaves a partial output file: removing it is the app's job.
- Rejects `UNSUPPORTED` when `available()` is false.
- ffmpeg's network protocols are disabled in the shipped build, so a playlist
  or URL inside a media file can't make it fetch anything.

## `notice()`

Resolves `{ license, licenseText, sourceUrl, configuration }` for the app's
notices screen: what the licence requires of an app that ships the tool. It
rejects `UNSUPPORTED` when no tool is bundled.

## Which build ships, and its licence

- **FFmpeg, LGPL 2.1 or later**, built by Chain from the official source release
  with no `--enable-gpl`, `--enable-nonfree` or `--enable-version3`
  (decided by the user, 5 Dec 2026). The exact version, source URL, SHA-256 and
  configure line are in the bundle's `NOTICE.txt` and returned by `notice()`.
- Because it is LGPL and a separate program (not linked into the app), an app
  must show the licence notice and the source link, and must let a user
  replace the tool's files with their own build of the same source. The files
  sit beside the executable and are not otherwise protected.
- **What an LGPL build lacks**: no libx264 or libx265, so there is **no software
  H.264 or HEVC encoder**. macOS exports use the hardware encoders
  (`h264_videotoolbox`, `hevc_videotoolbox`). Windows and Linux builds would need
  hardware encoders (NVENC, AMF, QSV) or libopenh264, and don't exist yet. An app
  that needs software H.264 everywhere can't get it from this capability, so an
  app checks `encoders` and never assumes H.264 exists. `libopenh264` (BSD
  licence, usable in an LGPL build) is the likely software fallback for Windows
  and Linux if a release needs it; it isn't built, and the contract promises none.
  Native AAC, MPEG-4, ProRes, FLAC and PCM are available everywhere.

## Errors (`ChainErrorCode`)

- `UNSUPPORTED` — the tool isn't available (`available()` says why), or the call
  ran outside a Chain app.
- `NOT_GRANTED` — `cwd` outside every grant.
- `INVALID_ARGUMENT` — a `cwd` that isn't an existing folder.
- `TIMEOUT` — `kill()`: something outlived 5 s.
- `NATIVE_FAILURE` — anything else, including a tool that can't start. A tool that
  starts and fails is not an error: it exits with a code.

## Non-goals

- **No wrappers for ffmpeg options**, presets, progress parsing or a transcode
  queue. The app builds every argument and reads the output.
- **No other tools** (whisper.cpp, yt-dlp). Transcription is `desktop.speech`.
- **No `PATH` fallback**, ever. A machine without ffmpeg works; a machine with a
  different one is ignored.
- **No downloading at run time.** The tools are in the app when it ships.
- **No software H.264 or HEVC** (see above).
- **No updating the tools** apart from shipping a new app version.
