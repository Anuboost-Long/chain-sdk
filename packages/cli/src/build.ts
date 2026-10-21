import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { pruneLargeCache } from "./clean.js";
import { chainCoreFeaturesOrExit } from "./features.js";
import { ansi, freshState, makeColor, printFailureSummary, processLine } from "./nativeOutput.js";
import {
  buildCacheDir,
  keepsBuildCacheOrExit,
  prepareChainApp,
  nativeProjectDir,
  releasedDir,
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

/** Replaces released/'s contents with this build's app and installers, out
 * of Tauri's bundle folders in Cargo's `target`. Keeps released/updates,
 * whose feed collects each architecture's build of a version. Returns
 * what was copied. */
export function collectReleased(cwd: string, target: string, args: string[]): string[] {
  const { triple } = updateArch(args);
  const profile = args.includes("--debug") ? "debug" : "release";
  const bundle = path.join(target, ...(triple ? [triple] : []), profile, "bundle");
  const released = releasedDir(cwd);
  fs.mkdirSync(released, { recursive: true });
  for (const entry of fs.readdirSync(released)) {
    if (entry !== "updates") fs.rmSync(path.join(released, entry), { recursive: true, force: true });
  }
  const kinds = fs.existsSync(bundle) ? fs.readdirSync(bundle).map((kind) => path.join(bundle, kind)) : [];
  const shipped = kinds
    .filter((kind) => fs.statSync(kind).isDirectory())
    .flatMap((kind) => fs.readdirSync(kind).map((entry) => path.join(kind, entry)))
    .filter((file) => SHIPPED_EXTENSIONS.has(path.extname(file)));
  for (const file of shipped) {
    fs.cpSync(file, path.join(released, path.basename(file)), { recursive: true, verbatimSymlinks: true });
  }
  return shipped.map((file) => path.basename(file));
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
  const features = chainCoreFeaturesOrExit(cwd);
  const featureArgs = features.length > 0 ? ["--features", features.join(",")] : [];
  const keepCache = keepsBuildCacheOrExit(cwd);
  // A developer's own CARGO_TARGET_DIR wins, and Chain never deletes it.
  const ownCache = !process.env.CARGO_TARGET_DIR;
  const target = process.env.CARGO_TARGET_DIR || buildCacheDir(cwd);
  const state = freshState();
  const child = spawn(tauriBin, ["build", ...permissionArgs, ...updaterArgs, ...featureArgs, ...args], {
    cwd,
    env: { CARGO_TARGET_DIR: target, ...tauriEnv(cwd), ...signingEnv },
    stdio: ["ignore", "pipe", "pipe"],
    // Leader of its own process group, so an aborted build (Ctrl+C) can
    // kill the whole cargo/rustc tree, not just this one pid — same
    // reasoning as chain dev's restart handling.
    detached: process.platform !== "win32"
  });

  function handleChunk(chunk: Buffer): void {
    for (const rawLine of chunk.toString("utf8").split(/\r?\n/)) {
      processLine(rawLine, state, color);
    }
  }
  child.stdout.on("data", handleChunk);
  child.stderr.on("data", handleChunk);

  function killTree(signal: NodeJS.Signals): void {
    const pid = child.pid;
    if (pid === undefined) return;
    if (process.platform === "win32") {
      try {
        execFileSync(taskkillPath(), ["/pid", String(pid), "/T", "/F"]);
      } catch {
        child.kill();
      }
      return;
    }
    try {
      process.kill(-pid, signal);
    } catch {
      child.kill(signal);
    }
  }

  process.on("SIGINT", () => killTree("SIGTERM"));
  process.on("SIGTERM", () => killTree("SIGTERM"));

  const code: number = await new Promise((resolve) => child.on("exit", (c) => resolve(c ?? 1)));
  if (code === 0 && updates) {
    try {
      const written = writeUpdateFiles(cwd, target, updates, args, notes);
      console.log(`\n${color(ansi.bold, "Update files")} (upload side by side, at the feed's address):`);
      for (const file of written) console.log(`  ${file}`);
    } catch (error) {
      console.error(`\nError: the app built, but its update files couldn't be written: ${(error as Error).message}`);
      process.exit(1);
    }
  }
  if (code === 0) {
    const shipped = collectReleased(cwd, target, args);
    console.log(`\n${color(ansi.green, "● Build finished")}`);
    for (const file of shipped) console.log(`  released/${file}`);
  } else {
    printFailureSummary("Build", code, state, color);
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
