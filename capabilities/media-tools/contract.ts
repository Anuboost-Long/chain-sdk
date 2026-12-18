/**
 * Structural contract for the Media tools capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

/** The tools an app can declare in `package.json` under `chain.mediaTools`. */
export type MediaToolName = 'ffmpeg' | 'ffprobe';

export type MediaToolUnavailableReason =
	/** The app's `chain.mediaTools` doesn't list it. */
	| 'NOT_DECLARED'
	/** Declared, but this build has no copy for this platform. */
	| 'NOT_BUNDLED';

export type MediaToolStatus =
	| {
			available: true;
			/** The version the tool reports, e.g. "9.1". */
			version: string;
			/** The licence of the build that ships, e.g. "LGPL-2.1-or-later". */
			license: string;
			/** Every encoder this build has, e.g. "h264_videotoolbox", "aac", "prores_ks". Empty for ffprobe. */
			encoders: string[];
			/** The ones in `encoders` that use hardware, e.g. "h264_videotoolbox". Whether this machine's hardware accepts one is known only by trying. */
			hardwareEncoders: string[];
	  }
	| {
			available: false;
			reason: MediaToolUnavailableReason;
			/** Plain text for the person, e.g. "This version of the app doesn't include ffmpeg for Windows". */
			why: string;
	  };

/** What the app shows in its notices screen to meet the licence terms. */
export interface MediaToolsNotice {
	license: string;
	/** The licence text, complete. */
	licenseText: string;
	/** Where the exact source of the shipped build is. */
	sourceUrl: string;
	/** The `./configure` line, so the build can be reproduced. */
	configuration: string;
}

export interface MediaToolOutputChunk {
	stream: 'stdout' | 'stderr';
	data: string;
}

export interface MediaToolByteChunk {
	stream: 'stdout' | 'stderr';
	data: Uint8Array;
}

export interface MediaToolExit {
	/** The real exit code, or `null` if the tool was killed. */
	code: number | null;
	/** `true` if `kill()` caused this exit. */
	killed: boolean;
}

export interface MediaToolHandle {
	readonly id: string;
	/** Stops the tool and everything it started; rejects `TIMEOUT` if any of it outlives 5 s. */
	kill(): Promise<void>;
	/** Resolves once the tool exits, however it exits. Never rejects. */
	readonly exited: Promise<MediaToolExit>;
}

export interface MediaToolRunOptions {
	/** `"bytes"`: `onOutput` gets `Uint8Array` chunks (frames piped out of ffmpeg). Default `"text"`. */
	output?: 'text' | 'bytes';
	/** Absolute path of an existing folder inside a `desktop.folders` grant. Default: the app's working directory. */
	cwd?: string;
}

export interface MediaToolsApi {
	/** Whether the tool is in this build, and which version. Runs it once; the answer is cached. */
	available(tool: MediaToolName): Promise<MediaToolStatus>;
	/**
	 * Starts a bundled tool with exactly `args`: Chain adds none and never
	 * looks the name up on `PATH`. Every argument is one argv element, never
	 * a shell string. File arguments are absolute paths inside a
	 * `desktop.folders` grant. Rejects `UNSUPPORTED` when `available()` is false.
	 */
	run(
		tool: MediaToolName,
		args: string[],
		onOutput: (chunk: MediaToolOutputChunk) => void,
		options?: MediaToolRunOptions & { output?: 'text' }
	): Promise<MediaToolHandle>;
	run(
		tool: MediaToolName,
		args: string[],
		onOutput: (chunk: MediaToolByteChunk) => void,
		options: MediaToolRunOptions & { output: 'bytes' }
	): Promise<MediaToolHandle>;
	/** The licence, source and configuration to show in the app's notices. Rejects `UNSUPPORTED` when no tool is bundled. */
	notice(): Promise<MediaToolsNotice>;
}
