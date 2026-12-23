import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const WINDOWS = process.platform === "win32";
export const script = (file) => fileURLToPath(new URL(`../../../scripts/${file}`, import.meta.url));
export const RUST = "src/desktop/tauri/src/lib.rs";

const cleanEnv = () => Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^(GIT_|FUYU_)/.test(name) && name.toUpperCase() !== "PATH"));

export function world(work) {
  const root = realpathSync(mkdtempSync(path.join(WINDOWS ? tmpdir() : "/tmp", "change-base-")));
  const bin = path.join(root, "bin");
  const calls = path.join(root, "calls.log");
  mkdirSync(bin);
  const env = { ...cleanEnv(), PATH: `${bin}${path.delimiter}${process.env.PATH}`, HOME: root, FAKE_CALLS: calls };
  const git = (dir, ...args) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd: dir, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const tool = (name, body) => {
    const file = path.join(bin, `${name}.cjs`);
    writeFileSync(file, `const fs = require("node:fs");\nconst args = process.argv.slice(2);\nconst note = (line) => fs.appendFileSync(process.env.FAKE_CALLS, line + "\\n");\n${body}\n`);
    writeFileSync(path.join(bin, `${name}.cmd`), `@node "${file}" %*\r\n`);
    writeFileSync(path.join(bin, name), `#!/bin/sh\nexec node "${file}" "$@"\n`);
    chmodSync(path.join(bin, name), 0o755);
  };
  const commit = (dir, file, text, message = `chore: ${file}`) => {
    mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
    writeFileSync(path.join(dir, file), text);
    git(dir, "add", file);
    git(dir, "commit", "-q", "-m", message);
    return git(dir, "rev-parse", "HEAD");
  };
  const repo = (name) => {
    const dir = path.join(root, name);
    git(root, "init", "-q", "-b", "main", dir);
    commit(dir, "scripts/tasks/tasks.mjs", "process.exit(0);\n");
    return dir;
  };
  const run = (dir, file, args = [], extra = {}) => {
    const result = spawnSync(process.execPath, [script(file), ...args], { cwd: dir, env: { ...env, ...extra }, encoding: "utf8", timeout: 90_000 });
    return { code: result.status, output: `${result.stdout}${result.stderr}` };
  };
  try {
    return work({ root, env, git, tool, commit, repo, run, calls: () => (existsSync(calls) ? readFileSync(calls, "utf8").split("\n").filter(Boolean) : []) });
  } finally {
    rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
}
