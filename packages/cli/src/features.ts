import fs from 'node:fs';
import path from 'node:path';

interface ChainConfig {
	gpl?: unknown;
	capabilities?: unknown;
	panic?: unknown;
}

function readChainConfig(cwd: string): ChainConfig {
	const pkg = JSON.parse(fs.readFileSync(path.join(cwd, 'package.json'), 'utf8')) as {
		chain?: ChainConfig;
	};
	return pkg.chain ?? {};
}

/**
 * Cargo features an app turns on from its own package.json. Today only
 * one: `"chain": { "gpl": true }` builds chain-core with text-to-speech,
 * which links espeak-ng (GPL-3.0) — so the app's releases take on GPL-3.0
 * obligations. See agent-docs/capabilities/models/research/LICENSING.md.
 */
export function chainCoreFeatures(cwd: string): string[] {
	const gpl = readChainConfig(cwd).gpl;
	if (gpl !== undefined && typeof gpl !== 'boolean') {
		throw new Error('package.json "chain.gpl" must be true or false.');
	}
	return gpl ? ['chain-core/tts'] : [];
}

export function chainCoreFeaturesOrExit(cwd: string): string[] {
	try {
		return chainCoreFeatures(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}

/** The capabilities with native weight of their own (sherpa-onnx, Swift
 * bridges, codecs, a tokenizer, a TDS driver with TLS), by their name on `desktop`, and the app
 * crate feature that compiles each in (templates/native/Cargo.toml). Every
 * other capability is always compiled. */
const OPTIONAL_CAPABILITIES: Record<string, string> = {
	speech: 'speech',
	tts: 'tts',
	embeddings: 'embeddings',
	audioRecorder: 'audio-recorder',
	vision: 'vision',
	share: 'share',
	sqlServer: 'sql-server'
};

/** What `chain dev` compiles: everything, so every app shares one dev build cache. */
export const ALL_CAPABILITY_FEATURES = Object.values(OPTIONAL_CAPABILITIES);

const SOURCE_EXTENSIONS = new Set([
	'.ts',
	'.tsx',
	'.mts',
	'.cts',
	'.js',
	'.jsx',
	'.mjs',
	'.cjs',
	'.vue',
	'.svelte'
]);
const DESKTOP_USE = new RegExp(
	String.raw`\bdesktop\s*\??\.\s*(${Object.keys(OPTIONAL_CAPABILITIES).join('|')})\b`,
	'g'
);

function sourceFiles(dir: string): string[] {
	if (!fs.existsSync(dir)) return [];
	return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
		if (entry.name.startsWith('.') || entry.name === 'node_modules') return [];
		const file = path.join(dir, entry.name);
		if (entry.isDirectory()) return sourceFiles(file);
		return SOURCE_EXTENSIONS.has(path.extname(entry.name)) ? [file] : [];
	});
}

/** The optional capabilities the app's src/ calls as `desktop.<name>`. */
export function detectCapabilities(cwd: string): string[] {
	const used = new Set<string>();
	for (const file of sourceFiles(path.join(cwd, 'src'))) {
		for (const match of fs.readFileSync(file, 'utf8').matchAll(DESKTOP_USE)) used.add(match[1]);
	}
	return Object.keys(OPTIONAL_CAPABILITIES).filter((name) => used.has(name));
}

export interface CapabilitySelection {
	included: string[];
	/** Listed in package.json "chain.capabilities" rather than detected. */
	declared: boolean;
}

/** What `chain build` compiles in: package.json "chain.capabilities" when
 * it's there (the whole list, so it can also leave out a false detection),
 * else what src/ calls. */
export function selectCapabilities(cwd: string): CapabilitySelection {
	const declared = readChainConfig(cwd).capabilities;
	if (declared === undefined) return { included: detectCapabilities(cwd), declared: false };
	const names = Object.keys(OPTIONAL_CAPABILITIES);
	if (!Array.isArray(declared) || declared.some((name) => !names.includes(name))) {
		throw new Error(`package.json "chain.capabilities" must be a list of: ${names.join(', ')}.`);
	}
	return { included: names.filter((name) => declared.includes(name)), declared: true };
}

export function selectCapabilitiesOrExit(cwd: string): CapabilitySelection {
	try {
		return selectCapabilities(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}

/** `chain build`'s Cargo features — the GPL voices only when tts is in —
 * and the line naming what it leaves out, if anything. */
export function buildFeaturesOrExit(cwd: string): { features: string[]; leftOut?: string } {
	const selection = selectCapabilitiesOrExit(cwd);
	const gpl = chainCoreFeaturesOrExit(cwd);
	const features = [
		...capabilityFeatures(selection),
		...(selection.included.includes('tts') ? gpl : [])
	];
	const leftOut = leftOutCapabilities(selection).map((name) => `desktop.${name}`);
	if (leftOut.length === 0) return { features };
	const reason = selection.declared
		? 'not in package.json "chain.capabilities"'
		: 'not called from src/';
	return { features, leftOut: `Leaving out ${leftOut.join(', ')} — ${reason}.` };
}

export function capabilityFeatures(selection: CapabilitySelection): string[] {
	return selection.included.map((name) => OPTIONAL_CAPABILITIES[name]);
}

/** Every optional capability the selection leaves out. */
export function leftOutCapabilities(selection: CapabilitySelection): string[] {
	return Object.keys(OPTIONAL_CAPABILITIES).filter((name) => !selection.included.includes(name));
}

export type PanicStrategy = 'abort' | 'unwind';

/** How a release build treats a Rust panic. An app that compiles in SQL Server
 * unwinds, so a driver panic ends that one request instead of the whole app and
 * its unsaved work; every other app aborts (smaller). package.json
 * "chain.panic" overrides either way. */
export function panicStrategy(cwd: string): PanicStrategy {
	const configured = readChainConfig(cwd).panic;
	if (configured !== undefined) {
		if (configured !== 'abort' && configured !== 'unwind') {
			throw new Error('package.json "chain.panic" must be "abort" or "unwind".');
		}
		return configured;
	}
	return selectCapabilities(cwd).included.includes('sqlServer') ? 'unwind' : 'abort';
}

export function panicStrategyOrExit(cwd: string): PanicStrategy {
	try {
		return panicStrategy(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}
