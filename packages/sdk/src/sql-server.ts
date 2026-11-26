import { listen } from '@tauri-apps/api/event';

import type {
	SqlServerApi,
	SqlServerConnectionInfo,
	SqlServerConnectionSettings,
	SqlServerError,
	SqlServerQueryEvent,
	SqlServerQueryHandler,
	SqlServerTestResult
} from './contracts/sql-server';
import { chainError } from './errors';
import { invoke, isTauri } from './native';

function requireTauri(method: string): void {
	if (!isTauri()) {
		throw chainError(
			'UNSUPPORTED',
			`desktop.sqlServer.${method}() requires running inside a Chain (Tauri) app — it can't work in a plain Node/browser context`
		);
	}
}

// Native sends the error as JSON: code, reason, message, server.
function toRejection(error: unknown, fallback: string): SqlServerError {
	if (typeof error === 'string' && error.startsWith('{')) {
		try {
			return JSON.parse(error) as SqlServerError;
		} catch {
			// not JSON after all
		}
	}
	// native.ts's "UNSUPPORTED: desktop.sqlServer isn't in this build ..." for a left-out capability.
	if (typeof error === 'string' && error.startsWith('UNSUPPORTED: ')) {
		return { code: 'UNSUPPORTED', message: error.slice('UNSUPPORTED: '.length) };
	}
	return { code: 'NATIVE_FAILURE', message: typeof error === 'string' ? error : fallback };
}

async function call<T>(
	method: string,
	command: string,
	args?: Record<string, unknown>
): Promise<T> {
	requireTauri(method);
	try {
		return await invoke<T>(command, args);
	} catch (error) {
		throw toRejection(error, `sqlServer.${method}() failed`);
	}
}

interface PendingExecution {
	onEvent: SqlServerQueryHandler;
	// Events are handled one at a time, in order; a row batch is acknowledged
	// when its handler settles, which is what slows the producer down.
	queue: Promise<void>;
}

const pending = new Map<string, PendingExecution>();
let listenerReady: Promise<void> | null = null;

function isTerminal(event: SqlServerQueryEvent): boolean {
	return event.kind === 'completed' || event.kind === 'cancelled' || event.kind === 'failed';
}

function deliver(event: SqlServerQueryEvent): void {
	const entry = pending.get(event.executionId);
	if (!entry) return;
	entry.queue = entry.queue.then(async () => {
		try {
			await entry.onEvent(event);
		} catch {
			// A throwing handler must not stop the stream or leave it unacknowledged.
		}
		if (event.kind === 'rowBatch') {
			try {
				await invoke('sql_server_acknowledge', { executionId: event.executionId });
			} catch {
				// The execution is gone; there is nothing left to acknowledge.
			}
		}
		if (isTerminal(event)) pending.delete(event.executionId);
	});
}

function ensureListener(): Promise<void> {
	listenerReady ??= listen<SqlServerQueryEvent>('chain://sql-server-event', (e) =>
		deliver(e.payload)
	).then(() => undefined);
	return listenerReady;
}

export const sqlServer: SqlServerApi = {
	connections: {
		test: (settings: SqlServerConnectionSettings): Promise<SqlServerTestResult> =>
			call('connections.test', 'sql_server_test', { settings }),
		open: (settings: SqlServerConnectionSettings) =>
			call<{ connectionId: string; info: SqlServerConnectionInfo }>(
				'connections.open',
				'sql_server_open_connection',
				{ settings }
			),
		close: (connectionId: string) =>
			call<void>('connections.close', 'sql_server_close_connection', { connectionId })
	},
	sessions: {
		open: (connectionId: string) =>
			call<{ sessionId: string; database: string }>('sessions.open', 'sql_server_open_session', {
				connectionId
			}),
		close: (sessionId: string) =>
			call<void>('sessions.close', 'sql_server_close_session', { sessionId }),
		changeDatabase: (sessionId: string, database: string) =>
			call<{ database: string }>('sessions.changeDatabase', 'sql_server_change_database', {
				sessionId,
				database
			})
	},
	queries: {
		async start(sessionId, executionId, sql, onEvent, options) {
			requireTauri('queries.start');
			await ensureListener();
			if (pending.has(executionId)) {
				throw chainError('INVALID_ARGUMENT', 'executionId is already in use.');
			}
			// Registered before native starts: a fast request can finish within one
			// IPC round trip, and its first events would otherwise have no listener.
			pending.set(executionId, { onEvent, queue: Promise.resolve() });
			try {
				await invoke<void>('sql_server_start_query', { sessionId, executionId, sql, options });
			} catch (error) {
				pending.delete(executionId);
				throw toRejection(error, 'sqlServer.queries.start() failed');
			}
		},
		cancel: (executionId: string) =>
			call<void>('queries.cancel', 'sql_server_cancel_query', { executionId })
	}
};
