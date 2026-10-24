import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { pruneLargeCache } from "./clean.js";
import { buildFeaturesOrExit } from "./features.js";
import { ansi, freshState, makeColor, printFailureSummary, processLine } from "./nativeOutput.js";
import {
  buildCacheDir,
  keepsBuildCacheOrExit,
  prepareChainApp,
  nativeProjectDir,
  releaseDir,
  releaseFolder,
  resolveTauriBin,
  taskkillPath,
  tauriEnv
} from "./nativeProject.js";
import { buildPermissionArgs, syncPermissionsOrExit } from "./permissions.js";
import {
  readUpdatesConfigOrExit,
  signingEnvOrExit,
  signingIdentityConfig,
  takeNotesOrExit,
  updateArch,
  updaterBuildConfig,
  writeUpdateFiles
} from "./updates.js";

const SHIPPED_EXTENSIONS = new Set([".app", ".dmg", ".msi", ".exe", ".deb", ".rpm", ".AppImage"]);

/** Tauri's bundle folder in Cargo's `target` for this build's target and profile. */
function bundleDir(target: string, args: string[]): string {
  const { triple } = updateArch(args);
  const profile = args.includes("--debug") ? "debug" : "release";
  return path.join(target, ...(triple ? [triple] : []), profile, "bundle");
}

/** Empties Tauri's bundle folder before a build. Tauri never does, so a
 * bundle from an earlier build or app name would otherwise ship again. */
export function clearBundles(target: string, args: string[]): void {
  fs.rmSync(bundleDir(target, args), { recursive: true, force: true });
}

/** `--target macos-all`: every Mac build, universal first so the thin ones
 * reuse the two architectures it compiled, and their feed entries replace
 * its larger archive. */
const MAC_TARGETS = ["universal-apple-darwin", "aarch64-apple-darwin", "x86_64-apple-darwin"];

/** The args of each Tauri build `args` asks for — one, unless `--target macos-all`. */
export function targetRuns(args: string[]): string[][] {
  const index = args.indexOf("--target");
  if (index === -1 || args[index + 1] !== "macos-all") return [args];
  return MAC_TARGETS.map((triple) => args.map((arg, at) => (at === index + 1 ? triple : arg)));
}

/** Replaces this build's folder in release/ (see releaseFolder) with its app
 * and installers, out of Tauri's bundle folder, leaving other architectures'
 * folders. On Windows that's the installers alone: the bare `.exe` is no
 * `.app` counterpart, as only they set up WebView2. Returns what was copied,
 * relative to release/. */
export function collectRelease(cwd: string, target: string, args: string[]): string[] {
  const bundle = bundleDir(target, args);
  const folder = releaseFolder(updateArch(args).triple);
  const release = path.join(releaseDir(cwd), folder);
  fs.rmSync(release, { recursive: true, force: true });
  fs.mkdirSync(release, { recursive: true });
  const kinds = fs.existsSync(bundle) ? fs.readdirSync(bundle).map((kind) => path.join(bundle, kind)) : [];
  const shipped = kinds
    .filter((kind) => fs.statSync(kind).isDirectory())
    .flatMap((kind) => fs.readdirSync(kind).map((entry) => path.join(kind, entry)))
    .filter((file) => SHIPPED_EXTENSIONS.has(path.extname(file)));
  for (const file of shipped) {
    fs.cpSync(file, path.join(release, path.basename(file)), { recursive: true, verbatimSymlinks: true });
  }
  return shipped.map((file) => path.join(folder, path.basename(file)));
}

export async function build(args: string[]): Promise<void> {
  const cwd = process.cwd();
  prepareChainApp(cwd);

  const tauriBin = resolveTauriBin(cwd);
  if (!fs.existsSync(tauriBin)) {
    console.error("Error: Tauri CLI not found in node_modules/.bin — run `npm install` first.");
    process.exit(1);
  }

  const color = makeColor(Boolean(process.stdout.isTTY));
  console.log(color(ansi.bold + ansi.cyan, "⛓  chain build") + "\n");

  const updates = readUpdatesConfigOrExit(cwd);
  const notes = takeNotesOrExit(args);
  const signingEnv = updates ? signingEnvOrExit() : {};
  const updaterArgs = [...(updates ? updaterBuildConfig(updates) : []), ...signingIdentityConfig()];
  const permissionArgs = buildPermissionArgs(syncPermissionsOrExit(cwd));
  const { features, leftOut } = buildFeaturesOrExit(cwd);
  const featureArgs = features.length > 0 ? ["--features", features.join(",")] : [];
  const keepCache = keepsBuildCacheOrExit(cwd);
  // A developer's own CARGO_TARGET_DIR wins, and Chain never deletes it.
  const ownCache = !process.env.CARGO_TARGET_DIR;
  const target = process.env.CARGO_TARGET_DIR || buildCacheDir(cwd);
  let child: ReturnType<typeof spawn> | undefined;

  function killTree(signal: NodeJS.Signals): void {
    const pid = child?.pid;
    if (pid === undefined) return;
    if (process.platform === "win32") {
      try {
        execFileSync(taskkillPath(), ["/pid", String(pid), "/T", "/F"]);
      } catch {
        child?.kill();
      }
      return;
    }
    try {
      process.kill(-pid, signal);
    } catch {
      child?.kill(signal);
    }
  }

  process.on("SIGINT", () => killTree("SIGTERM"));
  process.on("SIGTERM", () => killTree("SIGTERM"));

  if (leftOut) console.log(color(ansi.gray, leftOut) + "\n");

  const runs = targetRuns(args);
  const written: string[] = [];
  const shipped: string[] = [];
  let code = 0;
  for (const [index, runArgs] of runs.entries()) {
    if (runs.length > 1) console.log(color(ansi.bold, `${index > 0 ? "\n" : ""}→ ${updateArch(runArgs).triple}`));
    // The frontend is the same for every target: built once, by the first.
    const frontendArgs = index > 0 ? ["--config", JSON.stringify({ build: { beforeBuildCommand: null } })] : [];
    clearBundles(target, runArgs);
    const state = freshState();
    const run = spawn(tauriBin, ["build", ...permissionArgs, ...updaterArgs, ...frontendArgs, ...featureArgs, ...runArgs], {
      cwd,
      env: { CARGO_TARGET_DIR: target, ...tauriEnv(cwd), ...signingEnv },
      stdio: ["ignore", "pipe", "pipe"],
      // Leader of its own process group, so an aborted build (Ctrl+C) can
      // kill the whole cargo/rustc tree, not just this one pid — same
      // reasoning as chain dev's restart handling.
      detached: process.platform !== "win32"
    });
    child = run;

    function handleChunk(chunk: Buffer): void {
      for (const rawLine of chunk.toString("utf8").split(/\r?\n/)) {
        processLine(rawLine, state, color);
      }
    }
    run.stdout.on("data", handleChunk);
    run.stderr.on("data", handleChunk);

    code = await new Promise((resolve) => run.on("exit", (c) => resolve(c ?? 1)));
    if (code !== 0) {
      printFailureSummary("Build", code, state, color);
      break;
    }
    if (updates) {
      try {
        written.push(...writeUpdateFiles(cwd, target, updates, runArgs, notes));
      } catch (error) {
        console.error(`\nError: the app built, but its update files couldn't be written: ${(error as Error).message}`);
        process.exit(1);
      }
    }
    shipped.push(...collectRelease(cwd, target, runArgs));
  }
  if (code === 0 && written.length > 0) {
    console.log(`\n${color(ansi.bold, "Update files")} (upload side by side, at the feed's address):`);
    for (const file of new Set(written)) console.log(`  ${path.relative(cwd, file)}`);
  }
  if (code === 0) {
    console.log(`\n${color(ansi.green, "● Build finished")}`);
    for (const file of shipped) console.log(`  release/${file}`);
  }
  if (ownCache && !keepCache) {
    fs.rmSync(target, { recursive: true, force: true });
    console.log(color(ansi.gray, 'Build cache removed (package.json "chain.cache" is false).'));
  } else if (ownCache && code === 0) {
    const manifest = path.join(nativeProjectDir(cwd), "Cargo.toml");
    const cachePruned = pruneLargeCache(manifest, target, { ...tauriEnv(cwd), CARGO_TARGET_DIR: target });
    if (cachePruned) console.log(color(ansi.gray, cachePruned));
  }
  process.exit(code);
}
