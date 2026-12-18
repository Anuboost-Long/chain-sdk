# Clipboard — macOS Research

## API

`NSPasteboard.generalPasteboard`, through `objc2-app-kit` (`NSPasteboard`,
`NSBitmapImageRep`, `NSImageRep` features; nothing new ships). Read on the
calling thread; no Swift.

- **Text:** `stringForType(public.utf8-plain-text)`; an empty string reads
  as `null`.
- **Image:** `public.png` is returned as it is. Otherwise `public.tiff`
  (what Cmd+Ctrl+Shift+4 screenshot copies and most apps put there) goes
  through `NSBitmapImageRep.imageRepWithData` then
  `representationUsingType(.png)`. ImageIO isn't used so that clipboard
  doesn't depend on the optional `vision` feature.
- **Copied files:** when `public.file-url` is on the pasteboard the image
  is `null`: Finder attaches the file's icon as TIFF, and pasting that
  would be wrong.

## Verified (macOS 27.0.1, a throwaway `chain init` app, `chain dev`, 9 December 2026)

Through the real IPC (`invoke("clipboard_read_text" / "clipboard_read_image")`
from the window, driven with `chain inspect --eval`), clipboard set from
another process:

- Text copied with `pbcopy`: `"one\ntwo"`, newline intact.
- Text on the clipboard, image read: empty body (`null` in the SDK).
- PNG copy (8.6 MB): returned, PNG signature intact, byte count equal
  to the source.
- TIFF-only copy: returned as PNG (signature `89 50 4E 47`).
- File copy (`set the clipboard to POSIX file`): image empty.
- Image on the clipboard, text read: `null`.
- `cargo test -p chain-core --lib clipboard::` — five tests on a private
  pasteboard (empty, text and empty text, TIFF→PNG, PNG as is, file copy).

## Not verified

- **The OS privacy prompt.** macOS 15.4+ has `NSPasteboard.accessBehavior`
  and may ask the person before an app reads what another app copied.
  The reads above were from a dev build with the clipboard set by
  `pbcopy`/`osascript`, and none blocked. A copy made in a GUI app
  (Safari, Preview, the screenshot tool), read by an app the person
  hasn't granted, hasn't been tried. That prompt is the OS's, not
  WebKit's "Paste" bubble.
- Time per call on a large screenshot (the 8.6 MB PNG returned within the
  2 s the check waited).
