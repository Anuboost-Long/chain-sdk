import type {
	MediaToolName,
	MediaToolsApi,
	MediaToolsNotice,
	MediaToolStatus
} from './contracts/media-tools';
import { chainError } from './errors';
import { invoke, isTauri } from './native';
import { startProcess, toChainError } from './process-runner';

function requireTauri(method: string): void {
	if (!isTauri()) {
		throw chainError(
			'UNSUPPORTED',
			`desktop.mediaTools.${method}() requires running inside a Chain (Tauri) app — it can't work in a plain Node/browser context`
		);
	}
}

// One answer per tool: asking runs the tool, and the build doesn't change while the app runs.
const statuses = new Map<MediaToolName, Promise<MediaToolStatus>>();

export const mediaTools: MediaToolsApi = {
	available(tool) {
		requireTauri('available');
		let status = statuses.get(tool);
		if (!status) {
			status = invoke<MediaToolStatus>('media_tools_available', { tool }).catch((error) => {
				statuses.delete(tool);
				throw toChainError(error, 'mediaTools.available() failed');
			});
			statuses.set(tool, status);
		}
		return status;
	},

	run(
		tool: MediaToolName,
		args: string[],
		onOutput: never,
		options?: { output?: 'text' | 'bytes'; cwd?: string }
	) {
		requireTauri('run');
		return startProcess(
			'media_tools_run',
			{ tool, args, cwd: options?.cwd, bytes: options?.output === 'bytes' },
			onOutput
		);
	},

	async notice() {
		requireTauri('notice');
		try {
			return await invoke<MediaToolsNotice>('media_tools_notice');
		} catch (error) {
			throw toChainError(error, 'mediaTools.notice() failed');
		}
	}
} as MediaToolsApi;
