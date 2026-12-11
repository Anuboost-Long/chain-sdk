# SqlServer Capability — Agent Memory

Scope: `desktop.sqlServer` — connections, sessions and streamed query
execution for SQL Server. Requested by Kbach Studio
(`docs/chain-sdk-requests/01-sql-server-sessions.md` in azure-data-studio).

Read order: root `AGENTS.md`, `docs/ARCHITECTURE.md`, this file,
`CONTRACT.md` + `capabilities/sql-server/contract.ts`, `research/MACOS.md`.

## Decided

- Driver: fork of tiberius 0.12.3 vendored in the repo (see `CONTRACT.md`).
  Decided by the Kbach Studio user via their session, after `research/MACOS.md`.
- rustls + OS certificate store, not native-tls (native-tls fails against SQL
  Server 2022 on macOS; evidence in `research/MACOS.md`). Exact decimals;
  lossless money; PRINT in the stream; a cancel handle for mid-read cancel.
- Cancel leaves an open transaction open.
- Three terminal events (`completed`, `cancelled`, `failed`); `error` is
  non-terminal. `databaseChanged` event. Page unload closes its sessions.
  maxRows: the first capped set stops the request; later sets are not announced.
- Backpressure by acknowledged batch window, not by dropping events.
- CLR types report their own name (`hierarchyid`, `geography`, `geometry`; a
  user's own is `udt`) from the type name in the column metadata, and their
  values are hex. `sql_variant` stays unsupported.
- Release builds of an app with `desktop.sqlServer` use `panic = "unwind"`
  (package.json `chain.panic` overrides). Measured on the playground with
  `--features sql-server`: 11,217,200 bytes with abort, 14,225,824 with unwind
  (+3.0 MB, +27%). No capability was found that relies on abort (no
  `catch_unwind` or abort calls elsewhere; `extern "C"` callbacks abort on a
  panic either way), but that is from reading the code, not a test. Panics are
  caught per execution and per connect; a panic on another driver path would
  end only that task.

## Decided: domain authentication (request 04, contract only)

- One capability, two first-class platforms: Windows and macOS. Modes:
  `sql`, `integrated`, `domainPassword`, `accessToken` (see `CONTRACT.md`).
- `settings.authentication` replaces top-level `user`/`password` (breaking,
  draft contract; Kbach Studio wires it after reading the contract).
- Order of work: Windows `integrated` + macOS `integrated` (Kerberos ticket),
  then `accessToken`, then `domainPassword` (Windows first via `winauth`,
  macOS NTLMv2 later).
- One login attempt per test/open/session open; no retry, no mechanism
  fallback chosen by Chain.
- Open: Windows `integrated` through upstream `winauth` is NTLM only (not
  Kerberos). Decide NTLM-first versus our own Negotiate binding
  (`research/WINDOWS.md`).

## Test server

Live checks use the Kbach Studio container on `127.0.0.1:14331` (SQL Server
2022). Its credentials live in the azure-data-studio repo's gitignored
`.local/test-server.env` — never copy them here, into logs or commits. Run
`crates/core/tests/sql_server_live.rs` with `KBACH_TEST_HOST/PORT/USER/PASSWORD`
set (it skips without them).

## Status

Fork and core module implemented (`crates/tiberius`, `crates/core/src/sql_server`),
Tauri commands in the template, SDK wrapper. Verified live at the `chain-core`
level on macOS: A01-A07, A09, row cap, CLR types. Kbach Studio's own app is
exercising it in a window. A08 is the app's job.

## TODO

- [ ] A real session test for the 4-batch window with a slow consumer in the app.
- [ ] Domain authentication. Interim, in `packages/sdk/src/sql-server.ts`:
      `authentication.support()` reports only `sql` as available, a non-`sql`
      mode rejects `UNSUPPORTED` / `AUTH_MODE_UNAVAILABLE`, and `sql` settings
      are sent to native as the old top-level `user`/`password`. Replace this
      with a native `support()` and native settings when the work below lands.
      Also: native doesn't return `info.login` yet. Sync `packages/sdk/src/contracts/sql-server.ts`,
      check `libgssapi` against macOS `GSS.framework`, add the fork features,
      map GSSAPI/SSPI status codes to the reasons, a Kerberos test realm.
- [ ] Windows and Linux: the rustls handshake against SQL Server, then everything else.
- [ ] Other driver paths that can still panic on malformed server data (`pre_login.rs`
      parse errors, `column_data/int.rs` odd lengths): turn them into errors.
- [ ] README/matrix/candidates are in `docs/`; keep them in step with this file.
