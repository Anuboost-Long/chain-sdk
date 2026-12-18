/**
 * Structural contract for the Speech capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

/**
 * Which files inside an installed model are which, by relative name, and
 * the model's family. Mirrors sherpa-onnx's offline model types.
 */
export type AsrModelConfig =
	| { type: 'whisper'; encoder: string; decoder: string; tokens: string; language?: string }
	| { type: 'sense-voice'; model: string; tokens: string; language?: string; useItn?: boolean }
	| {
			type: 'moonshine';
			encoder: string;
			tokens: string;
			/** v1 packs. */
			preprocessor?: string;
			uncachedDecoder?: string;
			cachedDecoder?: string;
			/** v2 packs. */
			mergedDecoder?: string;
	  }
	| { type: 'paraformer'; model: string; tokens: string }
	| { type: 'transducer'; encoder: string; decoder: string; joiner: string; tokens: string }
	| { type: 'nemo-ctc'; model: string; tokens: string };

/** Transcribe with an installed model (see desktop.models) instead of the OS engine. */
export interface SpeechEngine {
	modelId: string;
	config: AsrModelConfig;
	/** Silero VAD, installed as its own model; `model` is its file name. */
	vad: { modelId: string; model: string };
}

/** A part of the file, in milliseconds from its start. `toMs` must be greater than `fromMs`. */
export interface TimeRange {
	fromMs: number;
	toMs: number;
}

export interface TranscribeOptions {
	/** BCP-47, e.g. "en-US". Omitted: the system locale. */
	locale?: string;
	/** Omitted: the OS's own recognizer. */
	engine?: SpeechEngine;
	/** Also return each word with its time. Default `false`. Rejects `UNSUPPORTED` with an installed-model `engine`, which doesn't report them yet. */
	words?: boolean;
	/** Transcribe only this part. Times in the result still count from the start of the file. */
	range?: TimeRange;
	/**
	 * Words and phrases to favour, such as product and project names. At most 100, each 1 to 100 characters
	 * (`INVALID_ARGUMENT`). A recognizer that can't use them ignores them: see `Transcript.vocabularyApplied`.
	 */
	vocabulary?: string[];
}

/** Where the sound is: a `desktop.files` reference (a string), or a file under a `desktop.folders` grant. */
export type SpeechSource = string | { path: string };

export interface TranscriptWord {
	text: string;
	startMs: number;
	endMs: number;
}

/** Which recognizer produced a transcript: the OS's, or an installed model. */
export type TranscriptEngine = { kind: 'system' } | { kind: 'model'; modelId: string };

export interface TranscriptSegment {
	startMs: number;
	endMs: number;
	text: string;
}

export interface Transcript {
	text: string;
	segments: TranscriptSegment[];
	/** Present when `words: true` was asked for. */
	words?: TranscriptWord[];
	/** The BCP-47 locale actually used. */
	locale: string;
	engine: TranscriptEngine;
	/** Present when `vocabulary` gave words: `true` if the recognizer favoured them, `false` if it ignored them. */
	vocabularyApplied?: boolean;
}

export interface SpeechApi {
	/**
	 * Transcribes on-device: an audio file, or a video file's first sound
	 * track, given as a `desktop.files` reference or as `{ path }` under a
	 * `desktop.folders` grant (so a video is never copied). One at a time. A
	 * file with no sound track rejects `NOT_FOUND`; a path outside every
	 * grant rejects `NOT_GRANTED`; a bad `range` rejects `INVALID_ARGUMENT`.
	 */
	transcribe(
		source: SpeechSource,
		options?: TranscribeOptions,
		onProgress?: (fraction: number) => void
	): Promise<Transcript>;
	/** Stops the running transcription, which rejects `CANCELLED`. No-op when idle. */
	cancel(): Promise<void>;
	/** BCP-47 locales `transcribe` accepts on this machine. */
	locales(): Promise<string[]>;
}
