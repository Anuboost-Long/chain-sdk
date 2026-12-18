import fs from 'node:fs';
import path from 'node:path';

export const SHORTCUT_ACTIONS = ['undo', 'redo', 'save', 'selectAll'];

/**
 * Standard shortcuts the app takes over, declared in its package.json:
 *
 *   "chain": { "shortcuts": ["undo", "redo", "save", "selectAll"] }
 *
 * Compiled into the app as CHAIN_SHORTCUTS (see templates/shortcuts.rs).
 * See agent-docs/capabilities/shortcuts/CONTRACT.md.
 */
export function shortcuts(cwd: string): string[] {
	const pkg = JSON.parse(fs.readFileSync(path.join(cwd, 'package.json'), 'utf8')) as {
		chain?: { shortcuts?: unknown };
	};
	const declared = pkg.chain?.shortcuts ?? [];
	if (!Array.isArray(declared) || declared.some((a) => !SHORTCUT_ACTIONS.includes(a as string))) {
		throw new TypeError(
			`package.json "chain.shortcuts" must be a list of: ${SHORTCUT_ACTIONS.join(', ')}.`
		);
	}
	return declared as string[];
}

export function shortcutsOrExit(cwd: string): string[] {
	try {
		return shortcuts(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}
