# Shortcuts

```ts
// package.json: "chain": { "shortcuts": ["undo", "redo", "save", "selectAll"] }
const off = desktop.shortcuts.on('undo', () => timeline.undo());
desktop.shortcuts.on('save', saveProject);
```

Undo/redo/select all inside a text field stay the browser's own. See CONTRACT.md for the
rules and AGENTS.md for where the code lives.
