/**
 * Structural contract for the Clipboard capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

export interface ClipboardApi {
	/** The clipboard's plain text, or null when it holds none. */
	readText(): Promise<string | null>;
	/** The clipboard's image as PNG bytes, or null when it holds none. */
	readImage(): Promise<Uint8Array | null>;
}
