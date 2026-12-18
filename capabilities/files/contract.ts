/**
 * Structural contract for the Files capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

export interface PickedFile {
	/** The file's own name, e.g. "report.pdf" — never its path. */
	name: string;
	/** Size in bytes. */
	size: number;
	bytes: Uint8Array;
}

export interface PickOptions {
	/** Allow selecting more than one file. Default false. */
	multiple?: boolean;
	/** Only show files with these extensions (letters/digits, no leading dot). Omitted or empty: any file. */
	extensions?: string[];
}

export interface SaveOptions {
	/** The name the panel starts with, e.g. "backup-2026-09-28.json". A file name only, never a path. */
	suggestedName?: string;
	/** Allowed extensions (letters/digits, no leading dot); the first is appended if the user's name has none of them. */
	extensions?: string[];
}

export interface SavedFile {
	/** The name the user settled on — never its path. */
	name: string;
}

export interface SaveStream {
	/** The name the user settled on — never its path. */
	readonly name: string;
	/** Bytes written so far; updated each time a `write` resolves. */
	readonly bytesWritten: number;
	/** Resolves once the chunk is on disk. Await it before the next `write`. */
	write(chunk: Uint8Array): Promise<void>;
	/** Puts the finished file in place, replacing an existing one only now. */
	finish(): Promise<SavedFile>;
	/** Leaves no partial file and keeps any earlier file. Safe to call again, or after `finish`. */
	abandon(): Promise<void>;
}

export interface FilesApi {
	write(bytes: Uint8Array, options?: { extension?: string }): Promise<string>;
	read(reference: string): Promise<Uint8Array>;
	url(reference: string): Promise<string>;
	delete(reference: string): Promise<void>;
	/** Resolves `[]` when the user cancels. */
	pick(options?: PickOptions): Promise<PickedFile[]>;
	/** Always shows the save panel; resolves `null` when the user cancels. */
	save(bytes: Uint8Array, options?: SaveOptions): Promise<SavedFile | null>;
	/** Like `save`, but the file is handed over in pieces. Shows the panel once; resolves `null` when the user cancels. */
	saveStream(options?: SaveOptions): Promise<SaveStream | null>;
	/** Opens the file in the OS default app for its type, as double-clicking it would. */
	open(reference: string): Promise<void>;
	/** Shows the file selected in Finder / File Explorer. */
	reveal(reference: string): Promise<void>;
}
