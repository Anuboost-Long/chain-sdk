# SQL Server — driver research (Windows)

Status: **not started.** Nothing here has been checked on Windows. See
`MACOS.md` for the candidate comparison and the TLS finding.

To verify once someone has a Windows machine:

- The rustls handshake against SQL Server, with the Windows certificate store
  (`rustls-native-certs`) validating a trusted certificate, and an untrusted
  one giving `CERTIFICATE_UNTRUSTED`.
- A build with no extra toolchain (`ring` needs a C compiler; aws-lc-rs would
  need cmake and nasm).
- Cancel and session recovery on Windows sockets.
- Named instances through SQL Browser.

## Domain authentication (request 04) — read from source, nothing run

Read 2026-11-28 in `crates/tiberius` and in `winauth` 0.0.4 (the crate
upstream tiberius uses; source downloaded and read, not built).

- `AuthMethod::Integrated` on Windows is `winauth::windows::NtlmSspiBuilder`.
  That builder hard-codes the SSPI package `"NTLM"` (`windows.rs`,
  `NTLM_PROVIDER`), although its comment says "negotiate for either kerberos or
  NTLM". So upstream's Windows integrated login is **NTLM only, never
  Kerberos**. A server or domain that disables NTLM refuses it. Kerberos on
  Windows needs the SSPI `"Negotiate"` package, which `winauth` does not
  offer: our own binding (for example `windows-sys`), then the same token
  exchange the tiberius code already does. Decision needed: ship NTLM-only
  first (works wherever NTLM is allowed, no new code beyond enabling the
  feature) or go straight to Negotiate.
- `AuthMethod::Windows(user, password)` is `winauth::NtlmV2ClientBuilder`:
  pure-Rust NTLMv2, with the SPN passed as the target. NTLM only.
- The SPN is `MSSQLSvc/<host>:<port>` from the connect settings
  (`Context::set_spn`). An alias or IP address gives a wrong name, hence the
  `servicePrincipalName` override.
- Errors from SSPI arrive as `io::Error` (Windows status codes); mapping them
  to the contract's reasons is new work.

To verify once someone has a domain-joined Windows machine and a server that
accepts domain logins:

- Integrated login with NTLM allowed, and the refusal when NTLM is disabled
  (`AUTH_MODE_REFUSED`).
- Whether Negotiate/Kerberos is needed in practice for the user's servers.
- The status codes for: no ticket, SPN not found, clock skew, no domain
  controller.
