// `chain init` doesn't nest a git repo inside an existing one (lazify
// follow-up). Runs on the built output: `npm run build && npm test`.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";

import { enclosingRepo } from "../dist/init.js";

test("a folder inside a repository reports that repository, so init skips git init", () => {
  const repo = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "chain-init-")));
  execFileSync("git", ["init"], { cwd: repo, stdio: "ignore" });
  const app = path.join(repo, "apps/notes");
  fs.mkdirSync(app, { recursive: true });
  assert.equal(enclosingRepo(app), repo);
});

test("a folder outside any repository gets its own", () => {
  assert.equal(enclosingRepo(fs.mkdtempSync(path.join(os.tmpdir(), "chain-init-"))), undefined);
});
