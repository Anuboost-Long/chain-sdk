# Documents — semantic contract

An app declares document types in package.json; the OS opens them in the
app, and the page learns the path.

```json
"chain": { "documentTypes": [
  { "extension": "chronos", "name": "Chronos project", "icon": "asset/document.icns", "package": true }
] }
```

- `extension`: lowercase letters and digits, no dot. `name`: what Finder calls it.
  `icon`: a `.icns` file, relative to the app folder. `package`: the items are
  folders the OS shows as one file (macOS: the type conforms to `com.apple.package`).
- **Registration (macOS):** `chain build` generates an Info.plist that exports the
  type (`<app identifier>.document.<extension>`), registers the app as its editor
  and puts the icon in the app's Resources. The OS learns it when the built app is
  first seen (copied to Applications, or launched). `chain dev` runs a bare binary,
  not an app bundle, so nothing is registered there: test with a built app. Items created before the app was registered can keep
  looking like plain folders until the app is in /Applications and launched once,
  the item is touched, and Finder restarts.
- `desktop.documents.onOpen(handler)`: called with an `OpenedDocument` (a
  `desktop.folders` grant, `source: "opened"`, read-write over the document and
  everything inside it) for each document the OS opens in the app: double-click,
  Open With, or a drop on the Dock icon. A document opened before the first handler
  subscribes (the app was launched with it) is delivered to that handler once.
- Only paths whose extension is declared are accepted. Nothing outside the
  declared types is ever granted this way.
- **Windows and Linux:** the same call works for a path passed as a launch argument,
  but the OS registration (file association, icon) is not generated yet, and
  Windows/Linux can't present a folder as one file. Not done.
- Opening a second document while the app runs delivers it to the same handler
  (macOS). A page reload while subscribed can miss a document opened in between.
