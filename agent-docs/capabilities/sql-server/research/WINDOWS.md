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
