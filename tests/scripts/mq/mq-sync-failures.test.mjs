import assert from "node:assert/strict";
import childProcess, { spawn, spawnSync } from "node:child_process";
import fs, { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import path from "node:path";
import test from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { sync } from "../../../scripts/mq/sync.mjs";
import { git, inRepos, lines, quietly, text } from "./syncRepos.mjs";

const SYNC = new URL("../../../scripts/mq/sync.mjs", import.meta.url).href;
const LONG_AGO = new Date("2001-01-01T00:00:00Z");
const WINDOWS = process.platform === "win32";
const put = (dir, file, content) => {
  mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
  writeFileSync(path.join(dir, file), content);
};
const status = (dir) => git(["status", "--porcelain", "--untracked-files=all"], dir);
const head = (dir) => git(["rev-parse", "HEAD"], dir);
const land = (dir, message) => {
  git(["add", "-A"], dir);
  git(["commit", "-q", "-m", message], dir);
  git(["push", "-q", "origin", "main"], dir);
};
const share = (from, to) => {
  git(["push", "-q", "origin", "main"], from);
  git(["pull", "-q", "--ff-only", "origin", "main"], to);
};
const add = (dir, files) => {
  for (const [file, content] of Object.entries(files)) put(dir, file, content);
  git(["add", "-A"], dir);
  git(["commit", "-q", "-m", `add ${Object.keys(files).join(" ")}`], dir);
};

async function run(dir) {
  let code;
  const said = await quietly(() => {
    code = sync(dir);
  });
  return { code, said };
}

async function patched(module, name, wrap, work) {
  const original = module[name];
  module[name] = wrap(original);
  syncBuiltinESMExports();
  try {
    return await work();
  } finally {
    module[name] = original;
    syncBuiltinESMExports();
  }
}

async function heldOpen(file, share) {
  const script = `$f = [IO.File]::Open('${file}', 'Open', 'Read', '${share}'); 'held'; [Console]::In.ReadLine() | Out-Null; $f.Close()`;
  const child = spawn("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], { stdio: ["pipe", "pipe", "inherit"] });
  const closed = new Promise((resolve) => child.once("close", resolve));
  await new Promise((resolve, reject) => {
    child.stdout.once("data", resolve);
    child.once("close", () => reject(new Error("could not hold the file open")));
  });
  return async () => {
    child.stdin.end("\n");
    await closed;
  };
}

async function unwritable(dir, file, { readable }) {
  const abs = path.join(dir, file);
  if (!WINDOWS) for (const key of ["core.trustctime", "core.filemode"]) git(["config", key, "false"], dir);
  utimesSync(abs, LONG_AGO, LONG_AGO);
  status(dir);
  if (WINDOWS) return heldOpen(abs, readable ? "Read" : "None");
  chmodSync(abs, readable ? 0o444 : 0o000);
  chmodSync(path.dirname(abs), 0o555);
  return () => {
    chmodSync(path.dirname(abs), 0o755);
    chmodSync(abs, 0o644);
  };
}

for (const diverged of [false, true]) {
  test(`with nothing in the way, main moves only after the files are written${diverged ? ", also when both sides have commits" : ""}`, () => inRepos(async ({ main, other }) => {
    add(main, { ".gitattributes": "*.seen filter=seen\n", "k.seen": "k\n" });
    share(main, other);
    if (diverged) add(main, { "local.txt": "local\n" });
    put(other, "k.seen", "k origin\n");
    land(other, "origin edits k");
    const seen = path.join(path.dirname(main), "seen.txt");
    git(["config", "filter.seen.smudge", `git rev-parse HEAD >> '${seen.replaceAll("\\", "/")}'; cat`], main);
    git(["config", "filter.seen.clean", "cat"], main);
    const before = head(main);
    assert.equal((await run(main)).code, 0);
    assert.deepEqual([...new Set(readFileSync(seen, "utf8").trim().split(/\s+/))], [before]);
    assert.notEqual(head(main), before);
    assert.equal(status(main), "");
  }));
}

test("a commit another session makes in the middle of a sync keeps its change and origin's", () => inRepos(async ({ main, other }) => {
  add(main, { "k.txt": lines(10) });
  share(main, other);
  put(other, "k.txt", lines(10, { 1: "origin" }));
  put(other, "new.txt", "new\n");
  land(other, "origin edits k");
  let committed = false;
  await patched(childProcess, "spawnSync", (original) => (command, args, ...rest) => {
    if (!committed && command === "git" && (args[0] === "merge" || (args[0] === "read-tree" && !args.includes("-n") && args.includes("-u")))) {
      committed = true;
      put(main, "k.txt", lines(10, { 8: "another session" }));
      git(["commit", "-q", "-m", "another session", "--", "k.txt"], main);
    }
    return original(command, args, ...rest);
  }, () => run(main));
  assert.ok(committed);
  assert.equal(text(main, "k.txt"), lines(10, { 1: "origin", 8: "another session" }));
  assert.equal(git(["show", "HEAD:k.txt"], main), lines(10, { 1: "origin", 8: "another session" }).trim());
  assert.equal(status(main), "");
}));

test("a sync killed together with git while files are being written is cleaned up and finished by the next one", () => inRepos(async ({ main, other }) => {
  add(main, { ".gitattributes": "*.slow filter=slow\n", "b.txt": "b\n", "c-gone.txt": "gone\n", "z.slow": "z\n" });
  share(main, other);
  for (const [file, content] of [["a-new/x.txt", "new\n"], ["b.txt", "b origin\n"], ["z.slow", "z origin\n"]]) put(other, file, content);
  rmSync(path.join(other, "c-gone.txt"));
  land(other, "origin changes many files");
  put(main, "mine.txt", "mine\n");
  const marker = path.join(path.dirname(main), "writing");
  git(["config", "filter.slow.clean", "cat"], main);
  git(["config", "filter.slow.smudge", `: > '${marker.replaceAll("\\", "/")}'; sleep 30; cat`], main);
  const before = head(main);
  const child = spawn(process.execPath, ["--input-type=module", "-e", `const { sync } = await import(${JSON.stringify(SYNC)}); sync(${JSON.stringify(main)});`], { stdio: "ignore", detached: !WINDOWS });
  const gone = new Promise((resolve) => child.once("exit", resolve));
  try {
    for (let i = 0; i < 600 && !existsSync(marker); i += 1) await sleep(50);
  } finally {
    if (WINDOWS) spawnSync("taskkill", ["/T", "/F", "/PID", String(child.pid)]);
    else process.kill(-child.pid, "SIGKILL");
    await gone;
  }
  assert.ok(existsSync(marker));
  assert.equal(text(main, "a-new/x.txt"), "new\n", "killed halfway");
  assert.equal(head(main), before);
  rmSync(path.join(main, ".git", "index.lock"), { force: true });
  git(["config", "filter.slow.smudge", "cat"], main);
  put(main, "b.txt", "edited after the kill\n");
  const blocked = await run(main);
  assert.match(blocked.said, /b\.txt: /);
  assert.equal(text(main, "b.txt"), "edited after the kill\n");
  assert.equal(existsSync(path.join(main, "a-new")), false);
  put(main, "b.txt", "b\n");
  assert.equal((await run(main)).code, 0);
  assert.equal(head(main), head(other));
  assert.equal(status(main), "?? mine.txt");
}));

for (const around of [false, true]) {
  test(`a file that can be neither written nor read leaves main where it was and is named${around ? ", also around an uncommitted file" : ""}`, () => inRepos(async ({ main, other }) => {
    add(main, { "b.txt": "b\n", "ro/x.txt": "x\n", "mine.txt": lines(10) });
    share(main, other);
    put(other, "a-new.txt", "new\n");
    put(other, "b.txt", "b origin\n");
    put(other, "ro/x.txt", "x origin\n");
    if (around) put(other, "mine.txt", lines(10, { 1: "origin" }));
    land(other, "origin edits them");
    put(main, "mine.txt", lines(10, { 8: "mine" }));
    const before = [head(main), status(main)];
    const release = await unwritable(main, "ro/x.txt", { readable: false });
    let result;
    try {
      result = await run(main);
      assert.deepEqual([head(main), status(main)], before);
    } finally {
      await release();
    }
    assert.equal(result.code, 1);
    assert.match(result.said, /did not move.*ro\/x\.txt/);
    assert.deepEqual([head(main), status(main)], before);
    assert.equal(text(main, "b.txt") + text(main, "ro/x.txt"), "b\nx\n");
    assert.equal((await run(main)).code, 0);
    assert.equal(head(main), head(other));
    assert.equal(text(main, "ro/x.txt"), "x origin\n");
    assert.equal(text(main, "mine.txt"), lines(10, { ...(around ? { 1: "origin" } : {}), 8: "mine" }));
    assert.equal(status(main), "M mine.txt");
  }));
}

const THREE = ["a.txt", "ro/b.txt", "z.txt"];

async function threeEdited({ main, other }) {
  add(main, Object.fromEntries(THREE.map((file) => [file, lines(10)])));
  share(main, other);
  for (const file of THREE) put(other, file, lines(10, { 1: "origin" }));
  land(other, "origin edits three files");
  for (const file of THREE) put(main, file, lines(10, { 8: "mine" }));
}

const MERGED = lines(10, { 1: "origin", 8: "mine" });
const recovered = (dir, said, name) => git(["cat-file", "blob", new RegExp(`${name}: git cat-file blob ([0-9a-f]{40})`).exec(said)?.[1]], dir).replace(/\r\n/g, "\n");

async function finishes(main, other) {
  const again = await run(main);
  assert.equal(again.code, 0, again.said);
  assert.equal(head(main), head(other));
  for (const file of THREE) assert.equal(text(main, file), MERGED, file);
  assert.deepEqual(status(main).split(/\s+/).filter((part) => part !== "M"), THREE);
}

test("an uncommitted file that cannot be replaced keeps its content, the others are merged, and the next sync finishes it", () => inRepos(async (repos) => {
  const { main, other } = repos;
  await threeEdited(repos);
  const release = await unwritable(main, "ro/b.txt", { readable: true });
  let result;
  try {
    result = await run(main);
  } finally {
    await release();
  }
  assert.equal(result.code, 1);
  assert.match(result.said, /already moved/);
  assert.match(result.said, /ro\/b\.txt: /);
  assert.doesNotMatch(result.said, /(a|z)\.txt: /);
  assert.deepEqual(THREE.map((file) => text(main, file)), [MERGED, lines(10, { 8: "mine" }), MERGED]);
  assert.equal(`${recovered(main, result.said, "before")}\n`, lines(10, { 8: "mine" }));
  assert.equal(`${recovered(main, result.said, "merged")}\n`, MERGED);
  await finishes(main, other);
}));

test("running out of space in the middle of a write does not cut an uncommitted file short", () => inRepos(async (repos) => {
  const { main, other } = repos;
  await threeEdited(repos);
  let failed = false;
  const result = await patched(fs, "writeFileSync", (original) => (file, content, ...rest) => {
    if (failed || !Buffer.isBuffer(content) || content.toString().replace(/\r\n/g, "\n") !== MERGED || !String(file).startsWith(main)) return original(file, content, ...rest);
    failed = true;
    original(file, content.subarray(0, 20), ...rest);
    throw Object.assign(new Error("ENOSPC: no space left on device, write"), { code: "ENOSPC" });
  }, () => run(main));
  assert.ok(failed);
  assert.equal(result.code, 1);
  assert.match(result.said, /a\.txt: .*ENOSPC/);
  assert.deepEqual(THREE.map((file) => text(main, file)), [lines(10, { 8: "mine" }), MERGED, MERGED]);
  await finishes(main, other);
}));

test("an edit saved while the merged content is being read is kept, reported, and merged by the next sync", () => inRepos(async (repos) => {
  const { main, other } = repos;
  await threeEdited(repos);
  let saved = false;
  const result = await patched(childProcess, "execFileSync", (original) => (command, args, ...rest) => {
    const out = original(command, args, ...rest);
    if (!saved && args[0] === "cat-file" && args[1] === "blob" && out.toString().replace(/\r\n/g, "\n") === MERGED) {
      saved = true;
      put(main, "a.txt", lines(10, { 5: "saved just now", 8: "mine" }));
    }
    return out;
  }, () => run(main));
  assert.ok(saved);
  assert.equal(text(main, "a.txt"), lines(10, { 5: "saved just now", 8: "mine" }));
  assert.equal(result.code, 1);
  assert.match(result.said, /a\.txt: /);
  assert.equal((await run(main)).code, 0);
  assert.equal(head(main), head(other));
  assert.equal(text(main, "a.txt"), lines(10, { 1: "origin", 5: "saved just now", 8: "mine" }));
}));

test("a sync refused before anything was written says so", () => inRepos(async ({ main, other }) => {
  add(main, { "c.txt": "c\n" });
  share(main, other);
  put(other, "f.txt", lines(10, { 1: "origin" }));
  land(other, "origin edits f");
  const blob = git(["rev-parse", "HEAD:c.txt"], main);
  childProcess.execFileSync("git", ["update-index", "--index-info"], { cwd: main, input: `0 ${"0".repeat(40)}\tc.txt\n${[1, 2, 3].map((stage) => `100644 ${blob} ${stage}\tc.txt\n`).join("")}` });
  const { code, said } = await run(main);
  assert.equal(code, 1);
  assert.match(said, /nothing was written/);
  assert.doesNotMatch(said, /put back/);
}));

test("a file renamed only in case that was put back is not reported as left behind", (t) => inRepos(async ({ main, other }) => {
  add(main, { ".gitattributes": "*.locked filter=locked\n", "Note.md": "note\n" });
  share(main, other);
  if (!existsSync(path.join(main, "note.md"))) return t.skip("this file system tells the two names apart");
  git(["mv", "Note.md", "note.md"], other);
  put(other, "z.locked", "cannot be written\n");
  land(other, "origin renames the note");
  for (const [key, value] of [["clean", "cat"], ["smudge", "no-such-command-here"], ["required", "true"]]) git(["config", `filter.locked.${key}`, value], main);
  const { said } = await run(main);
  assert.equal(status(main), "");
  assert.match(said, /were put back/);
  assert.doesNotMatch(said, /could not/);
}));
