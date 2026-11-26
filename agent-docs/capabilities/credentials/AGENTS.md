# Credentials Capability — Agent Memory

Scope: `desktop.credentials` — short text secrets in the OS credential store.
Requested by Kbach Studio (`docs/chain-sdk-requests/02-credential-vault.md`).

Read order: root `AGENTS.md`, this file, `CONTRACT.md` + `capabilities/credentials/contract.ts`,
`research/MACOS.md`, then `crates/core/src/credentials.rs`.

## Decided
- macOS: login keychain generic passwords via the `security-framework` crate
  already in the tree; service = app identifier, account = key.
- No fallback store, ever. No store → `UNSUPPORTED`.
- Every OS call runs on its own thread with a 20 s wait, because a locked
  keychain or an access prompt blocks.
- Key listing and per-read biometrics are out of scope.

## Status
Implemented (`crates/core/src/credentials.rs`, template commands, SDK wrapper).
Unit-tested against a fake store: argument limits, not-found mapping,
idempotent remove, secret absent from errors, timeout. **Not yet run against
the real keychain.**

## TODO
- [ ] Live, with the user's go-ahead (it writes to their login keychain), using a
      throwaway service and removing it after: set → get; restart → get; remove →
      `get` is `null` and `security find-generic-password -s <service>` finds nothing;
      a locked keychain returns an error rather than hanging; `available()`.
- [ ] A30: no secret in readable files under `~/Library` besides the keychain.
- [ ] After a TIMEOUT, retry `get` while the first prompt is open: if prompts
      stack, add one in-flight guard around store calls.
- [ ] Windows Credential Manager (`research/WINDOWS.md`).
