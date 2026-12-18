/**
 * Structural contract for the Documents capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

/** The same shape as a `desktop.folders` grant (contracts don't import each other); it is one, with `source: "opened"`. */
export interface OpenedDocument {
	id: string;
	/** Absolute and canonical. */
	path: string;
	kind: 'folder' | 'file';
	access: 'readWrite';
	source: 'opened';
}

export type DocumentOpenHandler = (document: OpenedDocument) => void;

export type DocumentsUnsubscribe = () => void;

export interface DocumentsApi {
	/**
	 * Calls `handler` with each document the OS opens in the app: a
	 * double-click in Finder, Open With, or a drop on the Dock icon, for
	 * the document types the app declares in `package.json`
	 * (`chain.documentTypes`). The document is a read-write grant over the document
	 * and everything inside it, like a picked folder (`source: "opened"`).
	 * Documents opened before the first handler subscribes (the app was
	 * launched with one) are delivered to it right away, once.
	 */
	onOpen(handler: DocumentOpenHandler): DocumentsUnsubscribe;
}
