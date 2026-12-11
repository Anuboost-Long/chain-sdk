# Credentials — research (macOS)

Status: **source-read only; the real keychain has not been touched.** Request:
Kbach Studio `docs/chain-sdk-requests/02-credential-vault.md`.

## What native gives us

- The login keychain, through the Security framework's generic-password items
  (service + account → secret bytes). The `security-framework` crate (MIT/Apache)
  wraps it as `passwords::{set_generic_password, generic_password, delete_generic_password}`.
  It is already in the dependency tree (3.7.0, via reqwest's native-tls), so this
  adds no new crate.
- Mapping: `service` = the app's identifier (so two apps never meet),
  `account` = the app's key. Nothing else is stored; no file of our own.
- `set` creates or replaces; `delete` of a missing item returns
  `errSecItemNotFound` (-25300), which the capability turns into success;
  `get` of a missing item is the same code, which becomes `null`.

## Failure modes the contract has to name

| Situation | OSStatus | Chain result |
|---|---|---|
| Item not found | -25300 | `get` → `null`; `remove` → success |
| User denies the "allow access" prompt | -128 (`errSecUserCanceled`) / -25293 (`errSecAuthFailed`) | `PERMISSION_DENIED` |
| Keychain locked and no UI to unlock it (SSH session, login window) | -25308 (`errSecInteractionNotAllowed`) | `UNAVAILABLE` |
| No default keychain | -25307 | `UNAVAILABLE`; `available()` is `false` |
| A prompt nobody answers | never returns | `TIMEOUT` after 20 s |

The hang case is real: a keychain call that needs the user (unlock, or the
access prompt) blocks the calling thread until they answer. The capability
therefore runs every call on its own thread and stops waiting after 20 s; the
thread itself cannot be cancelled and returns when the prompt is answered.

## Dev builds prompt again after every rebuild

An item's access list trusts the app that created it, identified by its code
signature. `chain dev` binaries are ad-hoc signed, so every rebuild is a
different app to the keychain and the first `get` of an existing item shows
"wants to use your confidential information". A release build signed with a
stable identity does not. This is expected, not a bug; say so in the app's docs.

## `available()`

A read of a probe account that does not exist: `-25300` means the keychain
answered, so a real store works (true); any other status means it does not
(false). A missing item never shows a prompt, so this is safe to call at
startup.

## Not verified

Everything above is from the framework's headers and the crate's source. Live
checks are listed in `AGENTS.md` and wait for the user's go-ahead to write to
their login keychain.
