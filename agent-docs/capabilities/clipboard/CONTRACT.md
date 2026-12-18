# Clipboard Capability — Contract

## What this is

Reads the system clipboard from the app, natively. Driven by Lazify's
request 31 (`docs/chain-sdk-requests/31-read-the-clipboard.md` in the
lazify-chain repo): pasting into an agent terminal must insert the
clipboard immediately, for text and for a copied screenshot alike, with no
WebKit "Paste" bubble and no `osascript` spawn plus temp file per paste.

## `readText()`

The clipboard's plain text, or `null` when it holds none. An empty string
is never returned: an empty text item reads as `null`. Rich text and HTML
are not read; where the clipboard holds a styled copy, the plain version
of it is what comes back.

## `readImage()`

The clipboard's image as **PNG bytes**, or `null` when it holds none,
whatever format the source app put there (a macOS screenshot copy is
usually TIFF; it is converted). The bytes are the image as copied, at its
full pixel size.

A copied **file** is not an image: when the clipboard holds file
references, `readImage()` is `null`, even though the OS also attaches the
file's icon as a picture.

## Both calls

- Read the clipboard as it is at the call; nothing is cached.
- Never modify it.
- Don't show a page permission prompt. (Whether the OS itself asks before
  a background app reads another app's copy is in research/MACOS.md.)

## Errors

- `UNSUPPORTED` — outside a Chain runtime, or on a platform without an
  implementation yet (Windows today).
- `NATIVE_FAILURE` — the OS refused the read or the image couldn't be
  converted.

## Non-goals

- **No writing** to the clipboard.
- **No change events.**
- **No rich text, HTML or file lists.**
- **How an image becomes something an agent can open** (a saved file, a
  path) stays the app's job.
