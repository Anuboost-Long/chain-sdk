# Agent Docs

One folder per shipped feature of this repo (`chain-sdk`), written for
whoever — human or AI agent — needs to use, extend, or debug it without
re-deriving how it works from scratch. Split into two groups:

- **`framework/`** — the fixed pieces of Chain itself: the CLI, the SDK,
  Chain Core, visual identity. There's one of each.
- **`capabilities/`** — the pluggable modules (`platform`, `storage`, ...),
  mirroring `capabilities/<name>/` by name. Each capability folder here
  also holds its `AGENTS.md` (build-time memory) and `CONTRACT.md`
  (semantic contract) — a different _kind_ of doc from the `README.md`
  below (see root `AGENTS.md`), kept alongside it so `capabilities/<name>/`
  itself stays code-only (`contract.ts`, `component.json`, `tests/`).

## Convention

Every feature gets a `README.md` (under `framework/<name>/` or
`capabilities/<name>/`, whichever it is) with exactly these three
sections:

1. **How it works** — the mechanism, in plain terms. Not a copy of the
   code; the _why_ and the _shape_.
2. **How to use it** — the actual commands / imports / API calls a
   developer runs.
3. **Files to check** — where to look first when something breaks or
   needs extending, one line each on what that file is responsible for.

**When you add or materially change a feature, add or update its
`README.md` in the same change, and add it to the index below.** This is
a standing instruction, not a one-time task — it repeats for every
feature added to this SDK.

## Index

| Feature                  | Folder                                                                  | What it is                                                                                                                                                                               |
| ------------------------ | ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Chain CLI                | [`framework/command/`](framework/command/README.md)                     | `chain init`/`dev`/`build`/`update`/`doctor`, `--help`, `--version`                                                                                                                      |
| Chain SDK                | [`framework/sdk/`](framework/sdk/README.md)                             | `@chain/sdk` — the public TS API apps import                                                                                                                                             |
| Visual identity          | [`framework/brand/`](framework/brand/README.md)                         | Chain logo assets and usage                                                                                                                                                              |
| Documentation site       | [`framework/site/`](framework/site/README.md)                           | `site/` — the public Next.js docs site for app developers                                                                                                                                |
| Chain Core               | [`framework/core/`](framework/core/README.md)                           | `crates/core` — the Rust coordination crate                                                                                                                                              |
| Platform capability      | [`capabilities/platform/`](capabilities/platform/README.md)             | `desktop.platform.getInfo()` end-to-end slice                                                                                                                                            |
| Storage capability       | [`capabilities/storage/`](capabilities/storage/README.md)               | `desktop.storage` — SQLite: migrations, typed table(), transactions                                                                                                                      |
| Files capability         | [`capabilities/files/`](capabilities/files/README.md)                   | `desktop.files` — managed local blob storage (write/read/url/delete)                                                                                                                     |
| Http capability          | [`capabilities/http/`](capabilities/http/README.md)                     | `desktop.http` — native-side HTTP requests, axios-style (method, headers, params, body)                                                                                                  |
| AgentServer capability   | [`capabilities/agent-server/`](capabilities/agent-server/README.md)     | `desktop.agentServer` — a local 127.0.0.1-only HTTP listener so external AI agents can call into the app                                                                                 |
| ProcessRunner capability | [`capabilities/process-runner/`](capabilities/process-runner/README.md) | `desktop.processRunner` — spawn an executable (optionally in a granted folder, with extra env) and stream its stdout/stderr back; stdin writes; kills the whole tree                     |
| Credentials capability   | [`capabilities/credentials/`](capabilities/credentials/README.md)       | `desktop.credentials` — short text secrets in the OS credential store (macOS keychain), scoped to the app; never a file fallback                                                         |
| SqlServer capability     | [`capabilities/sql-server/`](capabilities/sql-server/README.md)         | `desktop.sqlServer` — SQL Server connections, sessions and streamed query results (PRINT, multiple result sets, exact types, server-side cancel) over a fork of tiberius                 |
| Folders capability       | [`capabilities/folders/`](capabilities/folders/README.md)               | `desktop.folders` — real paths in folders the user picked or dropped, plus declared read-only folders and the app's own data/temp folders: list, read, atomic write, move, delete, watch |
| Attention capability     | [`capabilities/attention/`](capabilities/attention/README.md)           | `desktop.attention` — window focus, system notifications whose click brings the window back, one Dock bounce                                                                             |
| PageZoom capability      | [`capabilities/page-zoom/`](capabilities/page-zoom/README.md)           | `desktop.pageZoom` — browser-style page zoom of the calling window: real reflow, sharp canvases                                                                                          |
| Clipboard capability     | [`capabilities/clipboard/`](capabilities/clipboard/README.md)           | `desktop.clipboard` — read the clipboard's text, or its image as PNG bytes, natively with no prompt or process spawn                                                                     |
| KeepAwake capability     | [`capabilities/keep-awake/`](capabilities/keep-awake/README.md)         | `desktop.keepAwake` — one named power assertion so the Mac doesn't idle-sleep, released on quit or crash                                                                                 |
| Ports capability         | [`capabilities/ports/`](capabilities/ports/README.md)                   | `desktop.ports.isFree(port)` — whether a dev server could bind a TCP port now (IPv4 and IPv6, wildcard and loopback)                                                                     |
| Terminal capability      | [`capabilities/terminal/`](capabilities/terminal/README.md)             | `desktop.terminal` — interactive programs in a pseudo-terminal that outlive a page reload: numbered output, backlog, gap-free attach, write, resize, tree kill                           |
| Microphone capability    | [`capabilities/microphone/`](capabilities/microphone/README.md)         | Webview `getUserMedia` + `MediaRecorder`, enabled by `package.json` "chain.permissions.microphone"                                                                                       |
| Vision capability        | [`capabilities/vision/`](capabilities/vision/README.md)                 | `desktop.vision` — on-device text recognition (OCR) and person masks for image bytes                                                                                                     |
| Speech capability        | [`capabilities/speech/`](capabilities/speech/README.md)                 | `desktop.speech` — on-device transcription of a stored recording (SpeechAnalyzer via a Swift bridge)                                                                                     |
| MediaTools capability    | [`capabilities/media-tools/`](capabilities/media-tools/AGENTS.md)       | `desktop.mediaTools` — the LGPL ffmpeg/ffprobe bundled inside the app: availability, run, licence notice                                                                                 |
| Shortcuts capability     | [`capabilities/shortcuts/`](capabilities/shortcuts/README.md)           | `desktop.shortcuts` — undo, redo, save and select-all shortcuts delivered to the page, text fields left alone                                                                            |
| Documents capability     | [`capabilities/documents/`](capabilities/documents/README.md)           | `desktop.documents` — document types the OS opens in the app (double-click), granted like a picked folder                                                                                |
| Models capability        | [`capabilities/models/`](capabilities/models/README.md)                 | `desktop.models` — user-downloaded, SHA-256-verified model packs run by the bundled sherpa-onnx engine                                                                                   |
| Packages capability      | [`capabilities/packages/`](capabilities/packages/README.md)             | `desktop.packages` — downloaded, SHA-256-verified archives the app runs from (a VS Code extension's language server), with their paths                                                   |
| Tts capability           | [`capabilities/tts/`](capabilities/tts/README.md)                       | `desktop.tts` — Kokoro/Piper voices via sherpa-onnx; GPL-3.0 opt-in per app (`chain.gpl`)                                                                                                |
| AudioRecorder capability | [`capabilities/audio-recorder/`](capabilities/audio-recorder/README.md) | `desktop.audioRecorder` — record the microphone, the computer's own audio, or both mixed, to an AAC file                                                                                 |
| Browser capability       | [`capabilities/browser/`](capabilities/browser/README.md)               | `desktop.browser` — a separate signed-in browser window: own session, toolbar buttons, read the page, fetch with the session                                                             |
| BrowserView capability   | [`capabilities/browser-view/`](capabilities/browser-view/README.md)     | `desktop.browserView` — other sites embedded in the app's own window: named sessions, app-decided navigation and new windows                                                             |
| Updates capability       | [`capabilities/updates/`](capabilities/updates/README.md)               | `desktop.updates` — the built app updates itself from a signed feed: check, download, install and relaunch or on quit                                                                    |
| Embeddings capability    | [`capabilities/embeddings/`](capabilities/embeddings/README.md)         | `desktop.embeddings` — on-device sentence embeddings from downloaded ONNX models + Hugging Face tokenizers                                                                               |
| Window capability        | [`capabilities/window/`](capabilities/window/README.md)                 | `desktop.window` — title bar style and size, window buttons, appearance, background colour, drag regions, insets, full screen, when it first shows                                       |
| Pdf capability           | [`capabilities/pdf/`](capabilities/pdf/README.md)                       | `desktop.pdf` — render an HTML document off-screen into a paginated PDF in the app's files                                                                                               |
| Share capability         | [`capabilities/share/`](capabilities/share/README.md)                   | `desktop.share` — the system share menu (AirDrop, Messages, Mail...) for app-owned files                                                                                                 |
