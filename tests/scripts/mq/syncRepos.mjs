import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

export const git = (args, cwd) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
export const lines = (n, change = {}) => Array.from({ length: n }, (_, i) => change[i] ?? `line ${i}`).join("\n") + "\n";
export const text = (dir, file) => readFileSync(path.join(dir, file), "utf8").replace(/\r\n/g, "\n");

export async function quietly(work) {
  const original = { log: console.log, error: console.error };
  const said = [];
  console.log = (...args) => said.push(args.join(" "));
  console.error = (...args) => said.push(args.join(" "));
  try {
    await work();
  } finally {
    Object.assign(console, original);
  }
  return said.join("\n");
}

export async function inRepos(work) {
  const saved = Object.keys(process.env).filter((name) => name.startsWith("GIT_")).map((name) => [name, process.env[name]]);
  for (const [name] of saved) delete process.env[name];
  const cwd = process.cwd();
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-sync-")));
  const remote = path.join(root, "remote.git");
  const main = path.join(root, "app");
  const other = path.join(root, "other");
  const commit = (dir, file, text, message) => {
    writeFileSync(path.join(dir, file), text);
    git(["add", file], dir);
    git(["commit", "-q", "-m", message], dir);
    return git(["rev-parse", "HEAD"], dir);
  };
  try {
    git(["init", "-q", "--bare", "-b", "main", remote], root);
    const identify = (dir) => ["user.email=t@t", "user.name=t"].forEach((pair) => git(["config", ...pair.split("=")], dir));
    git(["clone", "-q", remote, main], root);
    identify(main);
    commit(main, "f.txt", lines(10), "base");
    git(["push", "-q", "origin", "main"], main);
    git(["clone", "-q", remote, other], root);
    identify(other);
    process.chdir(main);
    await work({ remote, main, other, commit });
  } finally {
    process.chdir(cwd);
    for (const [name, value] of saved) process.env[name] = value;
    rmSync(root, { recursive: true, force: true });
  }
}
