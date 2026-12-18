# Clipboard Capability (`desktop.clipboard`)

## How it works

`readText()` and `readImage()` read the macOS general pasteboard
(`NSPasteboard`) in `crates/core/src/clipboard.rs`. A copied screenshot
is usually TIFF there, so `readImage()` converts it to PNG; a PNG copy is
returned as is. The image crosses the IPC as raw bytes
(`clipboard_read_image`), an empty body meaning no image. The Tauri
commands are in `templates/lib.rs`.

## How to use it

```ts
import { desktop } from '@chain/sdk';

const text = await desktop.clipboard.readText(); // string | null
const png = await desktop.clipboard.readImage(); // Uint8Array | null
```

No page permission prompt, no process spawn.

## Files to check

- `agent-docs/capabilities/clipboard/CONTRACT.md` — semantics and
  non-goals.
- `capabilities/clipboard/contract.ts` — the types.
- `crates/core/src/clipboard.rs` — the pasteboard reads and their tests.
- `packages/cli/templates/lib.rs` — the `clipboard_*` commands.
- `packages/sdk/src/clipboard.ts` — the SDK wrapper.
