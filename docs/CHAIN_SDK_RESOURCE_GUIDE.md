# Chain SDK — Resource Guide

One document that describes Chain, the approach behind it, and every capability
built so far: what it is for, how it is built, and how an app uses it.

Snapshot date: 2026-12-11. Facts come from the repository's own docs
(`AGENTS.md`, `docs/`, `agent-docs/`, `capabilities/*/contract.ts`,
`capabilities/*/component.json`). Where a capability's behavior needs more
detail than fits here, the **Deep dive** line names the file to read.

---

## Contents

1. [What Chain is](#1-what-chain-is)
2. [The approach](#2-the-approach)
3. [How an app is built](#3-how-an-app-is-built)
4. [The `chain` CLI](#4-the-chain-cli)
5. [Configuration in `package.json`](#5-configuration-in-packagejson)
6. [Errors](#6-errors)
7. [Status at a glance](#7-status-at-a-glance)
8. [Capabilities](#8-capabilities)
   - [Data and files](#81-data-and-files): platform, storage, files, folders, documents, clipboard, credentials, sql-server
   - [Network and processes](#82-network-and-processes): http, agent-server, process-runner, terminal, ports, packages
   - [Audio, speech and AI](#83-audio-speech-and-ai): microphone, audio-recorder, speech, tts, models, embeddings, vision, media-tools
   - [Window and OS integration](#84-window-and-os-integration): window, page-zoom, shortcuts, attention, keep-awake, share, pdf, updates
   - [Embedded web content](#85-embedded-web-content): browser, browser-view
9. [Recipes that combine capabilities](#9-recipes-that-combine-capabilities)
10. [Adding a capability](#10-adding-a-capability)
11. [Where to find things](#11-where-to-find-things)

---

## 1. What Chain is

Chain is a cross-platform desktop framework. An app is a React + TypeScript
frontend that calls one stable API, `@chain/sdk`. Behind that API a Rust layer
(**Chain Core**) coordinates native work, enforces permissions and normalizes
errors, on top of a runtime that can be swapped (**Tauri** today).

```ts
import { desktop } from '@chain/sdk';

const info = await desktop.platform.getInfo();
const rows = await desktop.storage.query('SELECT * FROM notes');
const text = await desktop.vision.recognizeText(imageBytes);
```

| Term              | Meaning                                                                 | Lives in            |
| ----------------- | ----------------------------------------------------------------------- | ------------------- |
| **Chain**         | The framework (this repo)                                               | repo root           |
| **Chain SDK**     | Public TypeScript API, the only thing an app imports                    | `packages/sdk`      |
| **Chain Core**    | Rust orchestration, IPC, permissions, error normalization               | `crates/core`       |
| **Chain Runtime** | The replaceable native runtime beneath Core (Tauri)                     | generated app crate |
| **Capability**    | A reusable module (Files, Audio, Clipboard…)                            | `capabilities/`     |
| **Chain CLI**     | `chain init/dev/build/update/…`                                         | `packages/cli`      |
| **Consumer apps** | Real apps that drive requirements: Mneme, Lazify, Kbach Studio, Chronos | separate repos      |

```
Application
   ↓
Chain SDK          packages/sdk    public TypeScript API
   ↓
Chain Core (Rust)  crates/core     coordination, IPC, permissions, error normalization
   ↓
Chain Runtime                      Tauri today, swappable
   ↓
Native adapter / OS                Swift on macOS, C#/.NET on Windows (planned)
```

An application never imports Tauri, a native adapter, or an OS API directly.

---

## 2. The approach

These are the rules every capability follows. Each capability section in
[section 8](#8-capabilities) says how it applies them.

1. **Contract first.** A capability gets a `CONTRACT.md` (meaning, errors,
   non-goals) and a `contract.ts` (types) before any implementation. The three
   layers of a contract are: semantic (`CONTRACT.md`), structural
   (`contract.ts`), behavioral (`tests/`).
2. **Name for the app developer, not the OS.** Swift, WinRT or AVFoundation
   method names never shape the public API. The question is "what does this mean
   to an app developer?".
3. **No single-platform contracts.** A contract is not marked stable from one
   OS's behavior. Today every capability is `experimental` on macOS and
   unverified elsewhere, and says so.
4. **Capability detection, not platform detection.** Apps ask what is available
   (`availability()`, `status()`, `available()`), never `os === "windows"`.
5. **Normalized errors.** Native failures become a shared `ChainErrorCode` at the
   Rust boundary. Native detail stays available only for debugging.
6. **Events over polling.** Where the OS can notify, the SDK exposes `on*`
   subscriptions (`folders.watch`, `terminal.onOutput`, `window.onFullScreenChange`).
7. **Minimum framework first.** Nothing is built speculatively. Every capability
   was requested by a real app, and each request file is worked through
   `docs/CAPABILITY_WORKFLOW.md`.
8. **Research becomes permanent knowledge.** Platform findings live in
   `agent-docs/capabilities/<name>/research/MACOS.md` and `WINDOWS.md`, not in
   conversation history.
9. **Small, bounded tasks.** One capability can be worked on knowing only the root
   `AGENTS.md`, `docs/ARCHITECTURE.md`, and that capability's docs and source.

Patterns that recur across capabilities, and why:

| Pattern                                  | Where                                                                                | Why                                                                                                             |
| ---------------------------------------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------- |
| **Opaque references, never paths**       | `files`, `speech`, `pdf`, `share`, `tts`                                             | Path traversal is structurally impossible and long user-controlled names never reach disk (Windows `MAX_PATH`). |
| **Grants for real paths**                | `folders`, then `process-runner`, `terminal`, `media-tools` check `cwd` against them | The user picks a folder once; every native call re-checks the path against the grant.                           |
| **Native is protocol-agnostic**          | `agent-server`, `process-runner`                                                     | Native code knows "HTTP in/out" or "spawn and stream", not MCP or any CLI's output format. The app owns that.   |
| **Client-generated ids, listener first** | `process-runner`, `speech`, `agent-server`, `sql-server`                             | The JS listener is registered before the native call, so a fast task cannot emit events nobody hears.           |
| **Streams carry sequence numbers**       | `terminal`, `sql-server`                                                             | A page can read a backlog and continue live with no gap or repeat.                                              |
| **Raw bytes over IPC**                   | `files.pick`, `http` (bytes), `vision`, `embeddings`                                 | JSON number arrays would be about 3.5× larger.                                                                  |
| **Pay only for what you call**           | `chain.capabilities`                                                                 | Six capabilities with heavy native dependencies are compiled in only when the app uses them.                    |
| **Honest verification status**           | `component.json`, `docs/CAPABILITY_MATRIX.md`                                        | "Compiles" is not "verified". Each doc says what was run for real and what was not.                             |

---

## 3. How an app is built

### Layers inside a generated app

- `src/` — the React + TypeScript app, importing `@chain/sdk`.
- `.chain/native/` — the generated Tauri/Rust project (the Rust equivalent of
  Next.js's `.next`). It is git-ignored except `Cargo.lock`, and `chain dev`,
  `chain build` and `chain update` regenerate it from templates plus `package.json`.
- `.chain/baseline/` — a snapshot of the last template state. It is committed and
  is the merge ancestor for `chain update`.
- `package.json` — the app's name, identifier, and the `"chain"` block
  ([section 5](#5-configuration-in-packagejson)).

### How one SDK call travels

```
desktop.files.write(bytes)                 packages/sdk/src/files.ts
   → invoke("files_write", …)              packages/sdk/src/native.ts (only file importing Tauri's invoke)
   → Tauri command in the app crate        packages/cli/templates/lib.rs
   → chain_core::files::Files::write       crates/core/src/files.rs
   → std::fs, normalized to ChainError
```

`packages/sdk/src/native.ts` is the only file that imports Tauri's `invoke`.
Outside a real Tauri runtime every wrapper rejects `UNSUPPORTED`.

### Contract source of truth

`capabilities/<name>/contract.ts` is canonical. `packages/sdk/scripts/sync-contracts.mjs`
copies each one into `packages/sdk/src/contracts/` (generated, git-ignored) so the
published `@chain/sdk` tarball is self-contained. Never edit the copies.

### Delivery to existing apps

Tauri command wiring lives in `packages/cli/templates/*.rs`. `chain update` merges
template changes into an app with a real three-way merge, so a new capability
reaches an app with no manual patching.

---

## 4. The `chain` CLI

Same role `create-tauri-app` or `expo init` play for their frameworks. Install
once from a clone: `cd packages/cli && npm link`.

| Command                                            | What it does                                                                                                                                                               |
| -------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `chain init <name>`                                | Scaffold `./<name>`: Tauri + React + TypeScript, Tailwind, `react-router-dom`, `@chain/sdk`, Chain's placeholder branding. Errors if the folder exists.                    |
| `chain dev`                                        | Condensed, branded `tauri dev` with a shared dev build cache. Compiles every heavy capability.                                                                             |
| `chain build`                                      | Condensed, branded `tauri build`. Compiles only the capabilities `src/` calls. Output goes to `release/<os>-<arch>/`, with the build cache in `.cached/`.                  |
| `chain inspect`                                    | REPL against a running `chain dev` window: `eval`, click, read text, screenshot, drag, `--trace` of SDK calls. Dev-only, never compiled into `chain build`.                |
| `chain update`                                     | Three-way merge of template changes into an existing app. Untouched files take the new template, edited files merge, overlaps get real conflict markers. Nothing is reset. |
| `chain migration add\|remove\|list\|script\|check` | EF Core-style migrations generated by diffing the app's `@Table` classes against the last saved model.                                                                     |
| `chain database update [target]` / `scaffold`      | Apply or revert migrations on the real SQLite file; adopt hand-written migrations by generating classes.                                                                   |
| `chain updates key <file>`                         | Make the Ed25519 key pair that signs app updates.                                                                                                                          |
| `chain clean [--all]`                              | Free disk: this app's release builds and its crate in the shared cache.                                                                                                    |
| `chain doctor`                                     | Check the Rust toolchain; offer to install it with an explicit `y/N`. Rust is needed to build an app, never by the people who run it.                                      |

Deep dive: `agent-docs/framework/command/README.md`.

---

## 5. Configuration in `package.json`

An app declares OS-level and build-time needs in its own `package.json`, never
by editing `.chain/native/`. Most changes need a `chain dev` restart but no
`chain update`.

```json
"chain": {
  "gpl": true,
  "capabilities": ["speech", "share"],
  "permissions": {
    "microphone": "Why the app records audio.",
    "systemAudio": "Why the app records what the computer plays.",
    "speechRecognition": "Why the app transcribes audio.",
    "appleEvents": "Why the app scripts other apps."
  },
  "readOnlyFolders": ["~/.claude/projects"],
  "window": { "titleBarStyle": "overlay", "showWhen": "firstPaint" },
  "shortcuts": ["undo", "redo", "save", "selectAll"],
  "documentTypes": [{ "extension": "myapp", "name": "My project", "icon": "asset/doc.icns", "package": true }],
  "mediaTools": ["ffmpeg", "ffprobe"],
  "updates": { "publicKey": "…" }
}
```

| Key               | Effect                                                                                                                              | Used by                                  |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| `gpl`             | Links the GPL-3.0 TTS build (espeak-ng). The app's releases then carry GPL obligations.                                             | `tts`                                    |
| `capabilities`    | Replaces auto-detection of which heavy capabilities to compile (`speech`, `tts`, `embeddings`, `audioRecorder`, `vision`, `share`). | build size                               |
| `permissions`     | Generates `Info.plist` usage strings and entitlements.                                                                              | `microphone`, `audio-recorder`, `speech` |
| `readOnlyFolders` | Folders readable without the user picking them.                                                                                     | `folders`                                |
| `window`          | Chrome, size, first-show timing, frame rate.                                                                                        | `window`                                 |
| `shortcuts`       | Which standard shortcuts the page takes over.                                                                                       | `shortcuts`                              |
| `documentTypes`   | File types the OS opens in the app.                                                                                                 | `documents`                              |
| `mediaTools`      | Which bundled ffmpeg tools ship.                                                                                                    | `media-tools`                            |
| `updates`         | Public key and feed for self-update.                                                                                                | `updates`                                |

---

## 6. Errors

Every capability rejects with the same shape:

```ts
interface ChainError {
	code: ChainErrorCode;
	message: string;
	nativeCode?: string;
	debugDetails?: unknown;
}
```

| Code                | Meaning                                                                                                   |
| ------------------- | --------------------------------------------------------------------------------------------------------- |
| `UNSUPPORTED`       | Not on this platform or OS version, not compiled in, not declared, or called outside a Chain app.         |
| `PERMISSION_DENIED` | The OS or the user refused (microphone, privacy protection).                                              |
| `NOT_GRANTED`       | A path is outside every folder the user granted, or a write targets a read-only grant.                    |
| `NOT_FOUND`         | A reference, path, session, model or program does not exist.                                              |
| `UNAVAILABLE`       | Temporarily impossible: file locked, already running, host unreachable.                                   |
| `INVALID_ARGUMENT`  | The call itself is malformed. Checked before anything happens.                                            |
| `CANCELLED`         | The caller cancelled the operation.                                                                       |
| `INTEGRITY_FAILED`  | A download's hash or signature did not match.                                                             |
| `TOO_LARGE`         | A size limit was exceeded.                                                                                |
| `TIMEOUT`           | The operation outlived its limit.                                                                         |
| `HTTP_ERROR`        | `desktop.http` got a status that `validateStatus` rejected. The response is attached as `error.response`. |
| `NATIVE_FAILURE`    | Anything else. `nativeCode` and `debugDetails` hold the detail.                                           |

---

## 7. Status at a glance

Source: `docs/CAPABILITY_MATRIX.md`. Every contract is **Draft**.

Legend: 🧪 experimental (works, run for real) · ⚠ partial (written, never run, or limited) · ⏳ not implemented.

| Capability     | macOS | Windows | Linux | Consumer       |
| -------------- | :---: | :-----: | :---: | -------------- |
| platform       |  🧪   |   ⏳    |  ⏳   | Mneme          |
| storage        |  🧪   |   ⏳    |  ⏳   | Mneme          |
| files          |  🧪   |   ⏳    |  ⏳   | Mneme          |
| folders        |  🧪   |   ⏳    |  ⏳   | Lazify, Mneme  |
| documents      |  🧪   |   ⏳    |  ⏳   | Chronos        |
| clipboard      |  🧪   |   ⏳    |  ⏳   | Lazify         |
| credentials    |  🧪   |   ⏳    |  ⏳   | Kbach Studio   |
| sql-server     |  🧪   |   ⏳    |  ⏳   | Kbach Studio   |
| http           |  🧪   |   ⏳    |  ⏳   | Mneme          |
| agent-server   |  🧪   |   ⏳    |  ⏳   | Mneme          |
| process-runner |  🧪   |   ⏳    |  ⏳   | Mneme, Lazify  |
| terminal       |  🧪   |   ⏳    |  ⏳   | Lazify         |
| ports          |  🧪   |   ⏳    |  ⏳   | Lazify         |
| packages       |  🧪   |   ⏳    |  ⏳   | Lazify         |
| microphone     |  🧪   |   ⏳    |  ⏳   | Mneme          |
| audio-recorder |  🧪   |   ⏳    |  ⏳   | Mneme          |
| speech         |  🧪   |   ⏳    |  ⏳   | Mneme          |
| tts            |  🧪   |   ⏳    |  ⏳   | Mneme          |
| models         |  🧪   |   ⏳    |  ⏳   | Mneme          |
| embeddings     |  🧪   |   ⏳    |  ⏳   | Mneme          |
| vision         |  🧪   |    ⚠    |  ⏳   | Mneme, Chronos |
| media-tools    |  🧪   |   ⏳    |  ⏳   | Chronos        |
| window         |  🧪   |    ⚠    |   ⚠   | Mneme, Lazify  |
| page-zoom      |  🧪   |   ⏳    |  ⏳   | Lazify         |
| shortcuts      |  🧪   |   ⏳    |  ⏳   | Chronos        |
| attention      |   ⚠   |   ⏳    |  ⏳   | Lazify         |
| keep-awake     |  🧪   |   ⏳    |  ⏳   | Lazify         |
| share          |  🧪   |   ⏳    |  ⏳   | Mneme          |
| pdf            |  🧪   |   ⏳    |  ⏳   | Mneme          |
| updates        |  🧪   |   ⏳    |  ⏳   | Lazify         |
| browser        |  🧪   |    ⚠    |  ⏳   | Mneme          |
| browser-view   |  🧪   |   ⏳    |  ⏳   | Lazify         |

Honest caveats worth knowing before relying on anything:

- **Nothing is verified on Windows or Linux.** Windows code exists for a few
  capabilities (vision, browser, window, process-runner's tree kill) but has never run.
- `sql-server` is verified at the `chain-core` level against SQL Server 2022 but
  **not yet through a running app window**.
- `credentials` is unit-tested against a fake store but **not yet run against the
  real keychain** (it writes to the user's login keychain, so it needs their go-ahead).
- `attention` notifications work only in a `chain build` app, and every ad-hoc-signed
  test bundle was refused by macOS on the development machine, so the click path is unverified.
- Some capability READMEs (`platform`, `framework/sdk`, `framework/core`) still describe
  an earlier stub stage. `docs/CAPABILITY_MATRIX.md` and `component.json` are current.

---

## 8. Capabilities

Each entry follows the same shape:

- **Purpose** — what it gives an app.
- **Use cases** — what apps do with it. Where a real consumer drove the capability, it is named.
- **Approach** — how it is built and which of the rules in [section 2](#2-the-approach) it shows.
- **Example** — the shortest realistic call.
- **Limits** — errors, platform gaps, non-goals.
- **Deep dive** — files to read next. `AD` = `agent-docs/capabilities/<name>/`.

---

### 8.1 Data and files

#### platform — `desktop.platform`

**Purpose.** OS, version, architecture and runtime info.

**Use cases.** Showing environment details in an About or diagnostics screen; attaching platform info to bug reports. It was the first capability, built as a deliberately tiny vertical slice to prove the whole path (React → SDK → Core → Tauri → OS and back) before anything else.

**Approach.** Rule 4 in practice: apps read what the platform reports, then check capabilities, instead of branching on OS names.

```ts
const info = await desktop.platform.getInfo();
```

**Limits.** Draft contract; macOS only.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/platform.rs`.

#### storage — `desktop.storage`

**Purpose.** A real SQLite database per app: migrations, parametrized queries, a typed table builder, transactions.

**Use cases.** Mneme's notes, courses and attachments. Anything an app would otherwise keep in `localStorage` that needs queries, relations or durability.

**Approach.**

- One database in the OS per-user app-data directory, opened lazily. SQLite is vendored (`rusqlite` bundled), so the Rust is identical on every platform and needs no per-OS adapter.
- **Schema is declared as `@Table` classes** (`@chain/sdk/schema`). `chain migration add` generates Up and Down SQL by diffing them, EF Core style. The classes are passed as types only, because Vite minifies class names.
- `migrate(migrations)` is safe to call at every startup (tracked in `_chain_migrations`).
- `table<Row>("name")` is a typed single-table builder (`where`, `orderBy`, `limit`, `all`, `first`, `find`, `insert`, `update`, `delete`). It is pure TypeScript compiled to bound SQL, with `RETURNING *` on writes. The `sql` tag is the always-bound raw escape hatch.
- `transaction(work)` is native: Rust refuses a call that lacks the open transaction's id. The SDK serializes calls on one queue, and a page reload rolls back an abandoned transaction.

```ts
await desktop.storage.migrate(migrations);
const notes = desktop.storage.table<Note>('note');
const note = await notes.insert({ title: 'hello' });
await desktop.storage.transaction(async (tx) => {
	await tx.table<Note>('note').delete({ id: note.id }); // tx, never desktop.storage, inside
});
```

**Limits.** Using `desktop.storage` inside a transaction callback deadlocks and rejects `UNAVAILABLE` after 10 s. Windows risks to check: WAL on network drives, antivirus file locking.
**Deep dive.** `AD/README.md`, `crates/core/src/storage.rs`, `packages/sdk/src/storage-table.ts`, `agent-docs/framework/command/README.md` (migrations).

#### files — `desktop.files`

**Purpose.** Managed blob storage by opaque reference, plus OS pickers and open/reveal.

**Use cases.** Attachments and images (Mneme stopped base64-inlining images into SQLite and stores a reference instead); user-chosen imports via `pick()`; backups via `save()`; opening an attachment in its native app.

**Approach.**

- `write(bytes, {extension})` returns a generated reference (random hex plus optional extension). The app never chooses or sees the on-disk path, which makes traversal impossible and avoids Windows `MAX_PATH` problems.
- `url(reference)` gives a webview-usable URL through Tauri's asset protocol; `delete()` is idempotent.
- `pick()` shows the OS open panel as a sheet on the app window and returns names and bytes, never paths (`[]` means cancelled). `save()` shows the save panel on every call, native writes the file, and the app gets back only the chosen name (or `null`).
- `open()` and `reveal()` hand a managed file to Finder/Explorer. `.app`, `.exe` and scripts are refused.
- Other capabilities accept a files reference in place of a path: `speech.transcribe`, `share`, `processRunner` (`{ fileReference }` argv element).

```ts
const reference = await desktop.files.write(bytes, { extension: 'png' });
img.src = await desktop.files.url(reference);
const saved = await desktop.files.save(json, {
	suggestedName: 'backup.json',
	extensions: ['json']
});
```

**Limits.** `open()` rejects `UNAVAILABLE` if no app handles the type. Windows risks: `MAX_PATH`, antivirus locking.
**Deep dive.** `AD/CONTRACT.md` (especially "never a real path"), `crates/core/src/files.rs`.

#### folders — `desktop.folders`

**Purpose.** Real absolute paths inside folders the user granted, with list, read, write, move, delete, watch and media URLs.

**Use cases.** Lazify indexing a project folder, editing `.env` files, and tailing another tool's logs. Mneme reading another agent's session history. Chronos playing a video the user left in place.

**Approach.**

- **A grant model.** The user picks folders (OS picker as a sheet) or drops them on the window. Grants persist in `<app data>/folder-grants.json`.
- The app can also declare **read-only** folders in `package.json` (`chain.readOnlyFolders`, compiled in) and owns two folders of its own via `appFolder("data" | "temp")`.
- **Every call resolves natively first** (`Folders::resolve`): the path must be absolute with no `..`, symlinks are followed only when their target is also granted, and the call needs a grant of the right access or it rejects `NOT_GRANTED`.
- Writes are atomic (temp file, `fsync`, rename). `move()` copies across volumes and keeps links and modes. `delete({toTrash})` uses the system Trash. `watch()` uses the `notify` crate (FSEvents).
- `url(path)` and `canPlay(path)` let `<video>`/`<audio>`/`<img>` use a granted file, with range requests.
- Other capabilities (`process-runner`, `terminal`, `media-tools`) check their `cwd` against the same grants.

```ts
const [project] = await desktop.folders.pick();
const entries = await desktop.folders.list(project.path, {
	recursive: true,
	skipFolders: ['node_modules', '.git']
});
await desktop.folders.writeText(`${project.path}/.env`, updated);
const stop = await desktop.folders.watch(project.path, (changes) => reindex(changes), {
	recursive: true
});
```

**Limits.** Errors: `NOT_GRANTED`, `PERMISSION_DENIED` (macOS privacy protection), `NOT_FOUND`, `INVALID_ARGUMENT`, `UNAVAILABLE` (locked), `TOO_LARGE`, `UNSUPPORTED`. Drag-and-drop granting and a real privacy denial were not exercised. `.gitignore` handling is the app's job.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/folders.rs`, `packages/cli/templates/folders.rs`.

#### documents — `desktop.documents`

**Purpose.** Let the OS open the app's own file type: double-click, Open With, or a drop on the Dock icon.

**Use cases.** Chronos opening `.chronos` project packages.

**Approach.** The app declares `chain.documentTypes` (extension, name, `.icns` icon, optional `package` flag so a folder shows as one file). `chain build` generates the Info.plist that exports the type and registers the app as editor. `onOpen` delivers an `OpenedDocument`, which is a `desktop.folders` grant with read-write access over the document and everything inside it. Only declared extensions are ever granted.

```ts
desktop.documents.onOpen((doc) => openProject(doc.path));
```

**Limits.** `chain dev` runs a bare binary, so nothing is registered there; test with a built app. Windows and Linux file association is not generated.
**Deep dive.** `AD/CONTRACT.md`, `AD/AGENTS.md`.

#### clipboard — `desktop.clipboard`

**Purpose.** Read what is on the system clipboard, as text or as a PNG.

**Use cases.** Pasting a screenshot into an app without a page permission prompt and without spawning a process (Lazify).

**Approach.** `NSPasteboard` read in Core. Screenshots usually arrive as TIFF, so `readImage()` converts to PNG. The image crosses IPC as raw bytes, where an empty body means no image.

```ts
const text = await desktop.clipboard.readText(); // string | null
const png = await desktop.clipboard.readImage(); // Uint8Array | null
```

**Limits.** Read-only. macOS only.
**Deep dive.** `crates/core/src/clipboard.rs`.

#### credentials — `desktop.credentials`

**Purpose.** Keep short text secrets in the OS credential store, scoped to the app.

**Use cases.** A saved database password (Kbach Studio's connection profiles).

**Approach.** macOS login keychain (generic password; service is the app identifier, account is the key) through `security-framework`. Each store call runs on its own thread with a 20 s wait, so a locked keychain or unanswered prompt becomes `TIMEOUT` rather than a hang. A missing item is `null` on `get` and success on `remove`. The secret is returned only as the calling window's command result and never appears in errors. Elsewhere `available()` is `false`.

```ts
if (await desktop.credentials.available()) {
	await desktop.credentials.set(profileId, password);
	const saved = await desktop.credentials.get(profileId); // string | null
}
```

**Limits.** When unavailable, `set` rejects `UNSUPPORTED`; keep the password in memory and tell the user. Windows Credential Manager is future work. Dev builds are re-prompted for existing items after every rebuild (ad-hoc signature). Not yet exercised against the real keychain.
**Deep dive.** `AD/CONTRACT.md`, `AD/research/WINDOWS.md`.

#### sql-server — `desktop.sqlServer`

**Purpose.** SQL Server (TDS) connections and sessions, with query results streamed back as ordered events.

**Use cases.** A database client such as Kbach Studio: connect with SQL authentication, run multi-statement batches, see `PRINT` messages in order, cancel a long query, hold transactions across a cancel.

**Approach.**

- Runs on `crates/tiberius`, Chain's fork of tiberius 0.12.3. The fork returns every token of a batch as an ordered event, exposes a cancel handle that sends a TDS attention packet, keeps `money` exact, and uses rustls with the OS certificate store (native-tls failed on macOS).
- Connection settings are kept in memory only. Each session is one TDS connection. An execution is a task emitting events with strictly increasing `sequence`, row batches of at most 1000 rows or about 1 MiB, and **a window of 4 unacknowledged batches**, so the task stops reading the socket when the page is slow (backpressure).
- The SDK registers its handler before starting, runs events one at a time, and acknowledges each batch when its handler promise settles.
- A page load closes the sessions the reloaded webview opened.
- Compiled only when the app calls `desktop.sqlServer` (Cargo feature `sql-server`).

```ts
const { connectionId } = await desktop.sqlServer.connections.open({
	host,
	port,
	authentication: { mode: 'sql', user, password }
});
const { sessionId } = await desktop.sqlServer.sessions.open(connectionId);
await desktop.sqlServer.queries.start(
	sessionId,
	crypto.randomUUID(),
	"SELECT 1; PRINT 'hi'",
	async (event) => {
		// started, resultSetStarted, rowBatch, message … then one of completed | cancelled | failed
	}
);
```

**Limits.** Not yet exercised through a running app window. Windows and Linux unverified, including the TLS handshake.
**Deep dive.** `AD/CONTRACT.md`, `AD/research/MACOS.md`, `crates/tiberius/CHAIN_FORK.md`.

---

### 8.2 Network and processes

#### http — `desktop.http`

**Purpose.** Native-side HTTP requests, axios-style, free of the webview's CORS rules.

**Use cases.** Mneme importing an arbitrary course page URL the user pastes in (the origin sends no CORS headers, so a webview `fetch()` fails). Downloading images, calling APIs, talking to a local dev server with a self-signed certificate.

**Approach.**

- Any method, headers, `params`, and JSON, form or raw bytes bodies. The response has `status`, `statusText`, `headers`, parsed `data` (JSON if the server says so, else text) and the text `body`.
- **Statuses reject like axios.** The SDK rejects a status that `validateStatus` refuses (default: outside 200–299) with `HTTP_ERROR` and `error.response`. `validateStatus: () => true` resolves everything.
- `responseType: "bytes"` goes through a second command returning one raw IPC buffer, with `maxBytes` rejecting `TOO_LARGE`.
- `trustLoopbackCertificates` skips verification only for loopback hosts. A redirect off loopback rejects.
- Uses `reqwest` with the OS certificate store, which matters on managed machines with corporate roots.
- The Tauri command is `async fn`, because reqwest's blocking client panics inside Tauri's runtime.

```ts
const { data } = await desktop.http.get<Course[]>(url, {
	params: { term: '2026-fall' },
	headers: { Authorization: `Bearer ${t}` }
});
await desktop.http.post(url, { title: 'Lecture 3' });
```

**Limits.** No cookies or caching (see `browser` for a signed-in session). No response is returned for a malformed URL (`INVALID_ARGUMENT`) or an unreachable host (`UNAVAILABLE`). Windows: whether the OS certificate store is consulted on a managed machine is unconfirmed.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/http.rs`.

#### agent-server — `desktop.agentServer`

**Purpose.** A `127.0.0.1`-only HTTP listener that forwards each request to a JS handler, so an external AI agent (Claude Code, Claude Desktop) can call into the running app.

**Use cases.** Mneme exposing an MCP server so an agent can read and act on the user's notes. Starting is always the app's decision, for example behind a "Developer / Agent tools" setting.

**Approach.**

- **Native is protocol-agnostic.** Rust sees only `method`, `path`, `headers`, `body`, as strings. MCP framing, JSON-RPC and tool schemas live entirely in the app's handler. This was a deliberate design fork; do not add MCP awareness to Rust without rereading `CONTRACT.md`.
- A request is emitted to the webview as `chain://agent-server-request`. Native blocks (30 s) until JS answers through a command. Handler failure maps to `500`, timeout to `504`. One request is in flight at a time.
- The SDK registers its listener before the native start call, closing the race where a request arrives before anything listens.
- **Held requests (Chronos request 12).** A handler can return `{ defer: { key, timeoutMs, onTimeout } }` and native keeps the clock, sending `onTimeout` itself even if the webview is throttled in the background, or the app's `complete(key, response)` first. It can return `{ stream: { id, … } }` to answer with headers now and then `write`/`end` (flushed at once, no framing, so the app writes SSE itself); `onStreamClosed` reports `client`, `app`, `stopped` or `reload`. Held requests do not block others (up to 32). `stop()` and a page reload answer deferred requests `503`.

```ts
const { port } = await desktop.agentServer.start(async (req) => ({
	status: 200,
	body: JSON.stringify({ ok: true })
}));
await desktop.agentServer.stop(); // idempotent
```

**Limits.** One server per app run (`start()` while running rejects `UNAVAILABLE`). No authentication beyond the loopback bind. Unconfirmed: macOS Local Network prompt and Windows Firewall prompt for a loopback bind.
**Deep dive.** `AD/CONTRACT.md` ("The design fork"), `crates/core/src/agent_server.rs`.

#### process-runner — `desktop.processRunner`

**Purpose.** Spawn an executable by argv array and stream stdout/stderr as it is produced.

**Use cases.** Running AI CLIs headless (`claude -p … --output-format stream-json`, Codex, Gemini) for a chat UI (Mneme). Running `npm install`, `git` against a shadow repo, a dev server, or a language server over stdio (Lazify). Launching the user's editor so it outlives the app.

**Approach.**

- Never a shell string: one argument is one argv element.
- Output arrives as chunks while the process runs (a timing test proves it streams rather than buffering to exit). Text never splits a multi-byte character; `output: "bytes"` gives raw `Uint8Array` for byte-framed protocols.
- **The process id is generated client-side**, so the listener exists before the spawn. A fast process cannot emit output nobody hears.
- **Login-shell `PATH` on macOS/Linux.** A GUI app launched from Finder inherits a minimal `PATH`. Core resolves the user's real login-shell `PATH` once, so `claude` installed by nvm or Homebrew works in a built app as in `chain dev`.
- Options: `stdin` (one-shot payload for input too large for argv), `keepStdinOpen` plus `handle.write()`/`closeStdin()` (answer prompts), `cwd` (checked against `folders` grants), `env`, and `{ fileReference }` argv elements (a managed file's path substituted natively).
- `kill()` stops the whole tree: SIGTERM to the process group, SIGKILL after 2 s, `TIMEOUT` at 5 s (`taskkill /T /F` on Windows). Running processes are killed when the app quits.
- `launch()` starts a program that must outlive the app (the user's editor) and returns no handle.
- **Native has no awareness of any specific CLI or output format and no executable allowlist.** The app owns parsing and policy.

```ts
const handle = await desktop.processRunner.run(
	'claude',
	['-p', msg, '--output-format', 'stream-json'],
	(c) => parse(c.data),
	{ cwd: project.path }
);
const { code, killed } = await handle.exited;
await handle.kill();
await desktop.processRunner.launch('code', [folder, '-g', `${file}:${line}`]);
```

**Limits.** `NOT_FOUND` for a missing command. **Windows has an unresolved risk:** npm-global CLIs are often `.cmd`/`.ps1` shims and `Command::new` does no PATHEXT search. Three fixes are documented, none chosen. No PTY (use `terminal`), no line buffering.
**Deep dive.** `AD/CONTRACT.md`, `AD/research/WINDOWS.md`, `crates/core/src/process_runner.rs`, `crates/core/src/process_tree.rs`.

#### terminal — `desktop.terminal`

**Purpose.** Interactive programs in a pseudo-terminal owned by Core, so they keep running across page reloads.

**Use cases.** Embedding Claude Code or a shell in the app with xterm.js (Lazify). Detecting that an agent needs attention from its output, from anywhere in the app.

**Approach.**

- `portable-pty` (openpty on macOS, ConPTY on Windows), the program as leader of its own session.
- The session lives in Core, not the page. A reader thread decodes UTF-8 statefully. A delivery thread batches output within 4 ms, numbers each chunk (`seq`), appends it to a backlog (default 512 KB) and emits it, all under one lock. `attach()` therefore replays the backlog and continues live **with no gap or repeat**, even after a reload.
- `onOutput`/`onExit` are app-wide observers. `kill()` stops the tree. Exited sessions stay in `list()` until `remove()`. Quitting the app kills all sessions.

```ts
const session = await desktop.terminal.start({
	command: 'claude',
	cwd: project.path,
	cols: 220,
	rows: 50,
	label: 'Claude Code'
});
const detach = await desktop.terminal.attach(session.id, (chunk) => xterm.write(chunk.data));
xterm.onData((d) => void desktop.terminal.write(session.id, d));
```

**Limits.** `NOT_GRANTED` for a `cwd` outside grants, `UNAVAILABLE` after exit. Windows ConPTY unverified.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/terminal.rs`.

#### ports — `desktop.ports`

**Purpose.** Whether a TCP port could be bound right now.

**Use cases.** Choosing a free dev-server port (step up from 5173), or waiting for a stopped server to release its port before restarting (Lazify).

**Approach.** Binds `0.0.0.0`, `127.0.0.1`, `::` and `::1` in turn and closes each straight away. Four addresses are needed because on macOS, with the `SO_REUSEADDR` every dev server sets, a conflict shows only on the exact address held. Vite listens on `::1` only, which a single `0.0.0.0` probe misses.

```ts
let port = 5173;
while (!(await desktop.ports.isFree(port)) && port < 5273) port += 1;
```

**Limits.** The answer is a snapshot, not a reservation. `INVALID_ARGUMENT` outside 1–65535.
**Deep dive.** `AD/research/` (macOS bind-conflict table).

#### packages — `desktop.packages`

**Purpose.** Download, verify and unpack an archive the app runs from, then hand back real paths.

**Use cases.** Installing a VS Code extension (Tailwind CSS IntelliSense, SonarLint) and starting its language server with `processRunner` using the user's own `node` or `java` (Lazify).

**Approach.** Streams to a temp file while hashing, checks SHA-256, unpacks only plain files and folders, and swaps atomically into `<app data>/packages/<id>/`. Nothing is made executable. It reuses `models`' store code in a folder of its own. Progress is keyed by id; a download with no data for 30 s fails.

```ts
await desktop.packages.install({ id: 'tailwind', url, sha256, archive: 'zip' }, (r, t) =>
	setProgress(r, t)
);
const server = await desktop.packages.resolve('tailwind', 'extension/dist/tailwindServer.js');
await desktop.processRunner.run('node', [server, '--stdio'], onBytes, {
	output: 'bytes',
	keepStdinOpen: true
});
```

**Limits.** `.vsix` is not inferred as zip (say `archive: "zip"`). `cancel()` rejects the install with `CANCELLED` and keeps nothing. `remove()` is idempotent; stop processes running from it first.
**Deep dive.** `AD/CONTRACT.md`.

---

### 8.3 Audio, speech and AI

These capabilities are on-device. Nothing leaves the machine.

#### microphone — (no JS API)

**Purpose.** Let the webview's own `getUserMedia` + `MediaRecorder` work, by declaring the OS permission a web page cannot declare.

**Use cases.** Recording a lecture (Mneme).

**Approach.** The app lists `microphone` under `chain.permissions` with the sentence the OS prompt shows. `chain dev`/`chain build` generate `Info.plist` (`NSMicrophoneUsageDescription`) and an entitlement. The webview's media-capture request is granted, so the macOS prompt is the only one the user sees. Under `chain dev` the binary relaunches itself responsible for its own prompts. For capture that must include the computer's output, use `audio-recorder`.

```ts
const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
const recorder = new MediaRecorder(stream);
```

**Limits.** A refusal rejects `getUserMedia` with `NotAllowedError`. Windows unverified.
**Deep dive.** `AD/CONTRACT.md` ("Development caveat").

#### audio-recorder — `desktop.audioRecorder`

**Purpose.** Native recording of the microphone, the computer's own audio, or both mixed, streamed to AAC.

**Use cases.** Capturing a lecture streamed on the computer plus the room's microphone (Mneme).

**Approach.**

- Records natively, outside the webview, to reach system output. On macOS one private aggregate Core Audio device per recording uses the default input for the mic, a global process tap for system audio, or both (aligned onto one clock).
- A worker thread uses vendored SpeexDSP: echo cancellation for "both" (system audio as reference, on by default), plus optional noise suppression and gain control (off by default). Gain applies only while someone speaks, after a bug where it raised leftover echo.
- Streams AAC into a temp `.m4a`. `stop()` moves it into `desktop.files` and returns `{ file, mimeType, durationMs }`. `cancel()` deletes it. A page load cancels a recording left running.
- Microphone choice: list, pick by id, `avoidBluetoothMicrophone` (keeps AirPods at full quality), and `onMicrophoneChange` if the mic disappears.
- Permissions `microphone` and `systemAudio` come from `chain.permissions`. Refusal rejects `PERMISSION_DENIED`.

```ts
const available = await desktop.audioRecorder.availability();
await desktop.audioRecorder.start({ source: 'both', onLevel: drawWaveform });
const { file, durationMs } = await desktop.audioRecorder.stop();
```

**Limits.** Windows reports nothing available until the WASAPI plan is built. The `PERMISSION_DENIED` path is not verified. Real Bluetooth needs real AirPods to test.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/audio_recorder.rs`.

#### speech — `desktop.speech`

**Purpose.** On-device transcription of a recording, with timestamps and progress.

**Use cases.** Turning a recorded lecture or a video file into searchable text (Mneme). Verified on a 59.9-minute lecture in 51 s.

**Approach.**

- Takes a `desktop.files` reference (or `{ path }` for a granted file), returns segments with times and optional word times. `range` limits to a span while times still count from the file start.
- **macOS 26+**: SpeechAnalyzer through Chain Core's first Swift code (`crates/core/swift/`), downloading the locale model if needed. **Older macOS**: `SFSpeechRecognizer` on-device (needs Siri & Dictation on).
- Video and Opus inputs: AVFoundation opens what it can; WebM and Matroska go through `sound.rs` (symphonia demux/decode, pure-Rust `opus-decoder`) and the samples are fed to the recognizer.
- An `engine` option runs a downloaded model (Moonshine, etc.) through bundled sherpa-onnx with Silero VAD, instead of the system recognizer. Models come from `desktop.models`.
- One run at a time. `cancel()` rejects the pending call with `CANCELLED`.
- Because of the Swift bridge, apps carry a template `build.rs` and a macOS 12 minimum, both delivered by `chain update`.

```ts
const t = await desktop.speech.transcribe(recordingReference, { locale: 'en-US' }, (f) =>
	setProgress(f)
);
await desktop.speech.cancel();
```

**Limits.** Windows `UNSUPPORTED`. The pre-26 fallback is only partly verified.
**Deep dive.** `AD/CONTRACT.md`, `AD/research/MACOS.md`, `crates/core/src/speech.rs`.

#### tts — `desktop.tts`

**Purpose.** Text to speech with downloaded Kokoro or Piper voices, plus an audiobook mode.

**Use cases.** Read-aloud for notes (Mneme). `compile()` produces one AAC file plus per-segment timings, so a UI can highlight the sentence being spoken.

**Approach.**

- **GPL opt-in.** TTS links espeak-ng (GPL-3.0), so it is compiled only when `chain.gpl: true`. Without it every command rejects `UNSUPPORTED`.
- `synthesize` resolves the model's files inside the installed model, loads it (cached), and stores a 16-bit WAV through `files`, returning a reference. `compile` speaks segments in turn into an AAC writer, adopting the file only on success, with progress events and cancel between segments.
- Memory: a Kokoro model is about 600 MB. `setIdleUnload(ms)` frees it after inactivity, and `unload()` frees it now.

```ts
const wav = await desktop.tts.synthesize(paragraph, { modelId, config: kokoro, voice: 3 });
audio.src = await desktop.files.url(wav);
const book = await desktop.tts.compile(
	sentences,
	{ modelId, config: kokoro, voice: 3 },
	setProgress
);
```

**Limits.** `compile` is `UNSUPPORTED` on Windows until its encoder exists. Releases carry GPL-3.0 obligations (`agent-docs/capabilities/models/research/LICENSING.md`).
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/sherpa/tts.rs`.

#### models — `desktop.models`

**Purpose.** Download, verify, list and remove data-only model packs by id.

**Use cases.** Giving `speech` and `tts` and `embeddings` their models without bundling hundreds of MB in the installer.

**Approach.** `install(manifest, onProgress)` streams to `models/.partial/` while hashing (SHA-256 mismatch deletes the file), unpacks to staging allowing only regular files and safe relative paths, lifts a single top folder, swaps atomically into `models/<id>/` and writes metadata. One install per id; `cancel` flips its flag. **Engines resolve files natively by id and relative name. Model paths never reach JS.**

```ts
await desktop.models.install({ id: 'silero-vad', url, sha256 });
await desktop.models.list();
await desktop.models.remove('moonshine-tiny-en');
```

**Limits.** The Windows archive is pinned but never built there. `INTEGRITY_FAILED` on a hash mismatch.
**Deep dive.** `AD/CONTRACT.md`, `AD/research/LICENSING.md`.

#### embeddings — `desktop.embeddings`

**Purpose.** On-device sentence vectors for search by meaning.

**Use cases.** Semantic search over notes (Mneme), with two models verified (bge-small-en-v1.5 and multilingual-e5-small).

**Approach.** Tokenizes with the Hugging Face `tokenizers` crate, runs the ONNX model through a thin binding to the ONNX Runtime that sherpa-onnx's static archive already contains, pools (mean or CLS) over real tokens, and L2-normalizes, so cosine similarity is a dot product. Vectors return in one little-endian raw buffer and unpack to a `Float32Array` per text. `as: "query" | "passage"` applies the model's prefixes. An `AbortSignal` cancels a running batch. `countTokens` helps fit passages to the model; `unload()` frees memory. Verified against Python onnxruntime reference vectors.

```ts
const { vectors } = await desktop.embeddings.embed(passages, {
	...e5,
	as: 'passage',
	batchSize: 32,
	signal
});
```

**Limits.** `UNSUPPORTED` on a target without sherpa-onnx's archive. Windows never built.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/embeddings/`.

#### vision — `desktop.vision`

**Purpose.** On-device image analysis: text recognition, document structure, person masks.

**Use cases.** OCR on pasted images and PDF pages (Mneme). `recognizeDocument` extracts paragraphs, tables (with row/column spans) and lists. `segmentPeople` produces a grayscale PNG person mask for video frames (Chronos; about 14 ms per fast 1080p frame).

**Approach.** Image bytes cross IPC raw, with options in a header. macOS checks the bytes decode with ImageIO first, so "not an image" is `INVALID_ARGUMENT`, then runs Vision requests (`VNRecognizeTextRequest`, `RecognizeDocumentsRequest` on macOS 26, `VNGeneratePersonSegmentationRequest`). EXIF orientation is honored, and boxes are normalized to a top-left origin. Vision requests are serialized so concurrent `segmentPeople` calls cannot crash. Windows uses `Windows.Media.Ocr`.

```ts
const { text, lines } = await desktop.vision.recognizeText(bytes, { languages: ['fr'] });
const { tables } = await desktop.vision.recognizeDocument(pagePng); // macOS 26+
const mask = await desktop.vision.segmentPeople(framePng, { accurate: true });
```

**Limits.** `recognizeDocument` is `UNSUPPORTED` before macOS 26 and on Windows. `segmentPeople` is unsupported on Windows and Linux, and has been verified in-process but not yet from a running app. Windows OCR is written but never run.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/vision.rs`.

#### media-tools — `desktop.mediaTools`

**Purpose.** Run `ffmpeg` and `ffprobe` that ship inside the app, so users install nothing.

**Use cases.** Video editing and export (Chronos): probe a clip, transcode, pipe frames as raw bytes.

**Approach.**

- The app declares `chain.mediaTools`. `chain build` places each tool beside the executable, signed with the app. A tool not declared is never run, and `PATH` is never consulted, so a different ffmpeg on the machine is ignored.
- `available(tool)` runs the tool once and reports version, licence, encoders and hardware encoders, or a plain-language reason it is missing. It never rejects for a missing tool. Apps pick an encoder from `encoders` before an export begins.
- `run(tool, args, onOutput, options)` passes exactly the app's argv (Chain adds nothing) and reuses `processRunner`'s decoding, killing and handle. `cwd` is checked against folder grants. `notice()` returns the licence text for an About screen.
- **Licence decision (2026-12-05):** LGPL 2.1+ build, with no `--enable-gpl`, so there is **no software H.264 or HEVC encoder**. macOS exports use VideoToolbox. Apps must show the notice and source link.
- Network protocols are disabled in the shipped build.

```ts
const info = await desktop.mediaTools.available('ffmpeg');
if (info.available && info.encoders.includes('h264_videotoolbox')) {
	const h = await desktop.mediaTools.run(
		'ffmpeg',
		['-i', input, '-c:v', 'h264_videotoolbox', output],
		onOutput
	);
}
```

**Limits.** No ffmpeg wrappers, presets or progress parsing; no other tools; a killed export leaves a partial file the app must remove. Windows and Linux builds do not exist yet.
**Deep dive.** `AD/CONTRACT.md` (licence section).

---

### 8.4 Window and OS integration

#### window — `desktop.window`

**Purpose.** The app window's chrome: title bar, buttons, appearance, size, drag regions, full screen, and when the window first shows.

**Use cases.** Mneme after macOS 27 drew a solid title strip over its nav bar. Lazify's opening size, minimum size, real title, Tab-reaches-everything focus, and 120 fps rendering.

**Approach.**

- **Declarative at startup, adjustable at runtime.** `package.json` `chain.window` is compiled in and applied before the first frame; `setOptions()` changes the portable subset later.
- Title bar styles and sizes (the native bars are 32/40/52) use an empty `NSToolbar` so AppKit lays out the buttons itself, and a custom button position is re-applied inside AppKit's own layout pass.
- **Drag regions are declared in markup**: put `data-chain-drag-region` on an element, and interactive children keep working. The SDK measures regions on layout change; on macOS a transparent native view takes the press and starts a real drag.
- Insets and full screen are mirrored into `--chain-*` CSS variables and `data-chain-full-screen` on `<html>`, so layouts react without JS.
- **First show** (`showWhen: "firstPaint" | "showCalled"`, `showTimeout`) keeps the window undrawn (alpha 0, not ordered out, because WebKit stops rendering ordered-out windows) until the page has painted, avoiding a white flash before a dark launch screen. `onShown` fires when it is visible.
- `size`, `minSize`, `title`, `tabFocus: "all"`, and `frameRate: "display"` (turns off a WebKit feature that caps pages near 60 fps; 60 to about 117 fps measured on a 120 Hz display) are startup-only.

```tsx
<nav
	data-chain-drag-region
	style={{ paddingLeft: 'calc(var(--chain-title-bar-inset-left, 0px) + 12px)' }}
>
	<button>Still clickable</button>
</nav>;
await desktop.window.setOptions({ appearance: 'light', backgroundColor: '#f7f5f0' });
```

**Limits.** Windows and Linux support only the portable subset (standard/hidden, appearance, background, drag, full screen); `showWhen` falls back to `immediately`. A physical drag, real full-screen events and a real launch watched for a white frame are unconfirmed.
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/window.rs`, `crates/core/swift/ChainWindow.swift`.

#### page-zoom — `desktop.pageZoom`

**Purpose.** The webview's real page zoom, 0.25 to 5.

**Use cases.** Cmd +/− zoom that reflows layout and keeps canvases sharp (Lazify).

**Approach.** WKWebView's `pageZoom` through Tauri. Layout reflows and `devicePixelRatio` scales. The factor is remembered per webview for `get()` because WebKit's is not readable. It survives reloads, not app restarts, so the app persists it.

```ts
await desktop.pageZoom.set(savedFactor);
```

**Limits.** `INVALID_ARGUMENT` outside 0.25–5 or for a non-finite number.

#### shortcuts — `desktop.shortcuts`

**Purpose.** Undo, redo, save and select-all as named actions the page handles.

**Use cases.** A timeline editor where undo means "undo the last edit", not "undo text" (Chronos).

**Approach.** The app declares which actions it takes over in `chain.shortcuts`; undeclared actions keep the platform default. Inside an input, textarea or contenteditable, undo/redo/select-all stay the browser's own and the handler is **not** called; `save` always calls it. Cut, copy and paste are never touched. On macOS the default menu would swallow ⌘Z, so declaring it is what delivers it. On Windows and Linux the SDK listens to `keydown` itself.

```ts
desktop.shortcuts.on('undo', () => timeline.undo());
```

**Limits.** Windows and Linux not yet run on real machines.
**Deep dive.** `AD/CONTRACT.md`.

#### attention — `desktop.attention`

**Purpose.** Reach the user while the app is in the background: focus state, system notification, Dock bounce.

**Use cases.** "An agent needs you": notify only when the window is not focused, click the notification to open that run (Lazify).

**Approach.** `isFocused`/`onFocusChange`/`requestAttention` are Tauri window calls. Notifications use `UNUserNotificationCenter` through a Swift bridge, asking permission on first use. A delegate brings the window forward on click and emits an event with the notification id. `notify()` resolves an outcome (`shown`, `denied`, `unavailable`, `failed` + message) instead of throwing, and `notificationPermission()` reports the state.

```ts
if (!(await desktop.attention.isFocused())) {
	const r = await desktop.attention.notify({
		id: run.id,
		title: 'Agent needs you',
		body: run.projectName
	});
	if (r.outcome !== 'shown') explainWhy(r);
}
```

**Limits.** Notifications work only in a built `.app` (the system aborts any other process), so under `chain dev` they report `unavailable`. The click path is unverified.

#### keep-awake — `desktop.keepAwake`

**Purpose.** Prevent idle sleep while the app works.

**Use cases.** Keeping the computer awake while an agent runs (Lazify).

**Approach.** One IOKit power assertion per app (`PreventUserIdleDisplaySleep`, or system sleep only with `display: false`), named with the reason the OS shows. A new `start()` replaces it, the kernel releases it if the app dies. Verify with `pmset -g assertions`.

```ts
await desktop.keepAwake.start('Lazify: an agent is working');
await desktop.keepAwake.stop();
```

#### share — `desktop.share`

**Purpose.** The system share menu for app-owned files, anchored to an element.

**Use cases.** Share a generated PDF through AirDrop, Messages or Mail (Mneme).

**Approach.** Core copies each file into a staging folder under the app's cache with the recipient-facing name, then Swift opens `NSSharingServicePicker` at the anchor rectangle. The result is `picked` (with the service name) or `cancelled`. The folder is deleted on cancel and swept after a day on pick, since Copy keeps only a URL. It is safe to delete the original reference right away.

```ts
const result = await desktop.share.show([{ reference, name: 'Summary' }], {
	anchor: rect,
	title: 'Summary'
});
```

**Limits.** Check `availability()` and fall back to `files.save()`.

#### pdf — `desktop.pdf`

**Purpose.** Render an HTML document off-screen into a paginated PDF.

**Use cases.** Exporting a study summary with headers, footers and page numbers (Mneme).

**Approach.** A hidden window loads the HTML (scripts off unless `runScripts`), a readiness script waits for images, stylesheets and fonts, WebKit prints it, then the result is redrawn adding header/footer, metadata and links. The PDF is adopted into `files` and returned as `{ reference, pageCount, size }`. Options are validated (`INVALID_ARGUMENT`) before any window is created. Authoring tip: use `break-inside: avoid` on cards and rows.

```ts
const { reference } = await desktop.pdf.render(html, {
	footer: { right: 'Page {page} of {pages}' },
	title: 'Summary'
});
```

**Limits.** `TIMEOUT` if printing never starts. macOS only.

#### updates — `desktop.updates`

**Purpose.** A built app updating itself from a public feed.

**Use cases.** Lazify shipping new versions without a store.

**Approach.**

- **Trust is Chain's own, not Apple's.** Each archive is signed with the owner's Ed25519 (minisign) key, with the public half compiled in. Ad-hoc, self-signed and Developer ID builds all update the same way. The signature's version must match the feed's, so a tampered feed cannot downgrade.
- Chain does the install itself: unpack next to the bundle and swap with one atomic `renamex_np(RENAME_SWAP)`, rather than the plugin's move-and-delete. `status()` reports `read-only` up front.
- **Install on quit**, or `installAndRelaunch()`.
- `chain build` with `CHAIN_UPDATE_KEY` writes `release-updates/` (archive, signature, merged `latest.json`). `CHAIN_SIGNING_IDENTITY` signs with a stable certificate, which is what keeps macOS permissions across updates. Verified: ad-hoc signing lost them every update.

```ts
const update = await desktop.updates.check();
if (update) {
	await desktop.updates.download();
	await desktop.updates.installAndRelaunch();
}
```

**Limits.** Tampered archive and lying feed are both refused (verified). Windows not started.
**Deep dive.** `AD/CONTRACT.md`.

---

### 8.5 Embedded web content

#### browser — `desktop.browser`

**Purpose.** A separate OS window that is a real browser for one site the user signs in to, with its own persistent session.

**Use cases.** Importing pages from a learning management system behind single sign-on without ever holding the user's password (Mneme): the user signs in, the app reads the page and fetches its images with the session.

**Approach.**

- A Tauri window with two child webviews: a 44 pt toolbar rendered from Chain's own HTML (app-defined buttons) over the page. The toolbar is served by a `chain-browser` URI scheme that answers only its own toolbar webview, so the site cannot forge a button press.
- **A session is a name** hashed to 16 bytes: a `WKWebsiteDataStore(forIdentifier:)` on macOS 14+, a WebView2 user-data folder on Windows. Persistent, isolated from the app and from other sessions. `session` defaults to `"default"` on every method.
- Navigation guard: only http/https/about/data/blob, never `*.localhost` or the dev server. Remote pages cannot call Tauri commands.
- `read()` returns HTML plus every **same-origin** frame; cross-origin frames are listed as unreadable. `fetch(url)` matches cookies per RFC 6265 in Core and follows redirects itself so each hop gets its own cookies.
- Sign-in popups keep `window.opener`. `clearSession()` signs out.

```ts
desktop.browser.onButton(async ({ id }) => {
	if (id === 'import') {
		const page = await desktop.browser.read();
	}
});
await desktop.browser.open({
	url,
	buttons: [
		{ id: 'import', label: 'Import this page' },
		{ id: 'done', label: 'Done' }
	]
});
```

**Limits.** Windows is ⚠ (compiles, never run).
**Deep dive.** `AD/CONTRACT.md`, `crates/core/src/browser_toolbar.html`.

#### browser-view — `desktop.browserView`

**Purpose.** Other websites shown inside the app's own window, on named persistent sessions, with navigation and new windows decided by the app.

**Use cases.** A browser tab's content area or a dev-server preview pane (Lazify), including an ad blocker and picture-in-picture.

**Approach.**

- **A view is a plain `WKWebView`, never a Tauri webview.** A Tauri child webview would break `get_webview_window("main")` and carry the app's IPC bridge into other sites. Verified: a page in a view sees no Tauri internals.
- Placement takes CSS pixels from `getBoundingClientRect()`, scaled by the page's zoom. Sessions share a name space with `desktop.browser`.
- **The app decides navigation.** With `decideNavigation`, each navigation is held, a request (url, modifiers, button) is emitted, and `answer(requestId, allow)` replies. A timeout or close always answers, since WebKit asserts if a decision handler is dropped. The app's own `load/back/forward/reload`, server redirects, fragment jumps and nested-frame self-navigation are not asked. New windows are emitted as `onNewWindow` with the input age, so the app can tell a user click from a script.
- **Per-session rules** (`setRules`, content-blocker style: block, hide, exceptions, compiled and cached across relaunch) and **early page scripts** (`setScript`) with an `ask()` channel back to the app (treat as untrusted input). `runInFrames()` runs code in every frame, cross-origin included, as a user gesture.
- **Cutouts** (`setCutouts`): app panels over a live view, via a hit-test that returns nothing inside the rects plus a layer mask. The page is never resized.
- Permissions (media capture, geolocation) are refused without a prompt. Picture-in-picture is opt-in (`allowPictureInPicture`) and uses an unpublished WebKit preference.
- Views are closed on page load or window destroy.

```ts
const id = await desktop.browserView.create({
	url,
	session: 'lazify-web',
	bounds: host.getBoundingClientRect(),
	decideNavigation: true
});
desktop.browserView.onNavigationRequest((r) => desktop.browserView.answer(r.requestId, true));
await desktop.browserView.setCutouts(id, [{ x, y, width, height, radius: 12 }]);
```

**Limits.** macOS 14+ only. Not yet seen: trackpad swipe, element fullscreen, Inspect Element. Cutout pixels and real clicks are left to Lazify's acceptance checks. Windows not started.
**Deep dive.** `AD/AGENTS.md`, `AD/CONTRACT.md`, `crates/core/swift/ChainBrowserView.swift`.

---

## 9. Recipes that combine capabilities

| Goal                                 | Capabilities                                                                             | Flow                                                                                                                                  |
| ------------------------------------ | ---------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| **Lecture notes pipeline** (Mneme)   | `microphone`/`audio-recorder` → `files` → `models` → `speech` → `embeddings` → `storage` | Record to a files reference, install a model once, transcribe with progress, embed segments, store text and vectors.                  |
| **Read-aloud and audiobook**         | `models` → `tts` → `files`                                                               | Install a voice, `synthesize` per paragraph for instant playback, `compile` on demand for a downloadable file with timings.           |
| **AI agent chat UI** (Mneme, Lazify) | `processRunner` + `folders` + `terminal`                                                 | Grant the project folder, spawn the CLI with `cwd`, parse streamed output yourself. Use `terminal` when the program needs a real TTY. |
| **External agents control the app**  | `agentServer`                                                                            | Start the loopback server behind a setting; build MCP framing in the handler and route into app functions.                            |
| **Import a signed-in LMS page**      | `browser` → `http`/`files` → `storage`                                                   | User signs in, `read()` the page, `fetch()` images with the session, store them as files references.                                  |
| **Share a study summary**            | `pdf` → `share` (or `files.save`)                                                        | Render HTML to a PDF, open the share menu, delete the reference afterward.                                                            |
| **Language server in an IDE**        | `packages` + `processRunner`                                                             | Install an extension archive, `resolve()` the server entry, run it with `output: "bytes"` and `keepStdinOpen`.                        |
| **Database client** (Kbach Studio)   | `sqlServer` + `credentials`                                                              | Save the password in the keychain, open a connection and session, stream results with backpressure, cancel server-side.               |
| **Video editor** (Chronos)           | `documents` + `folders` + `mediaTools` + `shortcuts` + `vision`                          | Open a project package by double-click, read media via grants, export with bundled ffmpeg, own undo/redo/save, mask people per frame. |
| **Polished launch**                  | `window` + `pageZoom` + `updates`                                                        | Dark window with native overlay title bar, shown after first paint, persisted zoom, signed in-place updates.                          |

---

## 10. Adding a capability

Full procedure: `docs/CAPABILITY_WORKFLOW.md`. In brief:

1. Read the request (a file in the consuming app's `docs/chain-sdk-requests/`). It must be a real need.
2. Research each platform into `agent-docs/capabilities/<name>/research/{MACOS,WINDOWS}.md`.
3. Write the contract: `CONTRACT.md` (with non-goals), `capabilities/<name>/contract.ts`, `component.json` (status `draft`).
4. Write the capability's `AGENTS.md` (decisions made, checklist of what is not done).
5. Implement in Rust (`crates/core/src/<name>.rs`, with real `cargo test` coverage), registered in `lib.rs`.
6. Wire the Tauri commands in `packages/cli/templates/` and mirror them in `apps/playground`.
7. Write the SDK wrapper (`packages/sdk/src/<name>.ts`), add it to `desktop`, export its types.
8. Typecheck and test (`tsc --noEmit`, `cargo test -p chain-core`, playground `cargo check`).
9. Propagate to the requesting app with `chain update`.
10. **Verify for real** in a running app, then remove any temporary probe.
11. Documentation sweep in the same change: capability `README.md`, `agent-docs/README.md` index, `docs/CAPABILITY_MATRIX.md`, `docs/FRAMEWORK_CANDIDATES.md`, the docs site page.
12. Be honest about what is not verified (rule 3).

---

## 11. Where to find things

| Need                                         | Go to                                                             |
| -------------------------------------------- | ----------------------------------------------------------------- |
| Rules that must not be broken                | `AGENTS.md`                                                       |
| Reasoning behind the architecture            | `docs/MNEME_DESKTOP_FRAMEWORK.md`, `docs/ARCHITECTURE.md`         |
| What exists and what is verified             | `docs/CAPABILITY_MATRIX.md`, `capabilities/<name>/component.json` |
| What is generalizable and what is next       | `docs/FRAMEWORK_CANDIDATES.md`                                    |
| Meaning, errors, non-goals of one capability | `agent-docs/capabilities/<name>/CONTRACT.md`                      |
| Exact types                                  | `capabilities/<name>/contract.ts`                                 |
| How it works, how to use it, files to check  | `agent-docs/capabilities/<name>/README.md`                        |
| Per-platform findings and checklists         | `agent-docs/capabilities/<name>/research/`                        |
| Capability build-time memory and TODOs       | `agent-docs/capabilities/<name>/AGENTS.md`                        |
| CLI internals, `chain.*` config, migrations  | `agent-docs/framework/command/README.md`                          |
| SDK and Core internals                       | `agent-docs/framework/sdk/`, `agent-docs/framework/core/`         |
| Brand assets                                 | `agent-docs/framework/brand/`, `asset/`                           |
| Documentation site (Next.js, MDX)            | `site/`, `agent-docs/framework/site/README.md`                    |
| Working demo of every capability             | `apps/playground`                                                 |
