# Shortcuts — build notes

- macOS: packages/cli/templates/shortcuts.rs swaps the default menu's Undo/Redo/Select All
  (matched by English title) for custom items with the same accelerators and
  prepends Save to File. Items emit `chain://shortcut` {action} to the focused window.
  Gotcha: the match is by the English title; a localised menu would not be swapped.
- Not verified yet: the real keystrokes in a running app (chronos to verify).
- TODO: Windows/Linux run; per-app custom shortcuts if a second action list is needed.
- Files: capabilities/shortcuts/contract.ts, packages/sdk/src/shortcuts.ts,
  packages/cli/src/shortcuts.ts (package.json validation, CHAIN_SHORTCUTS).
