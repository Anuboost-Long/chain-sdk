# Documents — build notes

Requested by chronos (request 08, `.chronos` folders).

- Config and Info.plist: `packages/cli/src/documentTypes.ts`, generated into
  `.chain/native/Info.plist` (Tauri merges it) with each icon in
  `.chain/native/documents/` mapped through `bundle.resources` into Resources.
- Native: `packages/cli/templates/documents.rs`; macOS `RunEvent::Opened` in `lib.rs`;
  `GrantSource::Opened` in `crates/core/src/folders.rs`.
- Verified (5 Dec 2026): a `chain build --debug --bundles app` in the playground has
  the merged Info.plist and the icon in Resources, and LaunchServices reports a test
  folder with that extension as a package (`com.apple.package` in its content type tree).
- Verified in chronos (user confirmed, 5 Dec 2026): a `.chronos` folder shows the app's
  icon and opens in the app on double-click.
- Gotcha: a folder created before the app was registered kept its plain-folder look until
  the app was copied to /Applications and launched once, `touch` was run on the folder, and
  Finder was restarted. Tell developers to expect that when testing.
- Not verified: a Dock drop onto the running app on its own, Windows/Linux, a notarised release build.
- TODO: Windows file association and Linux `.desktop` MimeType; single-instance launch
  arguments on Windows/Linux.
