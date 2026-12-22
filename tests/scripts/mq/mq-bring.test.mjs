import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { bring } from "../../../scripts/mq/bring.mjs";

const LOCK = "src/desktop/tauri/Cargo.lock";
const git = (args, cwd) => execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
const read = (dir, file) => readFileSync(path.join(dir, file), "utf8").replace(/\r\n/g, "\n");

function inClones(work) {
  const saved = Object.keys(process.env).filter((name) => name.startsWith("GIT_")).map((name) => [name, process.env[name]]);
  for (const [name] of saved) delete process.env[name];
  const original = { log: console.log, error: console.error };
  const said = [];
  console.log = (...args) => said.push(args.join(" "));
  console.error = (...args) => said.push(args.join(" "));
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-bring-")));
  const main = path.join(root, "app");
  const clone = path.join(root, "clone");
  const identify = (dir) => ["user.email=t@t", "user.name=t", "core.autocrlf=false"].forEach((pair) => git(["config", ...pair.split("=")], dir));
  const commit = (dir, file, text, message) => {
    mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
    writeFileSync(path.join(dir, file), text);
    git(["add", file], dir);
    git(["commit", "-q", "-m", message], dir);
    return git(["rev-parse", "HEAD"], dir);
  };
  try {
    git(["init", "-q", "-b", "main", main], root);
    identify(main);
    commit(main, "a.txt", "one\n", "base");
    commit(main, LOCK, "lock 1\n", "lock");
    git(["clone", "-q", "-c", "core.autocrlf=false", main, clone], root);
    identify(clone);
    const run = (...args) => bring(args, { cwd: clone, wait: { tries: 0, ms: 0 } });
    work({ main, clone, commit, run, said });
  } finally {
    Object.assign(console, original);
    for (const [name, value] of saved) process.env[name] = value;
    rmSync(root, { recursive: true, force: true });
  }
}

test("bring moves the clone's commits to the main workspace unchanged and leaves other people's edits alone", () => inClones(({ main, clone, commit, run }) => {
  commit(clone, "b.txt", "new\n", "add b");
  const head = commit(clone, "a.txt", "two\n", "change a");
  writeFileSync(path.join(main, "draft.txt"), "someone's draft\n");
  assert.equal(run("--dry-run"), 0);
  assert.equal(read(main, "a.txt"), "one\n");
  assert.equal(run(), 0);
  assert.equal(git(["rev-parse", "HEAD"], main), head);
  assert.equal(read(main, "a.txt"), "two\n");
  assert.equal(read(main, "draft.txt"), "someone's draft\n");
  assert.equal(existsSync(path.join(main, ".git", "fuyu-bring.lock")), false);
  assert.equal(run(), 0);
}));

test("bring changes nothing when a file it touches has uncommitted edits or main moved on", () => inClones(({ main, clone, commit, run, said }) => {
  commit(clone, "a.txt", "two\n", "change a");
  const before = git(["rev-parse", "HEAD"], main);
  writeFileSync(path.join(main, "a.txt"), "someone else's work\n");
  assert.equal(run(), 4);
  assert.match(said.join("\n"), /a\.txt/);
  assert.equal(read(main, "a.txt"), "someone else's work\n");
  assert.equal(git(["rev-parse", "HEAD"], main), before);
  git(["add", "a.txt"], main);
  assert.equal(run(), 4, "a staged edit blocks it too");
  git(["reset", "-q", "--hard"], main);
  const moved = commit(main, "c.txt", "c\n", "another session");
  assert.equal(run(), 3);
  assert.equal(git(["rev-parse", "HEAD"], main), moved);
}));

test("an uncommitted Cargo.lock, which a running dev build rewrites by itself, does not block bring", () => inClones(({ main, clone, commit, run }) => {
  commit(clone, LOCK, "lock 2\n", "bump a crate");
  writeFileSync(path.join(main, LOCK), "lock written by the dev build\n");
  assert.equal(run(), 0);
  assert.equal(read(main, LOCK), "lock 2\n");
}));

test("bring refuses a dirty clone, the main workspace itself, and a running bring", () => inClones(({ main, clone, commit, run }) => {
  assert.equal(bring([], { cwd: main }), 2);
  commit(clone, "a.txt", "two\n", "change a");
  writeFileSync(path.join(clone, "left.txt"), "not committed\n");
  assert.equal(run(), 1);
  rmSync(path.join(clone, "left.txt"));
  const lock = path.join(main, ".git", "fuyu-bring.lock");
  mkdirSync(lock);
  writeFileSync(path.join(lock, "who"), `/other ${process.pid}`);
  assert.equal(run(), 75);
  assert.equal(read(main, "a.txt"), "one\n");
}));

test("when main moved on, the command bring suggests keeps the ids of commits that a merge brought in", () => inClones(({ main, clone, commit, run, said }) => {
  git(["checkout", "-q", "-b", "other-machine"], clone);
  const theirs = commit(clone, "b.txt", "theirs\n", "from the other machine");
  git(["checkout", "-q", "main"], clone);
  commit(clone, "a.txt", "two\n", "change a");
  git(["merge", "-q", "--no-edit", "other-machine"], clone);
  commit(main, "c.txt", "c\n", "another session");
  assert.equal(run(), 3);
  const [suggested] = /git pull --[\w-]+ origin main/.exec(said.join("\n"));
  git([...suggested.split(" ").slice(1), "-q", "--no-edit"], clone);
  assert.equal(run(), 0);
  assert.ok(git(["rev-list", "main"], main).split("\n").includes(theirs));
}));
