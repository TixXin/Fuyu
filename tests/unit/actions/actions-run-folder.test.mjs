import assert from "node:assert/strict";
import { statSync } from "node:fs";
import { test } from "node:test";
import { runProgram } from "../../../src/desktop/ui/features/actions/host/program.mjs";

test("a run step whose folder is gone names the folder, not the program", async () => {
  const here = { program: process.execPath, args: ["--version"] };
  await assert.rejects(runProgram({ ...here, cwd: "./no-such-folder-here" }), (error) => error.code === "no-folder" && error.message.includes("no-such-folder-here"));
  await assert.rejects(runProgram({ ...here, cwd: process.execPath }), { code: "no-folder" });
  await assert.rejects(runProgram({ program: "no-such-program-here", args: [], cwd: "." }), { code: "not-found" });
  const refuses = (code) => () => {
    throw Object.assign(new Error(`spawn ${code}`), { code, syscall: "spawn" });
  };
  await assert.rejects(runProgram({ ...here, cwd: process.execPath, execFile: refuses("ENOTDIR") }), { code: "no-folder" }, "Mac and Linux refuse a file at once");
  await assert.rejects(runProgram({ ...here, cwd: ".", execFile: refuses("E2BIG") }), { code: "bad-input" }, "the folder is fine");
});

test("a run step whose folder cannot even be looked at says so instead of never ending", { timeout: 60_000 }, async () => {
  const cwd = process.platform === "win32" ? "\\\\127.0.0.1\\no-such-share" : `/${"x".repeat(5_000)}`;
  assert.throws(() => statSync(cwd), (error) => error.code !== "ENOENT", "this folder fails in another way");
  await assert.rejects(runProgram({ program: process.execPath, args: ["--version"], cwd }), { code: "no-folder" });
});
