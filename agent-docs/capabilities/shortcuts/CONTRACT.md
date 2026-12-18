# Shortcuts — semantic contract

`desktop.shortcuts.on(action, handler)` delivers the standard undo, redo,
save and select-all shortcuts to the page as named actions.

- **Actions:** `undo` (⌘Z / Ctrl+Z), `redo` (⇧⌘Z / Ctrl+Shift+Z / Ctrl+Y), `save` (⌘S / Ctrl+S), `selectAll` (⌘A / Ctrl+A).
- **Declaring:** the app lists the actions it takes over in package.json,
  `"chain": { "shortcuts": ["undo", "redo", "save", "selectAll"] }`. `chain dev`/`chain build`
  compile the list in (CHAIN_SHORTCUTS). An undeclared action keeps the
  platform's default behaviour, so on macOS the page never sees ⌘Z.
- **Text fields:** while focus is in an input, textarea or contenteditable,
  undo/redo edit that field (the browser's own history), select all selects
  the field's text, and the handler is NOT called. `save` always calls the handler.
- **Cut, copy, paste** are never touched.
- **Select all, undeclared:** on macOS the menu's native Select All highlights
  all page text and never reaches the page; declare `selectAll` to decide
  what it means (e.g. select every clip).
- **Handlers:** several may be subscribed to one action; all are called.
  `on` returns the unsubscribe synchronously.
- **Windows/Linux:** there is no default menu, so keys reach the page. The SDK
  listens to `keydown` itself and calls `preventDefault` only when it
  delivers the action (so Ctrl+S doesn't open the browser's save).
  Declaration is not needed there.

Status: macOS experimental, Windows/Linux not yet run on real machines.
