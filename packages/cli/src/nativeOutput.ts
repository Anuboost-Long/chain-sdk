export const ansi = {
  reset: "\x1b[0m",
  bold: "\x1b[1m",
  dim: "\x1b[2m",
  cyan: "\x1b[36m",
  green: "\x1b[32m",
  yellow: "\x1b[33m",
  red: "\x1b[31m",
  gray: "\x1b[90m"
};

export type Color = (code: string, text: string) => string;

export function makeColor(enabled: boolean): Color {
  return (code, text) => (enabled ? `${code}${text}${ansi.reset}` : text);
}

// Only a fixed number of building-status updates per second, so a stream of
// "Compiling X" lines from cargo collapses into occasional progress updates
// instead of one printed line per crate.
const BUILDING_UPDATE_THROTTLE_MS = 400;

export type Status = "starting" | "building" | "ready" | "error" | "stopped";

interface ServiceState {
  status: Status;
  detail: string;
}

interface Tracked extends ServiceState {
  lastPrintedStatus: Status | null;
  lastPrintedAt: number;
}

export interface NativeOutputState {
  frontend: Tracked;
  native: Tracked;
  crateCount: number;
  warnings: number;
  errors: number;
  /** The last Cargo/rustc error's whole message, for printFailureSummary(). */
  errorMessage: string[];
  /** Still collecting errorMessage: a blank line doesn't end it, the next diagnostic does. */
  inErrorMessage: boolean;
  inDiagnosticBlock: boolean;
}

export function freshState(): NativeOutputState {
  return {
    frontend: { status: "starting", detail: "starting…", lastPrintedStatus: null, lastPrintedAt: 0 },
    native: { status: "starting", detail: "starting…", lastPrintedStatus: null, lastPrintedAt: 0 },
    crateCount: 0,
    warnings: 0,
    errors: 0,
    errorMessage: [],
    inErrorMessage: false,
    inDiagnosticBlock: false
  };
}

function glyph(status: Status, color: Color): string {
  switch (status) {
    case "ready":
      return color(ansi.green, "●");
    case "error":
      return color(ansi.red, "✘");
    case "stopped":
      return color(ansi.gray, "○");
    case "building":
      return color(ansi.yellow, "→");
    default:
      return color(ansi.gray, "·");
  }
}

/** Prints a condensed status line for a service, but only on a real status
 * change (starting → building → ready/error) or, while still "building", at
 * most every `BUILDING_UPDATE_THROTTLE_MS` — this is what keeps a stream of
 * "Compiling X v1.2.3" lines from becoming one printed line per crate. */
function maybePrintStatus(label: string, svc: Tracked, color: Color): void {
  const now = Date.now();
  const statusChanged = svc.status !== svc.lastPrintedStatus;
  const throttleElapsed = now - svc.lastPrintedAt > BUILDING_UPDATE_THROTTLE_MS;
  if (!statusChanged && !(svc.status === "building" && throttleElapsed)) return;
  console.log(`  ${label.padEnd(10)} ${glyph(svc.status, color)}  ${svc.detail}`);
  svc.lastPrintedStatus = svc.status;
  svc.lastPrintedAt = now;
}

/** Folds one raw output line from `tauri dev`/`tauri build` (which forwards
 * both Vite and cargo/tauri-cli output on a single stream) into the
 * condensed dashboard state, printing status-line updates as they happen.
 * Diagnostics (warning:/error: blocks, including their indented
 * continuation lines) are always printed in full — condensing never hides
 * a real build failure. */
// What ends an error's message: a Tauri banner, even inside Cargo's block,
// or — outside it — another diagnostic or Cargo moving on.
const TAURI_BANNER = /^\s*(?:Error|Warn|Info)\s/;
const NEXT_DIAGNOSTIC = /^\s*(?:warning:|Compiling\s|Finished\s|Running\s)|error[[:]/i;

export function processLine(rawLine: string, state: NativeOutputState, color: Color): void {
  const line = rawLine.replace(/\x1b\[[0-9;]*m/g, "");
  if (state.inErrorMessage) {
    if (TAURI_BANNER.test(line) || (!state.inDiagnosticBlock && NEXT_DIAGNOSTIC.test(line))) state.inErrorMessage = false;
    else if (line.trim()) state.errorMessage.push(line.trim());
  }
  if (!line.trim()) {
    state.inDiagnosticBlock = false;
    return;
  }

  if (state.inDiagnosticBlock) {
    console.log(`  ${color(ansi.dim, line)}`);
    return;
  }

  const compiling = line.match(/^\s*Compiling (\S+)/);
  if (compiling) {
    state.crateCount++;
    state.native.status = "building";
    state.native.detail = `compiling ${compiling[1]} (${state.crateCount} crate${
      state.crateCount === 1 ? "" : "s"
    })`;
    maybePrintStatus("Native", state.native, color);
    return;
  }
  if (/^\s*Finished/.test(line)) {
    state.native.status = "ready";
    state.native.detail = "built";
    maybePrintStatus("Native", state.native, color);
    return;
  }
  if (/^\s*Running `/.test(line)) {
    state.native.status = "ready";
    state.native.detail = "running";
    maybePrintStatus("Native", state.native, color);
    return;
  }
  const viteUrl = line.match(/Local:\s+(\S+)/);
  if (viteUrl) {
    state.frontend.status = "ready";
    state.frontend.detail = viteUrl[1];
    maybePrintStatus("Frontend", state.frontend, color);
    return;
  }
  if (/VITE v[\d.]+/.test(line)) {
    state.frontend.status = "building";
    state.frontend.detail = "starting…";
    maybePrintStatus("Frontend", state.frontend, color);
    return;
  }
  // Tauri CLI's own diagnostics: `Error <msg>` / `Warn <msg>`, no colon.
  // Single-line banners, so they don't open a diagnostic block.
  if (/^\s*Warn\s/.test(line)) {
    state.warnings++;
    console.log(`  ${color(ansi.yellow, line)}`);
    return;
  }
  if (/^\s*Error\s/.test(line)) {
    state.errors++;
    // Tauri's banner only wraps the cause; keep a Cargo/rustc error seen before it.
    if (state.errorMessage.length === 0) state.errorMessage = [line.trim()];
    state.native.status = "error";
    state.native.detail = "failed";
    maybePrintStatus("Native", state.native, color);
    console.log(`  ${color(ansi.red, line)}`);
    return;
  }
  if (/^\s*warning:/i.test(line)) {
    state.warnings++;
    state.inDiagnosticBlock = true;
    console.log(`  ${color(ansi.yellow, line)}`);
    return;
  }
  if (/error(\[|:)/i.test(line)) {
    state.errors++;
    state.errorMessage = [line.trim()];
    state.inErrorMessage = true;
    state.inDiagnosticBlock = true;
    if (state.native.status !== "ready") {
      state.native.status = "error";
      maybePrintStatus("Native", state.native, color);
    }
    console.log(`  ${color(ansi.red, line)}`);
    return;
  }
  // Unrecognized lines (Tauri CLI Info/Warn banners, stray tool output, ...)
  // still surface — condensing status never means swallowing output.
  console.log(`  ${color(ansi.dim, line)}`);
}

// A build script's error carries its whole stdout; its cause is at the end.
const SUMMARY_TAIL_LINES = 8;

/** The closing lines after `tauri build`/`tauri dev` exits non-zero: the last
 * error's headline and the end of its message, where Cargo says why, so the
 * cause isn't lost in the scrollback. */
export function printFailureSummary(label: string, code: number, state: NativeOutputState, color: Color): void {
  console.log(`\n${color(ansi.red, `✘ ${label} failed (exit ${code}).`)}`);
  const [headline, ...rest] = state.errorMessage;
  if (!headline) return;
  console.log(`  ${color(ansi.red, headline)}`);
  if (rest.length > SUMMARY_TAIL_LINES) console.log(`  ${color(ansi.dim, "…")}`);
  for (const line of rest.slice(-SUMMARY_TAIL_LINES)) console.log(`  ${line}`);
}
