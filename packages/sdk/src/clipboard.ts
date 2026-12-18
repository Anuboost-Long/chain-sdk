import type { ClipboardApi } from './contracts/clipboard';
import { chainError, type ChainErrorCode } from './errors';
import { invoke, isTauri } from './native';

// Native errors arrive as "CODE: message" — see templates/lib.rs.
const CODES: ChainErrorCode[] = ['UNSUPPORTED'];

async function call<T>(method: string, cmd: string): Promise<T> {
	if (!isTauri()) {
		throw chainError(
			'UNSUPPORTED',
			`desktop.clipboard.${method}() requires running inside a Chain (Tauri) app — it can't work in a plain Node/browser context`
		);
	}
	try {
		return await invoke<T>(cmd);
	} catch (error) {
		const message = typeof error === 'string' ? error : `clipboard.${method}() failed`;
		const code = CODES.find((candidate) => message.startsWith(`${candidate}: `));
		if (code) throw chainError(code, message.slice(code.length + 2));
		throw chainError('NATIVE_FAILURE', message);
	}
}

export const clipboard: ClipboardApi = {
	readText() {
		return call<string | null>('readText', 'clipboard_read_text');
	},

	async readImage() {
		const png = await call<ArrayBuffer | number[]>('readImage', 'clipboard_read_image');
		const bytes = png instanceof ArrayBuffer ? new Uint8Array(png) : Uint8Array.from(png);
		return bytes.length === 0 ? null : bytes;
	}
};
