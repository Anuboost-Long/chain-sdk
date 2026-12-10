import { listen } from '@tauri-apps/api/event';

import type {
	ShortcutAction,
	ShortcutHandler,
	ShortcutsApi,
	ShortcutsUnsubscribe
} from './contracts/shortcuts';
import { isTauri } from './native';

const handlers: Record<ShortcutAction, Set<ShortcutHandler>> = {
	undo: new Set(),
	redo: new Set(),
	save: new Set(),
	selectAll: new Set()
};

let listening = false;

function typingInTextField(): boolean {
	const el = document.activeElement;
	return (
		el instanceof HTMLInputElement ||
		el instanceof HTMLTextAreaElement ||
		(el instanceof HTMLElement && el.isContentEditable)
	);
}

function deliver(action: ShortcutAction) {
	if (action !== 'save' && typingInTextField()) {
		document.execCommand(action);
		return;
	}
	for (const handler of handlers[action]) handler();
}

function actionForKey(event: KeyboardEvent): ShortcutAction | undefined {
	if (!event.ctrlKey || event.metaKey || event.altKey) return undefined;
	const key = event.key.toLowerCase();
	if (key === 'z') return event.shiftKey ? 'redo' : 'undo';
	if (key === 'y' && !event.shiftKey) return 'redo';
	if (key === 's' && !event.shiftKey) return 'save';
	if (key === 'a' && !event.shiftKey) return 'selectAll';
	return undefined;
}

function startListening() {
	if (listening) return;
	listening = true;
	if (navigator.platform.startsWith('Mac')) {
		// The native menu item for the declared action sends the event.
		if (isTauri())
			void listen<{ action: ShortcutAction }>('chain://shortcut', ({ payload }) =>
				deliver(payload.action)
			);
		return;
	}
	window.addEventListener('keydown', (event) => {
		const action = actionForKey(event);
		if (!action || handlers[action].size === 0) return;
		// In a text field the browser's own undo/redo/select all runs; save is ours always.
		if (action !== 'save' && typingInTextField()) return;
		event.preventDefault();
		deliver(action);
	});
}

export const shortcuts: ShortcutsApi = {
	on(action, handler): ShortcutsUnsubscribe {
		startListening();
		handlers[action].add(handler);
		return () => {
			handlers[action].delete(handler);
		};
	}
};
