import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { jobScript, psLiteral } from "../../../scripts/heavy/remote.mjs";
import { assertPwshStarts, deadline, PWSH } from "./pwsh.mjs";

const read = (name) => readFileSync(fileURLToPath(new URL(`../../../scripts/heavy/${name}`, import.meta.url)), "utf8").replace(/^\uFEFF/, "");

function runner(root) {
  execFileSync("git", ["init", "-q", path.join(root, "repo")]);
  const body = [read("remote-lock.ps1"), read("remote-target.ps1"), read("remote-job.ps1")].join("\n");
  return (name, extra = {}) => {
    const file = path.join(root, `${name}.ps1`);
    writeFileSync(file, jobScript({ step: name, root, id: "job", ...extra }, body), "utf8");
    return spawnSync("pwsh", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", file], { encoding: "utf8", timeout: 30_000 });
  };
}

test("a job cancelled before it wrote its pid leaves at once and never joins the line", { skip: PWSH.skip }, () => {
  assertPwshStarts(assert);
  const root = mkdtempSync(path.join(tmpdir(), "heavy-remote-job-"));
  try {
    const line = path.join(root, "locks", "wt-line");
    mkdirSync(line, { recursive: true });
    writeFileSync(path.join(line, `00000000000000000001-${process.pid}`), `${process.pid}\n`);
    const step = runner(root);
    assert.equal(step("cancel").status, 0);
    const run = step("run", { sha: "a".repeat(40), argv: [], origin: "", worktrees: 1, lightWorktrees: 0, pool: "heavy", subdir: "", env: {}, idleTimeoutSec: 0 });
    assert.equal(run.status, 130, `${run.signal} ${run.stdout} ${run.stderr}`);
    assert.equal(readFileSync(path.join(root, "out", "job.exit"), "utf8").trim(), "130");
    assert.equal(readdirSync(line).length, 1);
    assert.equal(existsSync(path.join(root, "locks", "wt-1")), false);
  } finally {
    rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});

test("a start that is sent twice launches the job once", { skip: process.platform !== "win32" && "starting a job needs Win32_Process" }, async () => {
  const root = mkdtempSync(path.join(tmpdir(), "heavy-remote-start-"));
  try {
    const step = runner(root);
    mkdirSync(path.join(root, "out"), { recursive: true });
    const count = path.join(root, "count.txt");
    writeFileSync(path.join(root, "out", "job.ps1"), `Add-Content -Path ${psLiteral(count)} -Value 1\n`);
    for (let attempt = 0; attempt < 2; attempt += 1) {
      const started = step("start");
      assert.equal(started.status, 0, `${started.stdout} ${started.stderr}`);
    }
    const by = deadline(30_000, "the job never ran");
    while (!existsSync(count)) {
      by();
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    await new Promise((resolve) => setTimeout(resolve, 3000));
    assert.equal(readFileSync(count, "utf8").trim().split("\n").length, 1);
  } finally {
    rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  }
});
