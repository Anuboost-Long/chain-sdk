/**
 * Structural contract for the SqlServer capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

export interface SqlServerConnectionSettings {
	host: string;
	/** Ignored when `instance` is set. Default 1433. */
	port?: number;
	/** Named instance, resolved through SQL Browser (UDP 1434). */
	instance?: string;
	/** Initial database. Default: the login's default database. */
	database?: string;
	/** How to prove who the person is. Secrets in it are passed in per call; never stored, logged or echoed (see CONTRACT.md). */
	authentication: SqlServerAuthentication;
	tls?: {
		/** Default `true`. `false` is for servers with no TLS at all. */
		encrypt?: boolean;
		/** Default `false`. `true` accepts an unverified certificate (development). */
		trustUnverifiedCertificate?: boolean;
	};
	/** Milliseconds, covering connect + login. Default 15000. */
	connectTimeoutMs?: number;
}

export type SqlServerAuthentication =
	| { mode: 'sql'; user: string; password: string }
	/**
	 * The identity the operating system already holds: the signed-in user on
	 * Windows, an existing Kerberos ticket on macOS and Linux. No secret.
	 */
	| { mode: 'integrated'; servicePrincipalName?: string }
	/** A domain account. `user` may be `DOMAIN\name`. */
	| { mode: 'domainPassword'; user: string; password: string; servicePrincipalName?: string }
	/** A Microsoft Entra access token the app obtained. */
	| { mode: 'accessToken'; token: string };

export type SqlServerAuthenticationMode = SqlServerAuthentication['mode'];

export type SqlServerAuthenticationSupport = Record<
	SqlServerAuthenticationMode,
	| { available: true }
	| {
			available: false;
			/** Plain text for the person, e.g. "Needs Windows or a Kerberos ticket from kinit". */
			why: string;
	  }
>;

export interface SqlServerConnectionInfo {
	serverVersion: string;
	/** Who the server says this connection is (`SUSER_SNAME()`), e.g. "CORP\alice" or "sa". Never a secret. */
	login: string;
	database: string;
	encrypted: boolean;
}

export type SqlServerTestResult =
	{ ok: true; info: SqlServerConnectionInfo } | { ok: false; error: SqlServerError };

export interface SqlServerError {
	/** A normalized `ChainErrorCode`, plus the SQL Server specific `reason`. */
	code:
		| 'UNSUPPORTED'
		| 'UNAVAILABLE'
		| 'PERMISSION_DENIED'
		| 'INVALID_ARGUMENT'
		| 'NOT_FOUND'
		| 'TIMEOUT'
		| 'NATIVE_FAILURE';
	reason?:
		| 'LOGIN_FAILED'
		| 'HOST_UNREACHABLE'
		| 'CERTIFICATE_UNTRUSTED'
		| 'TLS_FAILED'
		| 'CONNECT_TIMEOUT'
		| 'SESSION_LOST'
		| 'SQL_ERROR'
		| 'AUTH_MODE_UNAVAILABLE'
		| 'NO_TICKET'
		| 'SPN_NOT_FOUND'
		| 'CLOCK_SKEW'
		| 'DOMAIN_CONTROLLER_UNREACHABLE'
		| 'AUTH_MODE_REFUSED';
	message: string;
	/** Present for `SQL_ERROR` and `LOGIN_FAILED` (when the server answered). */
	server?: SqlServerErrorDetail;
}

export interface SqlServerErrorDetail {
	number: number;
	severity: number;
	state: number;
	procedure?: string;
	line?: number;
}

/**
 * Cells that JavaScript can hold exactly arrive as themselves; everything else
 * is a tagged string. `null` is SQL NULL, never an empty string or zero.
 */
export type SqlValue =
	| null
	| boolean
	| number
	| string
	| {
			type:
				| 'bigint'
				| 'decimal'
				| 'money'
				| 'date'
				| 'time'
				| 'datetime'
				| 'datetime2'
				| 'datetimeoffset'
				| 'binary'
				| 'uniqueidentifier'
				| 'xml'
				| 'nonFiniteFloat'
				| 'unsupported';
			/**
			 * bigint: "-9223372036854775808". decimal/money: exact digits "123.4500".
			 * date: "2026-11-26"; time: "13:45:01.1234567"; datetime2: "2026-11-26T13:45:01.1234567";
			 * datetimeoffset: "2026-11-26T13:45:01.1234567+07:00"; binary: lowercase hex.
			 * nonFiniteFloat: "NaN" | "Infinity" | "-Infinity".
			 * unsupported: "sql_variant". CLR types are binary hex; see `SqlServerColumn.sqlType`
			 * ("hierarchyid", "geography", "geometry", or "udt" for a user's own).
			 */
			value: string;
	  };

export interface SqlServerColumn {
	/** Position in the row, from 0. Names may repeat or be empty. */
	ordinal: number;
	name: string;
	/** Lowercase SQL Server type name, e.g. "nvarchar", "decimal". */
	sqlType: string;
	nullable: boolean;
	precision?: number;
	scale?: number;
}

interface SqlServerEventBase {
	executionId: string;
	sessionId: string;
	/** Strictly increasing per execution, from 1. */
	sequence: number;
}

export type SqlServerQueryEvent = SqlServerEventBase &
	(
		| { kind: 'started' }
		| { kind: 'resultSetStarted'; resultSetIndex: number; columns: SqlServerColumn[] }
		| { kind: 'rowBatch'; resultSetIndex: number; rows: SqlValue[][] }
		| { kind: 'resultSetEnded'; resultSetIndex: number; rowCount: number; truncated: boolean }
		| {
				kind: 'message';
				text: string;
				number: number;
				state: number;
				severity: number;
				procedure?: string;
				line?: number;
		  }
		| { kind: 'affectedRows'; count: number }
		| { kind: 'databaseChanged'; database: string }
		/** Non-terminal: a statement failed and the batch may continue. */
		| { kind: 'error'; error: SqlServerError }
		/** Terminal. The batch ran to its end, even if statements failed. */
		| { kind: 'completed'; truncated: boolean }
		/** Terminal. The app cancelled (or the timeout passed) and the server stopped. */
		| { kind: 'cancelled'; sessionUsable: boolean }
		/** Terminal. The session was lost or the connection dropped; the session is gone. */
		| { kind: 'failed'; error: SqlServerError }
	);

export interface SqlServerQueryOptions {
	/** Rows per result set. The first set to reach it stops the request; later sets are not read (see CONTRACT.md). Default: no cap. */
	maxRows?: number;
	/** Milliseconds; the request is cancelled on the server when it passes. Default: none. */
	timeoutMs?: number;
}

/**
 * Receives events in order. The next batch is not delivered until the returned
 * promise settles — that is the backpressure (see CONTRACT.md).
 */
export type SqlServerQueryHandler = (event: SqlServerQueryEvent) => void | Promise<void>;

export interface SqlServerApi {
	authentication: {
		/** Which modes can work on this machine and build. Callable any time, before any connection exists; no network, no login attempt, no cost beyond a local check. */
		support(): Promise<SqlServerAuthenticationSupport>;
	};
	connections: {
		/** Opens and closes one connection. Never rejects for a server-side failure: returns `ok: false`. */
		test(settings: SqlServerConnectionSettings): Promise<SqlServerTestResult>;
		open(
			settings: SqlServerConnectionSettings
		): Promise<{ connectionId: string; info: SqlServerConnectionInfo }>;
		/** Closes the connection and every session still open on it. */
		close(connectionId: string): Promise<void>;
	};
	sessions: {
		/** Resolves with the session's current database. */
		open(connectionId: string): Promise<{ sessionId: string; database: string }>;
		/** Rolls back anything uncommitted. */
		close(sessionId: string): Promise<void>;
		changeDatabase(sessionId: string, database: string): Promise<{ database: string }>;
	};
	queries: {
		/**
		 * Resolves once the server has accepted the request; results arrive through
		 * `onEvent`, ending with exactly one terminal event: `completed`, `cancelled` or `failed`. `executionId`
		 * is generated by the caller and must be unique per session.
		 */
		start(
			sessionId: string,
			executionId: string,
			sql: string,
			onEvent: SqlServerQueryHandler,
			options?: SqlServerQueryOptions
		): Promise<void>;
		/** Stops the request on the server. Resolves once the request was signalled; the terminal event is `cancelled`. */
		cancel(executionId: string): Promise<void>;
	};
}
