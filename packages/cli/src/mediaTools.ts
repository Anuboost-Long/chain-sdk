import fs from 'node:fs';
import path from 'node:path';

import { chainRoot } from './scaffold.js';

export const MEDIA_TOOLS = ['ffmpeg', 'ffprobe'];

// Rust target triples Tauri looks sidecars up by, and the build's arch names.
const MACOS_BINARIES: [string, string][] = [
	['aarch64-apple-darwin', 'arm64'],
	['x86_64-apple-darwin', 'x86_64'],
	['universal-apple-darwin', 'universal']
];

/**
 * Bundled tools the app asks for, declared in its package.json:
 *
 *   "chain": { "mediaTools": ["ffmpeg", "ffprobe"] }
 *
 * Compiled into the app as CHAIN_MEDIA_TOOLS (see templates/lib.rs). The
 * binaries come from chain's asset/media-tools (built by
 * scripts/media-tools/). See agent-docs/capabilities/media-tools/CONTRACT.md.
 */
export function mediaTools(cwd: string): string[] {
	const pkg = JSON.parse(fs.readFileSync(path.join(cwd, 'package.json'), 'utf8')) as {
		chain?: { mediaTools?: unknown };
	};
	const declared = pkg.chain?.mediaTools ?? [];
	if (!Array.isArray(declared) || declared.some((tool) => !MEDIA_TOOLS.includes(tool as string))) {
		throw new TypeError(
			`package.json "chain.mediaTools" must be a list of: ${MEDIA_TOOLS.join(', ')}.`
		);
	}
	return declared as string[];
}

export function mediaToolsOrExit(cwd: string): string[] {
	try {
		return mediaTools(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}

/** Where each declared tool's binary is copied inside `.chain/native` (Tauri's
 * `externalBin` naming), from where this Chain has it. Only tools this Chain
 * has binaries for (macOS today) appear. */
export function bundledBinaries(cwd: string): Map<string, string> {
	const found = new Map<string, string>();
	for (const tool of mediaToolsOrExit(cwd)) {
		const sources = MACOS_BINARIES.map(([triple, arch]) => [
			`binaries/chain-${tool}-${triple}`,
			path.join(chainRoot, 'asset/media-tools/macos', `${tool}-${arch}`)
		]);
		if (sources.every(([, source]) => fs.existsSync(source))) {
			for (const [destination, source] of sources) found.set(destination, source);
		}
	}
	return found;
}

/** `binaries/chain-<tool>` entries for tauri.conf.json's bundle.externalBin. */
export function externalBin(cwd: string): string[] {
	const tools = new Set<string>();
	for (const destination of bundledBinaries(cwd).keys()) {
		tools.add(destination.replace(/-(?:aarch64|x86_64|universal)-apple-darwin$/, ''));
	}
	return [...tools];
}
