# Credentials — research (Windows)

Status: **not started.** The capability returns `UNSUPPORTED` there and
`available()` is `false`, so an app falls back to session-only passwords
instead of storing anything in a file.

Likely native store: Windows Credential Manager (`CredWriteW`, `CredReadW`,
`CredDeleteW`), reachable through the `windows` crate chain-core already
depends on there. To resolve before implementing: the per-credential size
limit (2560 bytes for the blob), whether `CRED_PERSIST_LOCAL_MACHINE` or
`CRED_PERSIST_ENTERPRISE` is the right persistence, and how the target name
scopes to the app identifier.
