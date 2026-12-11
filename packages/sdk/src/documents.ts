import { listen } from '@tauri-apps/api/event';

import type {
	DocumentOpenHandler,
	DocumentsApi,
	DocumentsUnsubscribe,
	OpenedDocument
} from './contracts/documents';
import { invoke, isTauri } from './native';

const handlers = new Set<DocumentOpenHandler>();
let stopListening: Promise<() => void> | null = null;

export const documents: DocumentsApi = {
	onOpen(handler): DocumentsUnsubscribe {
		if (!isTauri()) return () => {};
		handlers.add(handler);
		if (handlers.size === 1) {
			stopListening = listen<OpenedDocument>('chain://document-opened', ({ payload }) => {
				for (const each of handlers) each(payload);
			});
			// Listening first, so a document opened in between isn't missed.
			void stopListening
				.then(() => invoke<OpenedDocument[]>('documents_subscribe', { subscribe: true }))
				.then((opened) => {
					for (const grant of opened) for (const each of handlers) each(grant);
				});
		}
		return () => {
			if (!handlers.delete(handler) || handlers.size > 0) return;
			void invoke('documents_subscribe', { subscribe: false });
			void stopListening?.then((stop) => stop());
			stopListening = null;
		};
	}
};
