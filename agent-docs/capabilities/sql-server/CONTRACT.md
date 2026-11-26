# SqlServer Capability — Contract

Status: **draft.** Verified live on macOS at the `chain-core` level only.
Requested by Kbach Studio (`docs/chain-sdk-requests/01-sql-server-sessions.md`
in the azure-data-studio repo).

## What this is

Chain Core owns TDS connections for an app whose JavaScript cannot open a
socket. The app opens sessions, starts a request on a session and receives the
results as ordered events. It never sees a driver, a socket or a connection
object.

## Driver

A **fork of tiberius 0.12.3** (Prisma, MIT/Apache-2.0), vendored in this repo as
`crates/tiberius`. Upstream version: `0.12.3`, published 2024-07-19. The fork adds:

1. Info/PRINT messages as items in the query stream, in order with result sets.
2. A cancel handle: `cancel()` may be called from any task and the task that
   is reading the response writes the TDS attention packet, then drains to the
   server's `DONE` with the attention bit, so the session survives.
3. `money`/`smallmoney` decoded as exact fixed-point, not `f64`.
4. `sql_variant` and CLR types decode instead of panicking, and a CLR type's
   own name is kept.

TLS is **rustls** with the operating system's certificate store
(`rustls-native-certs`), not native-tls: upstream tiberius with native-tls
fails every handshake against SQL Server 2022 on macOS (`connection closed via
error`, reproduced with unmodified tiberius 0.12.3 and certificate checks
off), while the same code with rustls connects. Details and evidence:
`agent-docs/capabilities/sql-server/research/MACOS.md`. The fork's changes are
listed in `crates/tiberius/CHAIN_FORK.md`.

## Identity

Four ids that are never conflated:

- **Profile** — the app's saved settings. Chain never sees or stores it.
- **Connection** (`connectionId`, minted by Chain) — runtime state of one
  validated set of settings.
- **Session** (`sessionId`, minted by Chain) — one server session (one TCP/TDS
  connection). Holds temp tables, `SET` options, database context and open
  transactions.
- **Execution** (`executionId`, minted by the **caller**) — one request on a
  session. Unique per session; reuse rejects `INVALID_ARGUMENT`.

## Operations

### `connections.test(settings)`
Opens and closes one connection. A server-side failure (bad login, unreachable
host, untrusted certificate, timeout) resolves `{ ok: false, error }`, never
rejects. It rejects only for an invalid argument.

### `connections.open(settings)` / `close(connectionId)`
`open` validates the settings against the server once and keeps them (password
included, in memory only) so later `sessions.open` calls can log in. `close`
closes every session on it. Passwords are never logged, echoed in an error, or
written to disk, and `ConnectionSettings` redacts the password in `Debug`.

### `sessions.open(connectionId)` / `close(sessionId)`
One session per call, concurrent across sessions. `open` returns the session's
current `database`. `close` rolls back anything uncommitted, as the server does
when a connection drops, and cancels a running request first.

### `sessions.changeDatabase(sessionId, database)`
Runs a database change on the session (`USE`) and returns the resulting
`database`. Rejects `UNAVAILABLE` while a request is running on the session.

### `queries.start(sessionId, executionId, sql, onEvent, options?)`
Sends one batch. Chain does **not** split on `GO`. Requests on one session are
serialized: starting a second while one runs rejects `UNAVAILABLE`. Resolves
once the request is accepted for execution; failure to *run* the SQL is an
`error` event, not a rejection.

### `queries.cancel(executionId)`
Sends a TDS attention signal. The request stops **on the server** — verifiable
from another session in `sys.dm_exec_requests`. Resolves once the request was
signalled; the terminal event is `cancelled`.

- **Cancel does not end the session** and does not roll anything back: an open
  transaction stays open, temp tables stay, `@@TRANCOUNT` is unchanged. SQL
  Server aborts a statement, not the transaction (unless the transaction was
  already doomed by the error). The app decides whether to roll back.
- `cancelled.sessionUsable` is `false` if the acknowledgement did not arrive
  within 5 s; the session is then closed and later calls reject
  `UNAVAILABLE` with reason `SESSION_LOST`.
- Cancelling an unknown or finished execution rejects `NOT_FOUND`.

## Events

Every event carries `executionId`, `sessionId` and a strictly increasing
`sequence` (from 1). Order is the order the server sent them in:

`started`, then per result set `resultSetStarted(columns)`, `rowBatch(rows)`*,
`resultSetEnded`, interleaved with `message`, `affectedRows` and
`databaseChanged` where the server produced them, then exactly one terminal
event. Nothing is delivered after it.

### Terminal events: exactly one per execution
- `completed { truncated }` — the batch ran to its end, **even if statements
  failed**. A statement error arrives as a non-terminal `error` event (zero or
  more), because the server continues with the rest of the batch.
- `cancelled { sessionUsable }` — the app called `queries.cancel` (or
  `timeoutMs` passed) and the server stopped the request.
- `failed { error }` — the execution cannot continue and no server outcome is
  known: the connection dropped, the session was lost (`SESSION_LOST`), a
  protocol error. The session is gone; later calls on it reject `UNAVAILABLE`.
  A `failed` is never followed by `completed` or `cancelled`.

- `message` carries PRINT text, informational messages and warnings with
  `number`, `state`, `severity` (class) and, when present, `procedure`/`line`.
  A PRINT between two result sets arrives between them.
- `databaseChanged { database }` is sent when the session's database context
  changes — including from user SQL such as `USE other_db` — from the server's
  database ENVCHANGE token, in order with the other events.
- `error` carries `SqlServerError` with `server` detail (number, severity,
  state, procedure, line). It is non-terminal (see above).
- Columns are identified by ordinal. Duplicate and empty names are legal.
- `affectedRows` is emitted per statement that returned no rows but reported a count.

### Backpressure and bounds
Row batches are bounded (at most 1000 rows or about 1 MiB, whichever first).
Chain keeps at most **4 batches in flight**; the SDK acknowledges a batch when
the `onEvent` promise for it settles, and Chain stops reading from the socket
while the window is full, so an unbounded result cannot grow memory. A cancel
still works while the window is full.

### Row cap
`options.maxRows` is counted per result set. The first set to reach it ends
with `resultSetEnded { truncated: true }`, the rest of the request is
cancelled on the server, and the terminal event is `completed { truncated: true }`
(not `cancelled`: the app did not cancel). Rows are never dropped silently.

**Later result sets are not announced.** Chain stops reading at the cap, so it
never learns whether, or how many, further sets exist; it cannot send a
`resultSetEnded` for a set it has not seen. `completed.truncated` is the signal
that results may be missing. Messages, affected counts and errors after the
capped result set are lost. Reading on to count them would mean pulling the
rest of a possibly huge set across the wire, which is what the cap is for.

## Values

Plain JS: `null` (SQL NULL, distinct from `""` and `0`), `boolean` (bit),
`number` (tinyint, smallint, int, finite real/float), `string` (char, varchar,
nchar, nvarchar, text, ntext; Unicode intact). Everything else is
`{ type, value }` with a string `value`, never a JS number: `bigint`,
`decimal` (also numeric), `money` (also smallmoney, exact), `date`, `time`,
`datetime` (also smalldatetime), `datetime2`, `datetimeoffset` (offset and
fractional precision kept), `binary` (hex), `uniqueidentifier`, `xml`,
non-finite floats.

`sql_variant` arrives as `{ type: "unsupported", value: "sql_variant" }`. CLR
types arrive as `{ type: "binary", value: <hex of the serialized bytes> }` and
the column's `sqlType` names them: `hierarchyid`, `geography`, `geometry`
(taken from the type name in the column metadata), or `udt` for a user's own
CLR type. Decoding the bytes is the app's job. A NULL in any of these columns is
`null`, and the rest of the row and the stream are unaffected.
`uniqueidentifier` text is uppercase, as SSMS shows it.

## Errors

Normalized `ChainErrorCode` at the boundary, plus `reason` and, for server
errors, `server` detail. Native detail never contains credentials. Mapping:
login failure → `PERMISSION_DENIED`/`LOGIN_FAILED`; unreachable host →
`UNAVAILABLE`/`HOST_UNREACHABLE`; untrusted certificate →
`UNAVAILABLE`/`CERTIFICATE_UNTRUSTED` (its own readable message); other TLS
failure → `UNAVAILABLE`/`TLS_FAILED`; connect timeout →
`TIMEOUT`/`CONNECT_TIMEOUT`; SQL errors → `NATIVE_FAILURE`/`SQL_ERROR`
with `server`; lost connection → `UNAVAILABLE`/`SESSION_LOST`. A build that
left the capability out rejects `UNSUPPORTED`.

## Sessions are never silently replaced
No transparent reconnect. A lost session ends the running execution with the
terminal `failed` (`SESSION_LOST`), and every later call on it rejects
`UNAVAILABLE`/`SESSION_LOST`. Chain never replays a write.

## Page reload
Sessions and connections belong to the webview that opened them and live in
memory only. When that page unloads (a reload or navigation), an
`on_page_load` hook in the app template closes all of its sessions, which rolls
back uncommitted work, and drops its connections, so a reload leaves no orphan
server sessions. An execution running at that moment ends with no event (no
page is left to receive it). After a reload the app reopens connections and
sessions itself; ids from before the reload reject `NOT_FOUND`.

## TLS
Encryption and certificate validation are on by default, against the OS
certificate store (rustls with `rustls-native-certs`).
`tls.trustUnverifiedCertificate: true` accepts an unverified certificate, per
connection, for development (`http.trustLoopbackCertificates` is the
precedent). `tls.encrypt: false` is for servers with no TLS at all. Failing on
an untrusted certificate is the distinct `CERTIFICATE_UNTRUSTED` error.

## Panics
A release build of an app that compiles in this capability uses
`panic = "unwind"` (package.json `chain.panic` overrides), and each execution
and each connect runs under a panic guard that turns a panic into `failed` or
`NATIVE_FAILURE` for that one request. See the command docs.

## Non-goals
- Splitting on `GO`, or any T-SQL parsing.
- Credential storage (the `credentials` capability).
- Windows/Entra/integrated authentication; only SQL authentication.
- Other databases, always-encrypted, bulk copy, table-valued parameters,
  parameterized queries (`sql` is sent as a batch), cluster features.
- Connection pooling: a session is one connection, owned by the app.
- Native menus.

## Platform status
macOS: experimental, verified live against SQL Server 2022 at the `chain-core`
level. Windows: not started. Linux: not planned. See `research/` and `AGENTS.md`.
