# Capability Matrix

Status of every Chain capability, per platform. Update this whenever a
capability's status changes — this is the fastest way for a human or agent
to see what actually exists vs. what's just planned.

| Capability      | macOS | Windows | Linux | Contract |
| --------------- | ----- | ------- | ----- | -------- |
| Platform/System | 🧪    | ⏳      | ⏳    | Draft    |
| Storage         | 🧪    | ⏳      | ⏳    | Draft    |
| Files           | 🧪    | ⏳      | ⏳    | Draft    |
| Http            | 🧪    | ⏳      | ⏳    | Draft    |
| AgentServer     | 🧪    | ⏳      | ⏳    | Draft    |
| ProcessRunner   | 🧪    | ⏳      | ⏳    | Draft    |
| SqlServer       | 🧪    | ⏳      | ⏳    | Draft    |
| Credentials     | 🧪    | ⏳      | ⏳    | Draft    |
| Folders         | 🧪    | ⏳      | ⏳    | Draft    |
| Terminal        | 🧪    | ⏳      | ⏳    | Draft    |
| Ports           | 🧪    | ⏳      | ⏳    | Draft    |
| Attention       | ⚠     | ⏳      | ⏳    | Draft    |
| PageZoom        | 🧪    | ⏳      | ⏳    | Draft    |
| KeepAwake       | 🧪    | ⏳      | ⏳    | Draft    |
| Clipboard       | 🧪    | ⏳      | ⏳    | Draft    |
| Microphone      | 🧪    | ⏳      | ⏳    | Draft    |
| Vision          | 🧪    | ⚠       | ⏳    | Draft    |
| Speech          | 🧪    | ⏳      | ⏳    | Draft    |
| Models          | 🧪    | ⏳      | ⏳    | Draft    |
| Packages        | 🧪    | ⏳      | ⏳    | Draft    |
| Tts             | 🧪    | ⏳      | ⏳    | Draft    |
| AudioRecorder   | 🧪    | ⏳      | ⏳    | Draft    |
| Browser         | 🧪    | ⚠       | ⏳    | Draft    |
| BrowserView     | 🧪    | ⏳      | ⏳    | Draft    |
| Updates         | 🧪    | ⏳      | ⏳    | Draft    |
| MediaTools      | 🧪    | ⏳      | ⏳    | Draft    |
| Shortcuts       | 🧪    | ⏳      | ⏳    | Draft    |
| Documents       | 🧪    | ⏳      | ⏳    | Draft    |
| Embeddings      | 🧪    | ⏳      | ⏳    | Draft    |
| Window          | 🧪    | ⚠       | ⚠     | Draft    |
| Pdf             | 🧪    | ⏳      | ⏳    | Draft    |
| Share           | 🧪    | ⏳      | ⏳    | Draft    |

Legend:

```
✅ Tested
🧪 Experimental
⏳ Not implemented
⚠ Partial
❌ Unsupported
```

`platform` has a native implementation wired end to end on macOS,
verified running in both `apps/playground` and `mneme`'s own window —
still marked Experimental, not Tested, until contract tests exist and
it's verified on Windows too (`agent-docs/capabilities/platform/AGENTS.md`).

`storage` (SQLite-backed `migrate`/`query`/`execute`, the typed
`table()` builder, and `transaction()`) is implemented and
verified end to end on macOS — real inserts/queries through the full
React → SDK → Tauri → Rust → SQLite path in `mneme`'s running window,
including persistence across app restarts — but not yet verified on
Windows (`agent-docs/capabilities/storage/research/WINDOWS.md` has
specific risks to check first: WAL over network drives, antivirus file
locking).

`files` (managed local blob storage: `write`/`read`/`url`/`delete` by an
opaque reference) is implemented and verified end to end on macOS — a
real write/read/url/delete round trip through the full React → SDK →
Tauri → Rust → `std::fs` path in `apps/playground`'s running window,
confirmed byte-exact — and propagated to `mneme` via `chain update`, but
not yet verified on Windows
(`agent-docs/capabilities/files/research/WINDOWS.md` has the specific
risks to check first: MAX_PATH limits, antivirus file locking).

`http` (native-side HTTP requests — since 2026-09-28 axios-style: any
method, headers, params and JSON/form/bytes bodies, with `statusText`,
`headers` and parsed `data` in the response; originally a single GET) is implemented and verified end to end on macOS — a real request
through the full React → SDK → Tauri → Rust → `reqwest` path in
`apps/playground`'s running window, against a real external HTTPS URL
(`https://example.com`), confirming both the success path (200, real
HTML body) and that a non-2xx response resolves rather than rejects
(a real 404) — but not yet verified on Windows
(`agent-docs/capabilities/http/research/WINDOWS.md` has the specific
risk to check first: whether the OS certificate store is actually
consulted the way `native-tls`/SChannel is documented to on a real
managed-machine proxy/root-cert setup). Since 2026-10-15 a request can
opt into `trustLoopbackCertificates` for a self-signed local dev server
(lazify-chain request 19) — verified on macOS (unit tests, and in
lazify-chain's running app against a real self-signed certificate), not
yet on Windows.

`agent-server` (a local `127.0.0.1`-only HTTP listener forwarding
requests to a JS handler, so an external AI agent process can call into
the app) is implemented and verified end to end on macOS — a real
external `curl` client hit a running server in `apps/playground`'s
window across several sequential requests (GET/POST, varying paths and
bodies), each correctly round-tripped through the native listener to a
live JS handler and back; the "only one server per app run" rejection
(`UNAVAILABLE`) was also exercised for real via React's dev-mode
double-effect-invoke naturally calling `start()` twice — but not yet
verified on Windows (`agent-docs/capabilities/agent-server/research/WINDOWS.md`
has the specific risk to check first: whether Windows Defender Firewall
prompts for a loopback-only listener). Native stays deliberately
protocol-agnostic — no MCP/JSON-RPC awareness — see that capability's
`CONTRACT.md` for why.

Chronos request 12 (2026-12-11) added held requests: a handler can return
`{ defer }` (native sends a fixed `onTimeout` answer by itself, or the
app's `complete(key, response)` first, with no webview timer involved) or
`{ stream }` (headers now, then `write`/`end`/`onStreamClosed`), up to 32
at once, without blocking other requests. Verified in `cargo test` (14
agent-server tests) and with a live stream read by `curl -N` and Node
`fetch`; not yet through a running app window.

`process-runner` (spawn an executable by argv array and stream its
stdout/stderr back incrementally, with exit-code reporting and early
`kill()`) is implemented and verified end to end on macOS — a real
subprocess spawned in `apps/playground`'s window produced output whose
arrival timing matched its own real `sleep` calls almost exactly (proof
it streams rather than buffers to exit), stderr was captured separately
from stdout, a real non-zero exit code round-tripped correctly, and
`kill()` stopped a long-running process well before its own timeout —
but not yet verified on Windows, where the risk is real and specific
(`agent-docs/capabilities/process-runner/research/WINDOWS.md`: npm-
global-installed CLIs are often `.cmd`/`.ps1` shims, and `Command::new`
doesn't do PATHEXT-aware extension search the way `cmd.exe` does — three
candidate fixes documented, none implemented yet). Native stays
deliberately generic — no AI-CLI/output-format awareness, and no
compiled-in executable allowlist (that's Phase 28's job) — see that
capability's `CONTRACT.md` for why.

Lazify's request 03 extended `process-runner` with `cwd` (checked
against `folders` grants), `env`, `keepStdinOpen` plus `handle.write()`,
and a `kill()` that stops the whole process tree (SIGTERM, then SIGKILL
after 2 s, `TIMEOUT` at 5 s), all verified on macOS through a real app.
Windows' tree kill is `taskkill /T /F`, written but never run.

`folders` (Lazify requests 01 and 02, and Mneme's request 11) gives real
paths inside folders the user picked or dropped (read-write, persisted)
and folders the app declares read-only in `package.json`
(`chain.readOnlyFolders`), with every path checked natively. It's
verified end to end on macOS: listing, reads, byte ranges, atomic
writes, moves, Trash, watching, and the picker. Drag-and-drop granting
and a real privacy-protection denial weren't exercised. Lazify's request 06 added `appFolder("data" | "temp")`, the
app's own read-write folders with real paths, verified with a shadow
`git --git-dir` repo run through `process-runner`. Request 14 made
`move()` copy across volumes (links and modes kept), verified with a
`node_modules` tree moved onto a mounted disk image. Windows isn't
started (`research/WINDOWS.md`).

`terminal` (Lazify request 04) runs programs in a pseudo-terminal owned
by Chain Core. Verified on macOS: a session kept running through a real
page reload, and `attach()` replayed its output contiguously from the
new page. Windows (ConPTY through `portable-pty`) is unverified.

`ports` (Lazify request 05) answers whether a dev server could bind a
TCP port now, by binding it on `0.0.0.0`, `127.0.0.1`, `::` and `::1`.
Verified on macOS against real Node servers on `::1` and `127.0.0.1`,
both of which an Electron-style `0.0.0.0` probe misses.

`attention` (Lazify request 07) is Partial on macOS. Focus, focus
changes and the Dock bounce work and are verified. Notifications are
implemented (`UNUserNotificationCenter`), but they work only in a
`chain build` app, and on the development machine macOS refused every
ad-hoc-signed test bundle (`UNErrorDomain` 1). The shown/click path is
unverified, and the refusal surfaces as `{ outcome: "failed", message }`.

`page-zoom` (Lazify request 08) is the webview's own page zoom,
verified on macOS to reflow and scale `devicePixelRatio` and to survive
a reload. `keep-awake` (request 09) is one IOKit power assertion,
verified with `pmset` to appear, be replaced, disappear on `stop()`, and
be released when the app is killed.

`files.pick()` (mneme request 16 — the OS open panel attached to the
app window as a sheet, returning names and bytes, never paths),
`files.save()` (request 17 — the save panel as a sheet on every call,
native writes the bytes, returns only the file name), and
`processRunner.run()`'s `{ fileReference }` arguments (request 14 — a
managed file's path substituted natively as one argv element) are both
verified end to end on macOS in a real `chain dev` app; Windows is
unverified for all three (see each capability's `research/WINDOWS.md`).

`microphone` (mneme request 18) has no JS API: the webview's own
`getUserMedia` + `MediaRecorder` work once the app declares
`chain.permissions.microphone` in `package.json`. Verified on macOS in a
bundled playground build launched on its own (TCC prompt → AAC
`audio/mp4` recording with pause/resume), and under `chain dev` since
request 22 (the dev binary relaunches itself responsible for its own
prompts — see its CONTRACT.md). Windows
unverified (`agent-docs/capabilities/microphone/research/WINDOWS.md`).

`vision` (mneme request 20 — `recognizeText(bytes, options)` and
`languages()`, Vision's `VNRecognizeTextRequest` via objc2) is verified on
macOS: PNG/JPEG/WebP/GIF/HEIC and rotated images read exactly, blank
images resolve empty, and `INVALID_ARGUMENT`/`UNSUPPORTED` arrive as
`ChainError`s end to end in `apps/playground`. Windows (`Windows.Media.Ocr`
through the `windows` crate) is written and compile-checked but never run
— hence ⚠; checklist in `agent-docs/capabilities/vision/research/WINDOWS.md`.
`recognizeDocument` (request 23 — paragraphs, tables with spans, lists
through macOS 26's Swift-only `RecognizeDocumentsRequest`) is verified on
macOS 26.6; `UNSUPPORTED` on older macOS and Windows.
`segmentPeople` (chronos request 09 — grayscale PNG person mask via
`VNGeneratePersonSegmentationRequest`, fast and accurate levels) is verified
in-process on macOS 26.6 (~14 ms/frame fast at 1080p); not yet called from a
running app, `UNSUPPORTED` on Windows and Linux.

`speech` (mneme request 19 — `transcribe(reference, {locale},
onProgress)`, `cancel()`, `locales()`) is verified on macOS 26 through
SpeechAnalyzer (chain-core's first Swift code, `crates/core/swift/`): a
59.9-minute lecture in 51 s with continuous timestamps, cancel,
one-at-a-time and every error path, end to end in `apps/playground`. The
pre-26 `SFSpeechRecognizer` fallback is only partly verified (it needs
Siri & Dictation on). Windows is `UNSUPPORTED`. Because of the Swift
bridge, apps now carry a template `build.rs` and a macOS 12 minimum —
see `agent-docs/capabilities/speech/research/MACOS.md`.

`models` (mneme request 21 — `desktop.models` install/cancel/list/remove
plus `speech.transcribe`'s `engine` option on a bundled, GPL-free
sherpa-onnx) is verified on macOS end to end in `apps/playground`,
including an hour-long transcription with Moonshine tiny-en. The Windows
archive is pinned but has never been built there.

`packages` (Lazify request 17 — `desktop.packages` install/resolve/
cancel/list/remove) reuses the models store for archives the app runs
from, returning their paths. Verified on macOS in a `chain init` app
against Open VSX: Tailwind CSS IntelliSense installed with progress,
SonarLint cancelled mid-download, integrity failure, nothing left behind.
Never run on Windows (plain Rust, nothing per-OS).

`tts` (request 21 part 2 — `voices`/`synthesize` with Kokoro/Piper, plus
`compile` for audiobook mode: one AAC file with per-segment timings) is
verified on macOS end to end; `compile` is `UNSUPPORTED` on Windows until
its encoder exists (`agent-docs/capabilities/tts/research/WINDOWS.md`). It links espeak-ng (GPL-3.0), so it's only
compiled into apps that opt in with package.json `"chain": { "gpl": true }`
(`agent-docs/capabilities/models/research/LICENSING.md`).

`audioRecorder` (request 32 — microphone, the computer's own audio, or
both mixed, streamed to AAC) is verified on macOS in a bundled
`apps/playground` build: all three sources transcribed back correctly,
pause, cancel, silence kept in the duration. The refusal path
(`PERMISSION_DENIED`) isn't verified yet. Echo cancellation for "both"
(request 33, vendored SpeexDSP, on by default) is verified live on
MacBook speakers: the 46 ms echo peak disappears with it on. Noise
suppression and gain control on the microphone (request 34, same
library, off by default) are unit-tested; noise suppression is also
verified live (−14 dB on noise from the speakers). A bug where the
microphone's gain raised leftover echo back to lecture level is fixed:
the gain now only applies while someone speaks. Choosing the microphone
(request 35: list, pick by id, avoid Bluetooth headset mics, survive the
mic disappearing) is verified with a simulated device; real Bluetooth
needs AirPods. Windows
reports nothing available until the WASAPI plan in its
research/WINDOWS.md is built.

See `docs/FRAMEWORK_CANDIDATES.md` for what's next.

`browser` (request 36 — a separate signed-in browser window with its own
persistent session, a toolbar with app buttons, reading the page and its
same-origin frames, fetching with the session) is verified on macOS 27 in
`apps/playground`'s dev build against a local test site: sign-in cookie
through a redirect, persistence across relaunch, two isolated sessions,
read with nested same-origin frames and a cross-origin frame listed as
unreadable, fetch with the window open and closed, a `window.open`
popup messaging its opener and closing itself, app button presses (and a
forged press from the page refused), sign out open and closed. Windows is
⚠: the same Tauri code compiles for it but has never run there
(`agent-docs/capabilities/browser/research/WINDOWS.md` has the checklist).

`browser-view` (lazify request 18 — other sites embedded in the app's own
window, on named persistent sessions, with navigation and new windows
decided by the app) is verified on macOS 27 in `apps/playground`'s dev
build against a local two-origin test site and a person clicking:
placement under page zoom, held/allowed/refused/timed-out navigations,
redirects asked once, nested-frame top navigation, new windows (including
open-then-address-later), load-failure reasons, crash and reload, session
sharing and isolation, permissions refused without a prompt, real-input
modifiers/button/input age, and the pruned context menu. Not yet seen:
a trackpad swipe, element fullscreen, Inspect Element. Windows is not
started (`agent-docs/capabilities/browser-view/AGENTS.md`).
Request 21 added per-session rules (content-blocker style: block, hide,
exceptions — verified in cross-origin frames, with the compiled cache
surviving relaunch), early page scripts with an `ask()` channel back to
the app, and `runInFrames()` (every frame, cross-origin included, as a
user gesture — picture-in-picture verified, behind the opt-in
`allowPictureInPicture`, which uses an unpublished WebKit preference).
Request 27 added `setCutouts()`: app panels over a live view. On macOS
27 AppKit's hit test sends a cutout to the app's page and the rest to
the view, across `setBounds()`; the mask's pixels and real clicks are
left to Lazify's acceptance checks.

`updates` (lazify request 22 — the built app updates itself) is verified
on macOS 27 with a `chain init` test app: install-on-quit and
`installAndRelaunch()` (atomic swap), Ed25519-signed feed with tampered
archive and lying feed both refused, `read-only` detection, and macOS
permissions across updates — lost every update when ad-hoc signed, kept
when signed with a stable (even self-signed) certificate. Windows not
started.

`embeddings` (request 37 — sentence vectors for search by meaning, from a
downloaded ONNX model and its Hugging Face tokenizer, on the ONNX Runtime
sherpa-onnx already links) is verified on macOS arm64: against Python
onnxruntime reference vectors for bge-small-en-v1.5 and
multilingual-e5-small in `cargo test`, and end to end in
`apps/playground` with both models installed through `desktop.models`
(every error code, cancel mid-run, unload). Windows is the same Rust on
the same runtime but has never been built there
(`agent-docs/capabilities/embeddings/research/WINDOWS.md`).

`window` (request 38 — the app window's chrome: title bar style and
size, title text, window buttons, appearance, background colour,
page-declared drag regions, insets and full screen) is verified on macOS
27 in `apps/playground`'s dev build: startup options from `package.json`
on the first frame, the native bar sizes (32/40/52) with buttons where
AppKit puts them through repeated zooms, a custom button position held
through zooms and reset, click routing by AppKit hit-testing (drag areas
to the native drag view, page and window buttons to themselves), and the
window colour behind the page. Request 40's `showWhen` (`firstPaint` /
`showCalled` with a `showTimeout`) is verified there too: the window
stays undrawn while the page paints, then appears drawn, in front and
focused; reloads never hide it. A physical drag/double-click, full
screen with real events, and a person watching a real launch for a
white frame are still to be confirmed. Windows and Linux are ⚠: only
the portable subset (standard/hidden, appearance, background, drag,
full screen) applies, `showWhen` falls back to `immediately`, through Tauri's own calls, never run there
(`agent-docs/capabilities/window/research/WINDOWS.md`). Lazify's requests 11 and 12 added
startup-only `size`, `minSize`, `title` and `tabFocus`: size, centring,
title, the minimum (standard bar) and WebKit's `tabFocusesLinks` read
back right on macOS 27, and in lazify a hand drag stopped at the
minimum and a real Tab press walked its buttons. Lazify's request 28
added startup-only `frameRate: "display"`: on a 120 Hz built-in display
a `chain init` app's page went from 60 to ~117 fps under
`chain inspect --trace` (144 Hz and 60 Hz displays not measured).

`sql-server` (connections, sessions and streamed queries for SQL Server;
request 01 from Kbach Studio) runs on `crates/tiberius`, Chain's fork of
tiberius 0.12.3, with rustls and the OS certificate store. Verified on
macOS against SQL Server 2022 at the `chain-core` level
(`crates/core/tests/sql_server_live.rs`: logins, untrusted certificate,
exact types, PRINT order, server-side cancel, transactions across a cancel,
row cap, 4-batch window, dropped connection) and the Tauri commands compile
in the playground; **not yet exercised through a running app window.**
Windows and Linux are unverified, including the TLS handshake against
SQL Server (native-tls failed on macOS; see
`agent-docs/capabilities/sql-server/research/MACOS.md`). Compiled only when
the app calls `desktop.sqlServer` (feature `sql-server`).

`credentials` (short text secrets in the OS credential store; request 02
from Kbach Studio) is the macOS login keychain through the
`security-framework` crate already in the tree. Unit-tested against a fake
store (argument limits, not-found mapping, idempotent remove, app scoping,
timeout, no secret in errors); **not yet run against the real keychain**,
which needs the user's go-ahead because it writes to their login keychain.
Dev builds are re-prompted for existing items after every rebuild (ad-hoc
signature). Windows returns `UNSUPPORTED`; Credential Manager is future work
(`agent-docs/capabilities/credentials/research/WINDOWS.md`).
