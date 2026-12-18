# Documents

Declare `chain.documentTypes` in package.json, then:

```ts
desktop.documents.onOpen((doc) => openProject(doc.path)); // already readable and writable via desktop.folders
```

See CONTRACT.md (config, registration) and AGENTS.md (where the code lives, what's verified).
