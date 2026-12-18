# Credentials Capability (`desktop.credentials`)

## How it works

`crates/core/src/credentials.rs` holds a `Credentials` for the app, built from
the app's identifier. It validates arguments, then calls a `Store`: on macOS the
login keychain (generic password, service = identifier, account = key); on other
platforms a store that reports unavailable. Each store call runs on a new thread
and is awaited for 20 s, so a locked keychain or an unanswered prompt becomes
`TIMEOUT`, not a hang. A missing item is `null` (get) or success (remove).
The template's `credentials_*` commands return the secret only as the calling
window's command result.

## How to use it

```ts
if (await desktop.credentials.available()) {
  await desktop.credentials.set(profileId, password);
  const password = await desktop.credentials.get(profileId); // string | null
  await desktop.credentials.remove(profileId);
}
```

If `available()` is `false`, `set` rejects `UNSUPPORTED`; keep the password in
memory for the session instead and tell the user.

## Files to check

- `capabilities/credentials/contract.ts`, `agent-docs/capabilities/credentials/CONTRACT.md`
- `crates/core/src/credentials.rs`
- `packages/cli/templates/lib.rs` (`credentials_*`), `packages/sdk/src/credentials.ts`
- `agent-docs/capabilities/credentials/research/MACOS.md` — failure modes, dev-build prompts
