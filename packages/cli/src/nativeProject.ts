import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { documentTypesOrExit } from './documentTypes.js';
import { mediaToolsOrExit } from './mediaTools.js';
import { ensureGitignore, generateNativeProject, readAppIdentity } from './native.js';
import { readOnlyFoldersOrExit } from './readOnlyFolders.js';
import { shortcutsOrExit } from './shortcuts.js';

/** Where the generated Tauri native project lives, out of day-to-day view
 * (see agent-docs/framework/command/README.md's `.chain/native` section). */
export function nativeProjectDir(cwd: string): string {
	return path.join(cwd, '.chain/native');
}

/** Where `chain build` puts what the developer ships: the app and its installers. */
export function releaseDir(cwd: string): string {
	return path.join(cwd, 'release');
}

const OS_NAMES: [RegExp, string][] = [
	[/darwin/, 'macos'],
	[/windows|win32/, 'windows'],
	[/linux/, 'linux']
];
const ARCH_NAMES: [RegExp, string][] = [
	[/^universal/, 'universal'],
	[/^(?:aarch64|arm64)/, 'arm64'],
	[/^(?:x86_64|x64|amd64)/, 'x64'],
	[/^(?:i686|ia32|x86)/, 'x86']
];

/** release/'s folder for a Rust target triple, or this machine's without
 * one: `<os>-<arch>`, e.g. `macos-arm64`, `macos-universal`, `windows-x64`. */
export function releaseFolder(triple: string | undefined): string {
	const platform = triple ?? `${process.arch}-${process.platform}`;
	const os = OS_NAMES.find(([pattern]) => pattern.test(platform))?.[1] ?? process.platform;
	const arch = ARCH_NAMES.find(([pattern]) => pattern.test(platform))?.[1] ?? process.arch;
	return `${os}-${arch}`;
}

const INSTALLER_PLATFORMS: Record<string, string> = {
	'.dmg': 'darwin',
	'.msi': 'windows',
	'.exe': 'windows',
	'.deb': 'linux',
	'.rpm': 'linux',
	'.AppImage': 'linux'
};

/** Moves a flat release/ (one build, from before it was split by
 * architecture) into the folder its installers' names say. Returns that
 * folder, or undefined when there was nothing to move. */
export function splitFlatRelease(cwd: string): string | undefined {
	const release = releaseDir(cwd);
	if (!fs.existsSync(release)) return undefined;
	const flat = fs.readdirSync(release).filter((entry) => !/^(?:macos|windows|linux)-/.test(entry));
	if (flat.length === 0) return undefined;
	const triples = flat.map((entry) => {
		const arch = /[_.](universal|aarch64|arm64|x86_64|x64|amd64|i686|x86)(?=[._-])/.exec(
			entry
		)?.[1];
		const platform = INSTALLER_PLATFORMS[path.extname(entry)];
		return arch && platform ? `${arch}-${platform}` : undefined;
	});
	const folder = releaseFolder(triples.find(Boolean));
	fs.mkdirSync(path.join(release, folder), { recursive: true });
	for (const entry of flat)
		fs.renameSync(path.join(release, entry), path.join(release, folder, entry));
	return folder;
}

/** Where `chain build` writes the update feed and its archives, kept apart
 * from the app. Not in `.cached`: the feed gathers every architecture's
 * build of a version, so it must outlive a cleared cache. */
export function updateFilesDir(cwd: string): string {
	return path.join(cwd, 'release-updates');
}

/** `chain build`'s Cargo target dir, unless package.json says `"chain": { "cache": false }`. */
export function buildCacheDir(cwd: string): string {
	return path.join(cwd, '.cached');
}

/** Whether `chain build` keeps its cache between builds: package.json
 * `"chain.cache"`, default true. Without it every build compiles from scratch. */
export function keepsBuildCache(cwd: string): boolean {
	const cache = JSON.parse(fs.readFileSync(path.join(cwd, 'package.json'), 'utf8')).chain?.cache;
	if (cache !== undefined && typeof cache !== 'boolean') {
		throw new Error('package.json "chain.cache" must be true or false.');
	}
	return cache ?? true;
}

export function keepsBuildCacheOrExit(cwd: string): boolean {
	try {
		return keepsBuildCache(cwd);
	} catch (error) {
		console.error(`Error: ${(error as Error).message}`);
		process.exit(1);
	}
}

/** taskkill by absolute path, so a `taskkill` earlier on PATH can't stand in for it. */
export function taskkillPath(): string {
	return path.join(process.env.SystemRoot ?? String.raw`C:\Windows`, 'System32', 'taskkill.exe');
}

export function resolveTauriBin(cwd: string): string {
	const bin = process.platform === 'win32' ? 'tauri.cmd' : 'tauri';
	return path.join(cwd, 'node_modules', '.bin', bin);
}

/** Where the dev inspector (see dev_inspector.rs) writes its port+token —
 * `chain inspect` reads the same path. Lands inside the native project's
 * own `target/`, which every scaffolded app already gitignores. */
export function inspectorInfoPath(cwd: string): string {
	return path.join(nativeProjectDir(cwd), 'target', 'chain-inspector.json');
}

/** Whether `cwd` is a Chain app: a package.json with a "chain" block or
 * @chain/cli, or a native project from before either existed. */
export function isChainApp(cwd: string): boolean {
	const pkgPath = path.join(cwd, 'package.json');
	if (!fs.existsSync(pkgPath)) return false;
	const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
	return (
		pkg.chain !== undefined ||
		pkg.devDependencies?.['@chain/cli'] !== undefined ||
		pkg.dependencies?.['@chain/cli'] !== undefined ||
		fs.existsSync(nativeProjectDir(cwd)) ||
		fs.existsSync(path.join(cwd, 'released/Cargo.toml')) ||
		fs.existsSync(path.join(cwd, 'src-tauri'))
	);
}

/** Exits the process with a clear error if `cwd` isn't a Chain app. */
export function checkChainApp(cwd: string): void {
	if (!isChainApp(cwd)) {
		console.error(
			'Error: this doesn\'t look like a Chain app (no package.json with a "chain" block or @chain/cli here).'
		);
		process.exit(1);
	}
}

/** checkChainApp, then brings `.chain/native` up to date from chain-sdk's
 * templates and package.json — recreating it if it's gone. Older layouts
 * keep their Cargo.lock when moved here, and their build cache moves to
 * `.cached`. */
export function prepareChainApp(cwd: string): void {
	checkChainApp(cwd);
	const native = nativeProjectDir(cwd);
	const legacy = ['released', 'native', 'src-tauri']
		.map((dir) => path.join(cwd, dir))
		.find((dir) => fs.existsSync(path.join(dir, 'Cargo.toml')));
	if (legacy && !fs.existsSync(native)) {
		fs.mkdirSync(path.dirname(native), { recursive: true });
		fs.renameSync(legacy, native);
		console.log(`  move     ${path.relative(cwd, legacy)} -> .chain/native`);
	}
	const oldCache = path.join(native, 'target');
	const cache = buildCacheDir(cwd);
	const hasBuilds =
		fs.existsSync(oldCache) &&
		fs.readdirSync(oldCache).some((entry) => entry !== 'chain-inspector.json');
	if (hasBuilds && !fs.existsSync(cache)) {
		fs.renameSync(oldCache, cache);
		console.log('  move     .chain/native/target -> .cached');
	}
	const oldRelease = path.join(cwd, 'released');
	if (fs.existsSync(oldRelease) && !fs.existsSync(releaseDir(cwd))) {
		const oldUpdates = path.join(oldRelease, 'updates');
		if (fs.existsSync(oldUpdates) && !fs.existsSync(updateFilesDir(cwd))) {
			fs.renameSync(oldUpdates, updateFilesDir(cwd));
			console.log('  move     released/updates -> release-updates');
		}
		fs.renameSync(oldRelease, releaseDir(cwd));
		console.log('  move     released -> release');
	}
	const split = splitFlatRelease(cwd);
	if (split) console.log(`  move     release/* -> release/${split}`);
	const dropped = dropRelocatedBuildScriptRuns(cache);
	if (dropped > 0)
		console.log(
			`  clean    ${dropped} build script results left from before the build cache moved`
		);
	const written = generateNativeProject(cwd);
	if (written.length > 0) {
		const shown =
			written.length > 4
				? `${written.slice(0, 4).join(', ')}, +${written.length - 4} more`
				: written.join(', ');
		console.log(`  generate .chain/native: ${shown}`);
	}
	if (ensureGitignore(cwd)) console.log("  update   .gitignore (Chain's rules for .chain/)");
}

/** Cargo's fingerprints ignore where the target dir is, so after it moves a
 * build script isn't rerun — yet files it wrote into its out/ (Tauri's
 * permission lists) still hold absolute paths into the old location. Each
 * run's `root-output` records the out/ it ran with; deleting a mismatched
 * run and its fingerprint makes Cargo rerun just that script. Returns how
 * many were deleted. */
export function dropRelocatedBuildScriptRuns(targetDir: string): number {
	const subdirs = (dir: string) =>
		fs.existsSync(dir)
			? fs
					.readdirSync(dir, { withFileTypes: true })
					.filter((e) => e.isDirectory())
					.map((e) => path.join(dir, e.name))
			: [];
	const profiles = subdirs(targetDir).flatMap((dir) => [dir, ...subdirs(dir)]);
	let dropped = 0;
	for (const profile of profiles) {
		for (const run of subdirs(path.join(profile, 'build'))) {
			const rootOutput = path.join(run, 'root-output');
			if (
				!fs.existsSync(rootOutput) ||
				fs.readFileSync(rootOutput, 'utf8') === path.join(run, 'out')
			)
				continue;
			fs.rmSync(run, { recursive: true, force: true });
			fs.rmSync(path.join(profile, '.fingerprint', path.basename(run)), {
				recursive: true,
				force: true
			});
			dropped++;
		}
	}
	return dropped;
}

/** Env for spawning `tauri dev`/`tauri build`: TAURI_APP_PATH points the
 * Tauri CLI at the hidden `.chain/native` project instead of the
 * `src-tauri`-next-to-cwd convention it looks for by default. */
export function tauriEnv(cwd: string): NodeJS.ProcessEnv {
	return {
		...process.env,
		CARGO_TERM_COLOR: 'always',
		FORCE_COLOR: '1',
		TAURI_APP_PATH: nativeProjectDir(cwd),
		// Always set, even to [], so Cargo rebuilds when the list goes away.
		CHAIN_READ_ONLY_FOLDERS: JSON.stringify(readOnlyFoldersOrExit(cwd)),
		CHAIN_SHORTCUTS: JSON.stringify(shortcutsOrExit(cwd)),
		CHAIN_MEDIA_TOOLS: JSON.stringify(mediaToolsOrExit(cwd)),
		CHAIN_DOCUMENT_TYPES: JSON.stringify(documentTypesOrExit(cwd).map((type) => type.extension))
	};
}

/** One Cargo target dir for every Chain app's `chain dev` builds on this
 * machine — the ~1 GB of compiled Tauri dependencies is identical across
 * apps, so each extra app only adds its own crate instead of another full
 * copy (same idea as Electron's shared Chromium download cache). A plain
 * build cache: deleting it only costs a rebuild. `chain build` uses the
 * app's own `.cached` instead (buildCacheDir). */
export function sharedDevTargetDir(): string {
	if (process.platform === 'darwin') {
		return path.join(os.homedir(), 'Library', 'Caches', 'chain', 'target');
	}
	if (process.platform === 'win32') {
		const localAppData = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local');
		return path.join(localAppData, 'chain', 'cache', 'target');
	}
	const cacheHome = process.env.XDG_CACHE_HOME || path.join(os.homedir(), '.cache');
	return path.join(cacheHome, 'chain', 'target');
}

/**
 * Where the app's SQLite file lives — the exact path Tauri's own
 * `app.path().app_data_dir()` resolves to (verified against tauri 2.11.5's
 * and dirs 6.0.0's source: `dirs::data_dir().join(identifier)`), joined
 * with `app.db` the way `templates/lib.rs`'s `get_db()` opens it. `chain
 * database` needs this to operate on the same file the running app uses,
 * without going through Tauri (which only exists inside a running app).
 */
export function resolveDbPath(cwd: string): string {
	const { identifier } = readAppIdentity(cwd);

	let baseDir: string;
	if (process.platform === 'darwin') {
		baseDir = path.join(os.homedir(), 'Library', 'Application Support', identifier);
	} else if (process.platform === 'win32') {
		if (!process.env.APPDATA) {
			console.error("Error: %APPDATA% isn't set — can't resolve the app's data directory.");
			process.exit(1);
		}
		baseDir = path.join(process.env.APPDATA, identifier);
	} else {
		const dataHome = process.env.XDG_DATA_HOME || path.join(os.homedir(), '.local', 'share');
		baseDir = path.join(dataHome, identifier);
	}
	return path.join(baseDir, 'app.db');
}
