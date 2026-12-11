import type { CredentialsApi } from './contracts/credentials';
import { chainError, type ChainErrorCode } from './errors';
import { invoke, isTauri } from './native';

const CODES: ChainErrorCode[] = [
	'UNSUPPORTED',
	'INVALID_ARGUMENT',
	'PERMISSION_DENIED',
	'UNAVAILABLE',
	'TIMEOUT'
];

function requireTauri(method: string): void {
	if (!isTauri()) {
		throw chainError(
			'UNSUPPORTED',
			`desktop.credentials.${method}() requires running inside a Chain (Tauri) app — it can't work in a plain Node/browser context`
		);
	}
}

// Native errors are "CODE: message" and never contain the secret.
function toChainError(error: unknown, fallback: string) {
	if (typeof error === 'string') {
		const code = CODES.find((candidate) => error.startsWith(`${candidate}: `));
		if (code) return chainError(code, error.slice(code.length + 2));
	}
	return chainError('NATIVE_FAILURE', typeof error === 'string' ? error : fallback);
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
		throw toChainError(error, `credentials.${method}() failed`);
	}
}

export const credentials: CredentialsApi = {
	available: async () => {
		if (!isTauri()) return false;
		return call<boolean>('available', 'credentials_available');
	},
	set: (key, secret) => call<void>('set', 'credentials_set', { key, secret }),
	get: (key) => call<string | null>('get', 'credentials_get', { key }),
	remove: (key) => call<void>('remove', 'credentials_remove', { key })
};
