# Clipboard — Windows Research

**Not implemented.** Both calls reject `UNSUPPORTED` on Windows.

Plan, from the Win32 clipboard API (the `windows` crate is already a
dependency):

- **Text:** `OpenClipboard`, `GetClipboardData(CF_UNICODETEXT)`, lock,
  read the UTF-16 up to its NUL, `CloseClipboard`. Retry `OpenClipboard`
  briefly: another process may hold it.
- **Image:** the registered `"PNG"` format first (what many apps and
  screenshot tools put there), else `CF_DIBV5`/`CF_DIB` — a bitmap
  without its file header — encoded to PNG. Alpha is the catch: `CF_DIB`
  from Snipping Tool may carry none.
- **Copied files:** `CF_HDROP` present → image `null`, like macOS.

- [ ] Copy text, a Snipping Tool region, and a file in Explorer; check
      all three against the contract.
