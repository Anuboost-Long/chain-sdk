# Chain's fork of tiberius

Upstream: <https://github.com/prisma/tiberius>, version **0.12.3**
(published 2024-07-19), MIT/Apache-2.0. The licence files are kept as-is.
Why a fork and not the crate: `agent-docs/capabilities/sql-server/research/MACOS.md`.

Trimmed from upstream: tests, examples, docker files, the vendored-openssl,
integrated-auth, winauth, chrono/time/bigdecimal and async-std/smol
sql-browser features. SQL authentication only. TLS is the `rustls` feature
(OS certificates via rustls-native-certs); the `native-tls` feature still
compiles but fails against SQL Server 2022 on macOS.

Changes (search for `CHAIN-FORK` in `src/`):

1. `tds/stream/batch.rs` (new): `Client::batch` returns a `BatchStream` of
   `BatchEvent`s in wire order: result set metadata, rows, info/PRINT messages,
   statement errors, database changes, affected-row counts and the end.
2. `client/connection.rs`, `client/cancel.rs` (new): `Client::cancel_handle()`.
   `CancelHandle::cancel()` can be called from any task; the read poll then
   writes a TDS attention packet itself, so no second writer exists. The
   batch stream drains to the server's `DONE` with the attention bit.
3. `tds/codec/column_data/money.rs`, `token_col_metadata.rs`: `money` and
   `smallmoney` decode to `ColumnData::Numeric` with scale 4, not `f64`.
4. `tds/codec/type_info.rs`, `column_data/var_len.rs`: `sql_variant` and CLR
   types (`hierarchyid`, `geography`, `geometry`) decode instead of hitting
   `todo!()`; the CLR type's name is kept (`VarLenContext::udt_name`).
5. Panic paths reachable from user SQL or the server are errors: unknown
   token types, unsupported column types, an unmet encryption request
   (`pre_login.rs`).
