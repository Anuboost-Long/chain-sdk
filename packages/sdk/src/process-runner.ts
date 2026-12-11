import { listen } from '@tauri-apps/api/event';

import type {
	ProcessArg,
	ProcessByteHandler,
	ProcessExit,
	ProcessHandle,
	ProcessOutputHandler,
	ProcessRunOptions,
	ProcessRunnerApi
} from './contracts/process-runner';
import { chainError, type ChainErrorCode } from './errors';
import { invoke, isTauri } from './native';

const INVALID_ARGUMENT_PREFIX = 'INVALID_ARGUMENT: ';
const NOT_FOUND_PREFIX = 'NOT_FOUND: ';
const PERMISSION_DENIED_PREFIX = 'PERMISSION_DENIED: ';
// A `cwd` is checked against desktop.folders' grants, and kill() can time out.
const OTHER_CODES: ChainErrorCode[] = ['NOT_GRANTED', 'UNAVAILABLE', 'TIMEOUT', 'UNSUPPORTED'];

function requireTauri(method: string): void {
	if (!isTauri()) {
		throw chainError(
			'UNSUPPORTED',
			`desktop.processRunner.${method}() requires running inside a Chain (Tauri) app — it can't work in a plain Node/browser context`
		);
	}
}

export function toChainError(error: unknown, fallback: string) {
	if (typeof error === 'string') {
		if (error.startsWith(INVALID_ARGUMENT_PREFIX)) {
			return chainError('INVALID_ARGUMENT', error.slice(INVALID_ARGUMENT_PREFIX.length));
		}
		if (error.startsWith(NOT_FOUND_PREFIX)) {
			return chainError('NOT_FOUND', error.slice(NOT_FOUND_PREFIX.length));
		}
		if (error.startsWith(PERMISSION_DENIED_PREFIX)) {
			return chainError('PERMISSION_DENIED', error.slice(PERMISSION_DENIED_PREFIX.length));
		}
		const code = OTHER_CODES.find((candidate) => error.startsWith(`${candidate}: `));
		if (code) return chainError(code, error.slice(code.length + 2));
	}
	return chainError('NATIVE_FAILURE', typeof error === 'string' ? error : fallback);
}

interface ProcessOutputEvent {
	id: string;
	stream: 'stdout' | 'stderr';
	data?: string;
	/** Base64, with `output: "bytes"`. */
	bytes?: string;
}

interface ProcessExitEvent {
	id: string;
	code: number | null;
	killed: boolean;
}

interface PendingProcess {
	onOutput: ProcessOutputHandler | ProcessByteHandler;
	resolveExit: (exit: ProcessExit) => void;
}

// Module-level: one shared pair of listeners multiplexes every running
// process by id, rather than each run() call registering (and later
// tearing down) its own. Set up lazily, once, the first time run() is
// ever called.
const pending = new Map<string, PendingProcess>();
let listenersReady: Promise<void> | null = null;

async function ensureListeners(): Promise<void> {
	if (!listenersReady) {
		listenersReady = Promise.all([
			listen<ProcessOutputEvent>('chain://process-output', (event) => {
				const { id, stream, data, bytes } = event.payload;
				const onOutput = pending.get(id)?.onOutput;
				if (!onOutput) return;
				if (bytes === undefined) (onOutput as ProcessOutputHandler)({ stream, data: data ?? '' });
				else (onOutput as ProcessByteHandler)({ stream, data: decodeBase64(bytes) });
			}),
			listen<ProcessExitEvent>('chain://process-exit', (event) => {
				const entry = pending.get(event.payload.id);
				if (!entry) return;
				pending.delete(event.payload.id);
				entry.resolveExit({ code: event.payload.code, killed: event.payload.killed });
			})
		]).then(() => undefined);
	}
	return listenersReady;
}

function decodeBase64(base64: string): Uint8Array {
	const binary = atob(base64);
	const bytes = new Uint8Array(binary.length);
	for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
	return bytes;
}

function generateProcessId(): string {
	if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
		return crypto.randomUUID();
	}
	return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

/** Starts a process through the native command `invokeName` and wires its output, exit and kill. Shared with media-tools. */
export async function startProcess(
	invokeName: string,
	params: Record<string, unknown>,
	onOutput: ProcessOutputHandler | ProcessByteHandler
): Promise<ProcessHandle> {
	// Listener attached, and this id registered in `pending`, *before*
	// native is ever asked to spawn anything — a fast process (spawn,
	// print, exit) can finish within a single IPC round trip, so if we
	// invoked first and only started listening after, its output could
	// already have fired (and been lost) before anyone was listening.
	// Generating the id client-side, not letting native hand one back,
	// is what makes registering-before-invoking possible at all. See
	// packages/cli/templates/lib.rs's matching comment on
	// process_runner_run.
	await ensureListeners();
	const id = generateProcessId();
	let exitResolve!: (exit: ProcessExit) => void;
	const exited = new Promise<ProcessExit>((resolve) => {
		exitResolve = resolve;
	});
	pending.set(id, { onOutput, resolveExit: exitResolve });

	try {
		await invoke<void>(invokeName, { id, ...params });
	} catch (error) {
		pending.delete(id);
		throw toChainError(error, 'processRunner.run() failed');
	}

	return {
		id,
		async kill(): Promise<void> {
			requireTauri('kill');
			try {
				await invoke<void>('process_runner_kill', { id });
			} catch (error) {
				throw toChainError(error, 'processRunner kill() failed');
			}
		},
		async write(text: string): Promise<void> {
			requireTauri('write');
			try {
				await invoke<void>('process_runner_write', { id, text });
			} catch (error) {
				throw toChainError(error, 'processRunner write() failed');
			}
		},
		async closeStdin(): Promise<void> {
			requireTauri('closeStdin');
			await invoke<void>('process_runner_close_stdin', { id });
		},
		exited
	};
}

export const processRunner: ProcessRunnerApi = {
	run(
		command: string,
		args: ProcessArg[],
		onOutput: ProcessOutputHandler | ProcessByteHandler,
		options?: ProcessRunOptions
	): Promise<ProcessHandle> {
		requireTauri('run');
		return startProcess(
			'process_runner_run',
			{
				command,
				args,
				stdin: options?.stdin,
				keepStdinOpen: options?.keepStdinOpen,
				cwd: options?.cwd,
				env: options?.env,
				bytes: options?.output === 'bytes'
			},
			onOutput
		);
	},

	async launch(command: string, args: string[]): Promise<void> {
		requireTauri('launch');
		try {
			await invoke<void>('process_runner_launch', { command, args });
		} catch (error) {
			throw toChainError(error, 'processRunner.launch() failed');
		}
	}
};
