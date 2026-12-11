# SQL Server — driver research (macOS)

Status of the first table: **source-read, not live-verified** (written before
any test server existed). The updates below record what live testing found.
Request: Kbach Studio `docs/chain-sdk-requests/01-sql-server-sessions.md`.
Verdict at the time: no candidate met requirements 1 and 2 as published. The
Kbach Studio user chose to fork tiberius.

## The six checks

| #   | Requirement                                         | tiberius 0.12.3                                                                                                                                                                             | tiberius-ng 0.13.1                                                                                                                                                                            | mssql-client 0.20.2                                                                                                                                                                                |
| --- | --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Server-side cancel (attention) and session recovery | **Fail.** `AttentionSignal`/`DONE_ATTN` constants exist (`tds/codec/header.rs:15`, `token_done.rs:23`) but nothing sends them.                                                              | **Partial.** `Client::cancel_query(&mut self)` sends attention and drains to `DONE_ATTN` (`client.rs:474`). Needs `&mut Client`, so it cannot run while a task is blocked reading the stream. | **Pass on paper.** Split read/write halves, `CancelHandle::cancel(&self)` (`cancel.rs:10,169`); `RowStream::cancel` drains to the ack (`row_stream.rs:187`). Untested.                             |
| 2   | PRINT/info in order with result sets                | **Fail.** `get_info` decodes then logs via `tracing` (`stream/token.rs:192`); `QueryStream::poll_next` ends in `_ => continue` (`stream/query.rs:394`), so messages never reach the caller. | **Fail.** Same `_ => continue` (`stream/query.rs:394`).                                                                                                                                       | **Fail on the streaming path.** `RowStream` skips `Token::Info` (`row_stream.rs:155`); the connect path only logs it (`client/connect.rs:1477`).                                                   |
| 3   | Lossless decimal, bigint, datetimeoffset            | `Numeric` keeps `i128` + scale, so decimal is exact. **`money` is decoded to `f64`** (`column_data/money.rs:9`), not lossless. `DateTimeOffset` keeps offset and 100 ns increments.         | Not checked.                                                                                                                                                                                  | Default `decimal` feature uses `rust_decimal` (≤28 significant digits), so `decimal(30,10)` (A03) is out of range there (`column_parser.rs:367`). Behaviour with the feature off is **unchecked**. |
| 4   | Multiple result sets per batch                      | Pass (`result_set_index`, `stream/query.rs:371`).                                                                                                                                           | Presumed pass (same code).                                                                                                                                                                    | Pass (`switch_result_set`, `row_stream.rs`).                                                                                                                                                       |
| 5   | TLS with certificate validation                     | `native-tls` (default; OS store: SecureTransport / SChannel). `Config::trust_cert()` is the explicit opt-out; default is `Required` (`client/config.rs:58,136`).                            | Not checked.                                                                                                                                                                                  | rustls + `ring`, `webpki-roots` by default; OS roots only behind `native-certs` (`rustls-platform-verifier`). `trust_server_certificate` defaults to `false` (`mssql-tls/src/config.rs:78`).       |
| 6   | Licence                                             | MIT/Apache-2.0                                                                                                                                                                              | MIT/Apache-2.0 (per crates.io)                                                                                                                                                                | MIT OR Apache-2.0                                                                                                                                                                                  |

## Other facts that bear on the choice

- `crates/core` had no tokio in its production path by design. Every candidate
  is async and brings tokio in; the sql-server feature does, and Tauri builds it anyway.
- Maturity: tiberius is the established driver but its last release was
  2024-07-19. tiberius-ng was created 2026-08-29 and has three versions.
  mssql-client was first published 2025-12 with about 8k downloads, from a
  single organisation.
- SQL Server does not roll back an open transaction when a request is
  cancelled. The contract says a cancel leaves a transaction open.

## Options that were offered

1. **Fork tiberius** (MIT/Apache), vendored in the repo — chosen.
2. mssql-client plus a patch.
3. ODBC (`odbc-api` plus Microsoft's `msodbcsql18`): real cancel and full type
   fidelity, but the user must install Microsoft's driver.

## Update: TLS backend (found while implementing the fork)

The decision to keep native-tls did not survive a live test. Unmodified
tiberius 0.12.3 from crates.io, native-tls feature, `trust_cert()` (so no
certificate check at all), against SQL Server 2022 (16.0.4325.4) on macOS:
`Error forming TLS connection: connection closed via error`. The same program
with the `rustls` feature connected. So the failure is macOS's TLS stack
(Secure Transport) against this server, not the fork. The cause was not
isolated further.

The fork therefore uses rustls (`ring`) with `rustls-native-certs`, which
reads the OS certificate store, so the "validate against the OS store" intent
holds. Certificate checking stays on by default; an untrusted self-signed
certificate fails with the distinct `CERTIFICATE_UNTRUSTED` reason (live A02).
`http` still uses native-tls, so the two capabilities now differ. The Kbach
Studio session confirmed this change.

## Update: CLR types

The UDT column metadata (`UDT_INFO`) carries DB name, schema name, type name and
the assembly-qualified name as `B_VARCHAR`/`US_VARCHAR`. The fork reads the type
name, so `hierarchyid`, `geography` and `geometry` are named; a user's own CLR
type is `udt`. CLR values are always partially length-prefixed chunks.

## Live results (core level, macOS arm64, SQL Server 2022 container)

`crates/core/tests/sql_server_live.rs` (set `KBACH_TEST_HOST/PORT/USER/PASSWORD`):
A01, A02, A03, A04, A05, A06, A07, A09 (dropped connection through a TCP relay;
4-batch window with a full window cancelled; 1,000,000 rows), the row cap, and
sql_variant/CLR types pass. A08 belongs to the app.

## Not verified

- Windows and Linux, including the rustls handshake against SQL Server there.
- Behaviour with a server that is not SQL Server 2022.
- Malformed server data on driver paths other than the ones listed in `AGENTS.md`.

## Domain authentication (request 04) — read from source, nothing run

Read 2026-11-28 in `crates/tiberius` and in `winauth` 0.0.4.

- The fork's `Cargo.toml` has no `integrated-auth-gssapi` or `winauth` feature
  and no `libgssapi`/`winauth` dependency (trimmed on purpose, see
  `crates/tiberius/CHAIN_FORK.md`), so neither can be switched on today. The
  gated code is still in the source.
- `integrated` on Unix is the gated GSSAPI path (`connection.rs`): the default
  credential for the Kerberos mechanism, target `MSSQLSvc/<host>:<port>`, no
  password. On macOS that means the ticket cache that `kinit` or a Kerberos
  single sign-on extension filled. Not built or run; whether the `libgssapi`
  crate links against macOS's `GSS.framework` is **unchecked** and is the first
  thing to try. `GSS.framework`, `/usr/bin/kinit` and `/usr/bin/klist` exist
  on the dev Mac.
- **Correction to an earlier statement:** the password mode is not
  Windows-only in the `winauth` crate. `NtlmV2ClientBuilder` is plain Rust; only
  its SSPI half (`winauth::windows`) is `cfg(windows)`. The gate that keeps
  `AuthMethod::Windows` off macOS is tiberius's own
  `all(windows, feature = "winauth")`. So `domainPassword` on macOS is NTLMv2
  only (no Kerberos), after widening that gate. It works only where the server
  allows NTLM, and 0.0.4 is old (check the NTLMv2 implementation before
  trusting it with a domain password).
- GSSAPI errors are flattened to `Error::Gssapi(String)`; mapping the status
  codes to `NO_TICKET`, `SPN_NOT_FOUND`, `CLOCK_SKEW`,
  `DOMAIN_CONTROLLER_UNREACHABLE` is new work.
- `accessToken` is already in the driver and ungated (`AuthMethod::AADToken`,
  FedAuth in the login message). Never tested here.
- Test: the project's SQL Server container has no domain, so
  `integrated`/`domainPassword` need a Kerberos test realm (KDC) plus a server
  joined to it, or the user's own server. Not set up.
