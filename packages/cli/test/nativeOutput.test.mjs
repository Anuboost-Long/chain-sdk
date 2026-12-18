// The condensed `tauri dev`/`tauri build` output (lazify request 24). Runs on
// the built output: `npm run build && npm test`.

import assert from "node:assert/strict";
import { test } from "node:test";

import { freshState, makeColor, printFailureSummary, processLine } from "../dist/nativeOutput.js";

function summary(lines) {
  const printed = [];
  const log = console.log;
  console.log = (line) => printed.push(line);
  try {
    const state = freshState();
    for (const line of lines) processLine(line, state, makeColor(false));
    printed.length = 0;
    printFailureSummary("Build", 1, state, makeColor(false));
  } finally {
    console.log = log;
  }
  return printed.join("\n");
}

test("the failure summary names Cargo's error, not Tauri's wrapper banner after it", () => {
  const output = summary([
    "error: failed to run custom build command for `lazify v0.1.0 (/app/released)`",
    "  failed to read plugin permissions: failed to read file '/app/.chain/native/target/app_hide.toml'",
    "failed to build aarch64-apple-darwin binary: failed to build app",
    "       Error failed to build aarch64-apple-darwin binary: failed to build app"
  ]);
  assert.match(output, /error: failed to run custom build command for `lazify/);
  assert.doesNotMatch(output, /Error failed to build/);
});

test("a Tauri banner on its own is still the summary", () => {
  assert.match(summary(["       Error failed to bundle project: no icon"]), /Error failed to bundle project/);
});

test("the summary carries Cargo's cause, even after a blank line", () => {
  const output = summary([
    "error: failed to select a version for `chain-core`.",
    "    ... required by package `lazify v0.1.0 (/app/released)`",
    "versions that meet the requirements `*` (locked to 0.0.0) are: 0.0.0",
    "",
    "package `lazify` depends on `chain-core` with feature `dev` but `chain-core` does not have that feature.",
    "       Error failed to build app"
  ]);
  assert.match(output, /error: failed to select a version for `chain-core`/);
  assert.match(output, /depends on `chain-core` with feature `dev` but `chain-core` does not have that feature/);
  assert.doesNotMatch(output, /Error failed to build app/);
});

test("a long error keeps its headline and the end of its message, where the cause is", () => {
  const stdout = Array.from({ length: 40 }, (_, i) => `  cargo:rerun-if-changed=file${i}`);
  const output = summary([
    "error: failed to run custom build command for `lazify v0.1.0`",
    "  --- stdout",
    ...stdout,
    "  --- stderr",
    "  failed to read plugin permissions: failed to read file 'app_hide.toml' (os error 2)"
  ]);
  assert.match(output, /error: failed to run custom build command/);
  assert.match(output, /…/);
  assert.match(output, /failed to read plugin permissions/);
  assert.doesNotMatch(output, /file0\b/);
});

test("a new error replaces the last one's message", () => {
  const output = summary(["error: first", "first cause", "", "error: second", "second cause"]);
  assert.doesNotMatch(output, /first/);
  assert.match(output, /error: second\n  second cause/);
});
