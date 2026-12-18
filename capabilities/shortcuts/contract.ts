/**
 * Structural contract for the Shortcuts capability.
 * See CONTRACT.md for the semantic contract this type shape must satisfy.
 */

/** The standard shortcuts an app can take over. */
export type ShortcutAction = 'undo' | 'redo' | 'save' | 'selectAll';

export type ShortcutHandler = () => void;

export type ShortcutsUnsubscribe = () => void;

export interface ShortcutsApi {
	/**
	 * Calls `handler` when the user presses the shortcut for `action` (undo:
	 * ⌘Z / Ctrl+Z, redo: ⇧⌘Z / Ctrl+Shift+Z / Ctrl+Y, save: ⌘S / Ctrl+S, selectAll: ⌘A / Ctrl+A).
	 * The action must be declared in package.json under `chain.shortcuts`
	 * for ⌘ shortcuts to reach the page on macOS.
	 *
	 * While focus is in a text field, undo, redo and selectAll act on that
	 * field the way the browser does and the handler is not called; `save`
	 * always calls it.
	 * Synchronous: returns the unsubscribe immediately.
	 */
	on(action: ShortcutAction, handler: ShortcutHandler): ShortcutsUnsubscribe;
}
