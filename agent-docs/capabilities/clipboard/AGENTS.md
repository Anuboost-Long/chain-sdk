# Clipboard Capability — Agent Memory

Scope: `desktop.clipboard.readText()` / `readImage()` — read the system
clipboard natively. Requested by Lazify (request 31 in
`lazify-chain/docs/chain-sdk-requests/`) so terminal paste is instant.

## What's already decided

- **Read only.** Writing, change events, rich text and file lists are
  non-goals; each needs its own request (rule 7).
- **Always compiled**, no Cargo feature: AppKit is already a dependency
  and nothing new ships.
- **`readImage()` is always PNG**, converted from TIFF when that's what
  the source app copied. A copied file is not an image (its icon is on
  the pasteboard as TIFF).
- **Null means nothing there.** Text: `null`, never `""`. Image: the IPC
  response is raw bytes, so an empty body is the "none" signal; the SDK
  maps it to `null`.
- **Sync commands** — each read is quick, and no spawn is the point.

## Status

- [x] macOS 27.0.1, throwaway `chain init` app, 9 December 2026 — see
      research/MACOS.md "Verified".
- [x] `cargo test -p chain-core --lib clipboard::`.

## Not done yet

- [ ] The OS's own privacy prompt for another app's copy (macOS 15.4+
      `accessBehavior`) — research/MACOS.md "Not verified".
- [ ] Lazify: `chain update` and port its paste path.
- [ ] Windows — research/WINDOWS.md. Linux not planned.
- [ ] Contract tests under `capabilities/clipboard/tests/`.
