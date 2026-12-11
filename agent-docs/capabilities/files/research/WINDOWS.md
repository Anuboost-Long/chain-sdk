# Files — Windows Research

Source: initial survey in `docs/chain-sdk-requests/02-files.md` (mneme's
capability request). **Not yet verified on real Windows hardware/CI — no
Windows machine was available while implementing this. Per chain-sdk
rule 3 (no single-platform contracts), this capability's contract stays
Draft, not stable, until someone runs the checklist below.**

## Approach

Same as macOS — `std::fs` is the same standard-library API on Windows;
there is no Windows-specific Rust code in `crates/core/src/files.rs`.

- **Data directory**: `app_handle.path().app_data_dir()` resolves to
  `%APPDATA%\<AppName>\` — handled by Tauri, same as `storage`. `files`
  creates a `files\` subdirectory there.

## Known risks to verify (not yet confirmed either way)

- **`MAX_PATH` (~260 char) limits.** This is the specific risk the
  request document flagged, and it's the reason `write()` never accepts
  a caller-provided filename: every stored file gets a short,
  capability-generated id (`generate_id()` — 16 hex chars) plus at most a
  short extension, never the app's own descriptive filename. The
  `attachment` table's `file_name` (display) vs. `file_path` (this
  capability's opaque reference) split already assumed this split, per
  the request doc. Still worth confirming the full resolved path
  (`%APPDATA%\<AppName>\files\<16-hex-chars>.<ext>`) stays comfortably
  under 260 chars for realistic `<AppName>` lengths — it should, by a
  wide margin, but "should" isn't "confirmed."
- **Antivirus/Defender transient file locks.** Smaller risk here than for
  `storage` (one write per file, not SQLite's constant read/write churn),
  but a `write()`/`delete()` racing a real-time scan is still worth
  triggering deliberately at least once.
- **Path separator assumptions.** `is_valid_reference()` in
  `crates/core/src/files.rs` rejects any reference containing anything
  other than ASCII alphanumerics and `.` — this already excludes both
  `/` and `\`, so there's no Windows-specific separator handling needed
  in the validator itself. Worth double-checking `PathBuf::join` behaves
  as expected with these Windows-clean reference strings (it should,
  since they never contain a separator of either kind).

## Checklist for whoever verifies this on Windows

- [ ] `cargo build`/`cargo check`/`cargo test -p chain-core` succeed.
- [ ] `chain doctor` + a fresh `chain init` + `npm run dev` produces a
      working app whose `files_write`/`files_read`/`files_resolve_path`/
      `files_delete` commands work end to end (mirror the macOS
      verification steps in `AGENTS.md`).
- [ ] Confirm the full resolved path length in a realistic `%APPDATA%`
      location stays well under `MAX_PATH`.
- [ ] Trigger a write/delete while Defender real-time protection is
      active and confirm no spurious lock failures under normal use.
- [ ] Update `docs/CAPABILITY_MATRIX.md`'s Windows column and this
      capability's `component.json` once confirmed.

## `pick()` on Windows (request 16) — not yet verified

`rfd`'s Windows backend (`win_cid`) shows the Common Item Dialog
(`IFileOpenDialog`) with the parent `HWND` from `set_parent`, which
makes it modal to that window — Windows has no sheet presentation, and
an owned dialog is the platform's equivalent. The async variant runs the
dialog on its own thread, so the Tauri command still doesn't block the
UI thread.

- [ ] Confirm the dialog is owned by the app window (stays on top of it,
      disables it) rather than free-floating.
- [ ] Confirm extension filters show up in the dialog's type dropdown.
- [ ] Confirm cancel resolves `[]` and a multi-select returns every file.

## `save()` on Windows (request 17) — not yet verified

Same rfd backend as `pick()`: `IFileSaveDialog`, owned by the parent
`HWND`. Check that it's owned by the app window, that the type filter
shows, that the OS's own overwrite prompt appears, and that a name
typed without an extension gets the first allowed one appended.

## `saveStream()` on Windows (kbach request 05) — researched, not yet verified

Design: after the panel is confirmed, write to a hidden temp file in the
chosen folder and `std::fs::rename` it over the chosen name in `finish()`.
Nothing below was run on Windows; this session had macOS only.

- **Rename over an existing file.** Rust's `fs::rename` replaces an
  existing target on Windows (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`).
  Recent std also retries an `ERROR_ACCESS_DENIED` through
  `SetFileInformationByHandle` (`FileRenameInfoEx`, Windows 10 1607+;
  rust-lang/rust#137528), aimed at read-only targets. Check the pinned
  toolchain's `library/std/src/sys/.../fs.rs` rather than trusting this.
- **The risk is an open target.** If another program holds the existing
  file open without `FILE_SHARE_DELETE` (a viewer, an editor, an antivirus
  scan), replacing it fails with access denied or a sharing violation. POSIX
  semantics (macOS) would succeed there. The contract therefore says: a
  failed `finish()` rejects with `NATIVE_FAILURE`, deletes the temp file,
  and keeps the old file. Don't fall back to delete-then-rename; that
  would break "an existing file is only replaced once the new one is
  finished".
- **Our own handle must be closed before the rename.** Close the temp
  file, then rename; renaming an open handle opened without
  `FILE_SHARE_DELETE` fails. Open with default std sharing and drop it first.
- **Temp name length.** Keep the suffix short and fixed (e.g.
  `.chain-save-<id>.part`, hidden attribute) so a chosen name near
  `MAX_PATH` doesn't push the temp past it; apply the existing
  `extended_length_path` prefix logic to the temp path as well.
- **Antivirus** may scan or briefly lock the temp file as it grows, and
  again at the rename. Expect rare transient access-denied errors; surface
  them as `NATIVE_FAILURE`, don't retry silently.
- **Window close** must abandon the stream: delete the temp file after
  closing the handle.

### Checklist for whoever verifies this on Windows

- [ ] `finish()` over an existing file nobody has open: replaced, no temp left.
- [ ] `finish()` over an existing file held open by another program (e.g.
      Notepad++ or a `FILE_SHARE_READ`-only handle): rejects
      `NATIVE_FAILURE`, old file intact, temp removed.
- [ ] `abandon()` after several `write`s: no temp, no file; with an
      existing file at the chosen name: that file untouched.
- [ ] Full disk (small VHD) during `write`: `NATIVE_FAILURE` with the OS text.
- [ ] A chosen path near `MAX_PATH` still works.
- [ ] Closing the window mid-stream leaves no temp file.
