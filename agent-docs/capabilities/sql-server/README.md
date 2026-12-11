# SqlServer Capability (`desktop.sqlServer`)

## How it works

- `crates/tiberius` is Chain's fork of tiberius 0.12.3 (see its
  `CHAIN_FORK.md`): `Client::batch` returns every token of a batch as an
  ordered `BatchEvent`; `Client::cancel_handle` lets another task make the
  reading task write a TDS attention packet; `money` is exact. TLS is rustls
  with the OS certificate store.
- `crates/core/src/sql_server/` owns connections (settings kept in memory
  only), sessions (one TDS connection each) and executions. An execution is a
  tokio task that turns batch events into the contract's events, with
  strictly increasing `sequence`, row batches of at most 1000 rows or about
  1 MiB, and a window of 4 unacknowledged batches (the task stops reading
  the socket while it is full).
- `packages/cli/templates/lib.rs` exposes `sql_server_*` commands and emits
  `chain://sql-server-event`; a page load closes the sessions the reloaded
  webview opened.
- `packages/sdk/src/sql-server.ts` registers the event handler before
  starting, runs events one at a time in order, and acknowledges each row
  batch when its handler promise settles.

## How to use it

```ts
const { connectionId } = await desktop.sqlServer.connections.open({
	host,
	port,
	authentication: { mode: 'sql', user, password }
});
const { sessionId } = await desktop.sqlServer.sessions.open(connectionId);
await desktop.sqlServer.queries.start(
	sessionId,
	crypto.randomUUID(),
	"SELECT 1; PRINT 'hi'",
	async (event) => {
		// started, resultSetStarted, rowBatch, message, ... then one of completed / cancelled / failed
	}
);
```

Semantics, errors and non-goals: `agent-docs/capabilities/sql-server/CONTRACT.md`.
The capability is compiled only when an app calls `desktop.sqlServer`
(Cargo feature `sql-server`).

## Files to check

- `capabilities/sql-server/contract.ts`, `agent-docs/capabilities/sql-server/CONTRACT.md`
- `crates/core/src/sql_server/{mod,value,error}.rs`
- `crates/tiberius/src/tds/stream/batch.rs`, `client/cancel.rs`,
  `client/connection.rs` (grep `CHAIN-FORK`)
- `crates/core/tests/sql_server_live.rs` — live checks; run with
  `KBACH_TEST_HOST/PORT/USER/PASSWORD` set (they skip without them)
- `packages/cli/templates/lib.rs` (`sql_server_*`), `packages/sdk/src/sql-server.ts`
- `agent-docs/capabilities/sql-server/research/MACOS.md` — driver choice and the TLS finding
