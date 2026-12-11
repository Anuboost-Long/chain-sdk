# Credentials Capability — Contract

Status: **draft.** Requested by Kbach Studio
(`docs/chain-sdk-requests/02-credential-vault.md` in the azure-data-studio repo).

## What this is

A place for an app to keep short text secrets (a database password) in the
operating system's credential store instead of in its own files. The app picks
an opaque `key` (a profile id); Chain scopes it to the app's identifier, so two
apps never see each other's entries.

## Operations

### `credentials.available()`
Resolves `true` if a real OS store is usable now, `false` if not. Never
rejects. On macOS it is `true` when the login keychain answers; on every other
platform it is `false` for now.

### `credentials.set(key, secret)`
Creates or replaces the entry. Rejects:
- `UNSUPPORTED` — there is no OS store. **Nothing is ever written anywhere
  else**: no file, no app storage, no fallback of any kind.
- `INVALID_ARGUMENT` — `key` empty, over 256 bytes, or containing NUL; `secret`
  empty or over 4096 bytes. (To clear an entry, call `remove`.)
- `PERMISSION_DENIED` — the user denied access, or the store refused.
- `UNAVAILABLE` — the store is locked and cannot ask the user to unlock it.
- `TIMEOUT` — the store did not answer in 20 s (typically an unanswered
  prompt). The write may still complete if the prompt is answered later.

### `credentials.get(key)`
Resolves the secret, or `null` if there is no entry for `key` (including after
`remove`). Rejects with the same codes as `set` (except the argument limits on
`secret`).

### `credentials.remove(key)`
Deletes the entry without reading it. Idempotent: a missing entry resolves.
Same rejections as `set` (except the argument limits on `secret`).

## Rules

- **The secret stays out of everything else.** It is never in an error
  message, a log line, an event or the dev inspector's trace. `get` returns it
  to the calling window as the command's own result; nothing is broadcast.
- **No silent plaintext.** If there is no store, `set` rejects `UNSUPPORTED`.
  The app decides what a session-only password means.
- **Scoping.** On macOS the keychain item's service is the app's identifier
  and its account is `key`. Chain adds no other attribute and writes no file.
- **Writes are explicit.** Chain never creates an entry the app did not ask
  for; `available()` only reads.

## Non-goals

- Listing keys (the app knows its profile ids).
- Sync between machines, sharing between apps, a biometric prompt per read.
- Anything but short text secrets: no binary, no files, no certificates.
- Creating, unlocking or managing keychains.

## Platform status

macOS: implemented, **not yet verified against the real keychain.** Windows:
not started (`UNSUPPORTED`). See `research/` and `AGENTS.md`.
