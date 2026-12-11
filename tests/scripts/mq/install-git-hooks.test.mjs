import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { hooksPathAction, installGitHooks } from "../../../scripts/githooks/install-git-hooks.mjs";

function cleanEnv() {
  return Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_")));
}

test("an unset hooksPath is set, ours is kept, the old .githooks is migrated, someone else's is left alone", () => {
  assert.equal(hooksPathAction(""), "set");
  assert.equal(hooksPathAction(undefined), "set");
  assert.equal(hooksPathAction("scripts/githooks\n"), "keep");
  assert.equal(hooksPathAction("E:\\Projects\\fuyu\\scripts\\githooks"), "keep");
  assert.equal(hooksPathAction("/home/me/fuyu/scripts/githooks/"), "keep");
  assert.equal(hooksPathAction(".githooks\n"), "migrate");
  assert.equal(hooksPathAction("E:\\Projects\\fuyu\\.githooks"), "migrate");
  assert.equal(hooksPathAction("/home/me/fuyu/.githooks/"), "migrate");
  assert.equal(hooksPathAction(".husky"), "foreign");
  assert.equal(hooksPathAction("/home/me/other/githooks"), "foreign");
});

test("installGitHooks sets core.hooksPath in a fresh repo, moves the old .githooks over and skips outside one", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "fuyu-git-hooks-"));
  const saved = { ...process.env };
  const hooksPath = () => execFileSync("git", ["config", "--local", "core.hooksPath"], { cwd: dir, env: cleanEnv(), encoding: "utf8" }).trim();
  try {
    for (const key of Object.keys(process.env)) if (key.startsWith("GIT_")) delete process.env[key];
    assert.equal(installGitHooks(dir), "skip");
    execFileSync("git", ["init", "-q"], { cwd: dir, env: cleanEnv() });
    assert.equal(installGitHooks(dir), "set");
    assert.equal(hooksPath(), "scripts/githooks");
    assert.equal(installGitHooks(dir), "keep");
    execFileSync("git", ["config", "--local", "core.hooksPath", path.join(dir, ".githooks")], { cwd: dir, env: cleanEnv() });
    assert.equal(installGitHooks(dir), "migrate");
    assert.equal(hooksPath(), "scripts/githooks");
  } finally {
    Object.assign(process.env, saved);
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
