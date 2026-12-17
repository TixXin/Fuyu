import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { linkSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import * as rules from "../../../plugins/v3/official/mobile-bridge/src/sessionGitRules.ts";
import * as exec from "../../../plugins/v3/official/mobile-bridge/src/sessionGitExec.ts";
import * as queue from "../../../plugins/v3/official/mobile-bridge/src/sessionGitQueue.ts";
import * as parse from "../../../plugins/v3/official/mobile-bridge/src/sessionGitParse.ts";
import * as textTypes from "../../../plugins/v3/official/mobile-bridge/src/sessionGitTextTypes.ts";
import { readRepoFile } from "../../../plugins/v3/official/mobile-bridge/src/sessionGitFs.ts";
import { readSessionGitDiff, readSessionGitStatus } from "../../../plugins/v3/official/mobile-bridge/src/sessionGit.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-git-limits-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function git(cwd, args) {
  return execFileSync("git", args, {
    cwd,
    encoding: "utf8",
    env: { ...process.env, GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t.local", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t.local" },
  });
}

function makeRepo(name, files = {}) {
  const dir = join(scratch, name);
  mkdirSync(dir, { recursive: true });
  git(dir, ["init", "-b", "main"]);
  writeFileSync(join(dir, "README.md"), "# Demo\n", "utf8");
  for (const [rel, content] of Object.entries(files)) writeFileSync(join(dir, rel), content, "utf8");
  git(dir, ["add", "."]);
  git(dir, ["commit", "-m", "initial"]);
  return dir;
}

const ref = { provider: "claudeCode", sessionId: "s1" };
const servicesFor = (cwd) => ({ agents: { sessions: async () => ({ sessions: [{ provider: "claudeCode", sessionId: "s1", cwd, remoteHost: null }], others: [] }) } });

test("untracked files only show content for common text and source types", async () => {
  const repo = makeRepo("untracked-types", { "tracked.xyz": "old\n" });
  writeFileSync(join(repo, "tracked.xyz"), "new tracked content\n", "utf8");
  writeFileSync(join(repo, "notes.xyz"), "UNKNOWN_TYPE_BODY\n", "utf8");
  writeFileSync(join(repo, "app.ts"), "export const ok = 1;\n", "utf8");
  writeFileSync(join(repo, "Makefile"), "all:\n", "utf8");
  const services = servicesFor(repo);
  const odd = await readSessionGitDiff(services, { ...ref, path: "notes.xyz" });
  assert.equal(odd.blocked, "untracked-type");
  assert.deepEqual(odd.lines, []);
  assert.equal(JSON.stringify(odd).includes("UNKNOWN_TYPE_BODY"), false);
  assert.ok(JSON.stringify(await readSessionGitDiff(services, { ...ref, path: "app.ts" })).includes("export const ok"));
  assert.ok(JSON.stringify(await readSessionGitDiff(services, { ...ref, path: "Makefile" })).includes("all:"));
  assert.ok(JSON.stringify(await readSessionGitDiff(services, { ...ref, path: "tracked.xyz" })).includes("new tracked content"));
  const status = await readSessionGitStatus(services, ref);
  const entry = status.files.find((item) => item.path === "notes.xyz");
  assert.ok(entry);
  assert.equal(entry.added, null);
  assert.equal(status.files.find((item) => item.path === "app.ts")?.added, 1);
});

test("the untracked text whitelist covers mainstream source and plain text but not credentials or unknown types", () => {
  for (const path of ["a.ts", "src/b.tsx", "c.py", "d.rs", "e.go", "f.java", "g.md", "h.txt", "i.json", "j.yaml", "k.yml", "l.toml", "m.css", "n.html", "o.sql", "p.sh", "Makefile", "docs/Dockerfile", "README", "LICENSE", ".gitignore", "X.PY"]) {
    assert.equal(textTypes.isUntrackedTextPath(path), true, path);
  }
  for (const path of ["a.xyz", "b.bin", "c.pem", "d.sqlite", "e.log", "f.plist", "g", "h.conf", "dump.dat", "archive.zip", "id_rsa"]) {
    assert.equal(textTypes.isUntrackedTextPath(path), false, path);
  }
});

test("explicit credential files are sensitive: env scripts, shell history, cloud CLI configs and secrets stems", () => {
  for (const path of [
    ".envrc", "app/.envrc", ".zsh_history", ".bash_history", "home/.python_history", ".config/gh/hosts.yml",
    ".config/rclone/rclone.conf", ".config/gcloud/credentials.db", ".config/gcloud/legacy/x.json", ".dev.vars", ".s3cfg", ".boto",
    "kubeconfig", "creds.json", "credentials", "login.keychain-db", "logins.json", ".azure/accessTokens.json",
  ]) {
    assert.equal(rules.isSensitiveFilePath(path), true, path);
  }
  for (const path of ["src/secrets-manager.ts", "src/clipboard_history/secrets.rs", "docs/history.md", "src/gh/hosts.ts", "config/application-prod.yml", "src/config/gcloud.ts", "README.md"]) {
    assert.equal(rules.isSensitiveFilePath(path), false, path);
  }
});

test("a sensitive file renamed to an innocent name is still withheld", async () => {
  const repo = makeRepo("renamed-env", { ".env": "TOKEN_VALUE=RENAMED_SECRET\n" });
  git(repo, ["mv", ".env", "settings.txt"]);
  const services = servicesFor(repo);
  const status = await readSessionGitStatus(services, ref);
  const entry = status.files.find((item) => item.path === "settings.txt");
  assert.equal(entry?.oldPath, ".env");
  assert.equal(entry?.sensitive, true);
  const diff = await readSessionGitDiff(services, { ...ref, path: "settings.txt" });
  assert.equal(diff.blocked, "sensitive");
  assert.equal(JSON.stringify(diff).includes("RENAMED_SECRET"), false);
});

test("regular files with more than one hard link are never read", async (t) => {
  const repo = makeRepo("hardlinks", { "tracked.txt": "committed\n" });
  const outside = join(scratch, "outside-hard.txt");
  writeFileSync(outside, "OUTSIDE_HARDLINK_SECRET\n", "utf8");
  try {
    linkSync(outside, join(repo, "untracked-hard.txt"));
    rmSync(join(repo, "tracked.txt"));
    linkSync(outside, join(repo, "tracked.txt"));
  } catch {
    t.skip("hard links cannot be created on this machine");
    return;
  }
  const services = servicesFor(repo);
  for (const path of ["untracked-hard.txt", "tracked.txt"]) {
    const diff = await readSessionGitDiff(services, { ...ref, path });
    assert.equal(diff.blocked, "symlink", path);
    assert.deepEqual(diff.lines, []);
    assert.equal(JSON.stringify(diff).includes("OUTSIDE_HARDLINK_SECRET"), false);
  }
  assert.equal(readRepoFile(repo, "untracked-hard.txt", 1024), null);
  const status = await readSessionGitStatus(services, ref);
  assert.equal(status.files.find((item) => item.path === "untracked-hard.txt")?.added, null);
});

test("a truncated status listing drops its last incomplete entry, including half-read renames, and reports truncated", async () => {
  const repo = makeRepo("truncated", { ".env": "SECRET=1\n" });
  writeFileSync(join(repo, "README.md"), "# Demo\nmore\n", "utf8");
  const runner = (cwd, sub, args, options) => {
    if (sub !== "status") return exec.defaultGitRunner(cwd, sub, args, options);
    const stdout = "## main\u0000 M README.md\u0000R  settings.txt\u0000.en";
    return Promise.resolve({ ok: true, code: null, stdout, stderr: "", truncated: true, timedOut: false, missing: false });
  };
  const status = await readSessionGitStatus(servicesFor(repo), ref, runner);
  assert.deepEqual(status.files.map((item) => item.path), ["README.md"]);
  assert.equal(status.truncated, true);
  const parsed = parse.parsePorcelainZ("## main\u0000 M a.txt\u0000?? b.tx", { truncated: true });
  assert.deepEqual(parsed.entries.map((item) => item.path), ["a.txt"]);
  assert.deepEqual(parse.parsePorcelainZ("## main\u0000 M a.txt\u0000?? b.txt\u0000").entries.map((item) => item.path), ["a.txt", "b.txt"]);
});

test("at most two git requests run at once, a bounded queue waits, and the rest get a clear busy error", async () => {
  const gate = queue.createGitGate(2, 3);
  const release = [];
  let running = 0;
  let peak = 0;
  const task = () => new Promise((resolve) => {
    running += 1;
    peak = Math.max(peak, running);
    release.push(() => {
      running -= 1;
      resolve("done");
    });
  });
  const calls = Array.from({ length: 8 }, () => gate(task).then((value) => value, (error) => error.code));
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(running, 2);
  assert.equal((await Promise.race([calls[5], new Promise((resolve) => setImmediate(() => resolve("pending")))])), "BUSY");
  while (release.length) {
    release.shift()();
    await new Promise((resolve) => setImmediate(resolve));
  }
  const results = await Promise.all(calls);
  assert.equal(peak, 2);
  assert.equal(results.filter((value) => value === "done").length, 5);
  assert.equal(results.filter((value) => value === "BUSY").length, 3);
});

test("git.status and git.diff share the global request limit", async () => {
  let started = 0;
  let open;
  const hold = new Promise((resolve) => {
    open = resolve;
  });
  const services = { agents: { sessions: async () => { started += 1; await hold; return { sessions: [] }; } } };
  const total = rules.GIT_MAX_CONCURRENT + rules.GIT_MAX_QUEUED + 3;
  const calls = Array.from({ length: total }, (_, index) =>
    (index % 2 ? readSessionGitStatus(services, ref) : readSessionGitDiff(services, { ...ref, path: "a.txt" })).then(() => "ok", (error) => error.code),
  );
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(started, rules.GIT_MAX_CONCURRENT);
  open();
  const results = await Promise.all(calls);
  assert.equal(results.filter((value) => value === "BUSY").length, 3);
  assert.equal(results.filter((value) => value === "ok").length, total - 3);
});

const nodeArgs = (source) => ["-e", source];
const quickLimits = { maxBytes: 1024, timeoutMs: 300, killGraceMs: 200 };

test("a git process that ignores SIGTERM is killed and the request still settles as timed out", async () => {
  const started = Date.now();
  const outcome = await exec.runGitProcess(process.execPath, nodeArgs("process.on('SIGTERM',()=>{});setTimeout(()=>{},8000)"), process.env, quickLimits);
  assert.equal(outcome.timedOut, true);
  assert.equal(outcome.ok, false);
  assert.ok(Date.now() - started < 4000, `settled after ${Date.now() - started}ms`);
});

test("a grandchild holding the output pipe cannot keep the request hanging past the timeout", async () => {
  const source = "require('child_process').spawn(process.execPath,['-e','setTimeout(()=>{},6000)'],{stdio:'inherit'})";
  const started = Date.now();
  const outcome = await exec.runGitProcess(process.execPath, nodeArgs(source), process.env, quickLimits);
  assert.equal(outcome.timedOut, true);
  assert.equal(outcome.ok, false);
  assert.ok(Date.now() - started < 3500, `settled after ${Date.now() - started}ms`);
});

test("output beyond the cap is cut while reading and the process is stopped", async () => {
  const outcome = await exec.runGitProcess(process.execPath, nodeArgs("setInterval(()=>process.stdout.write('x'.repeat(4096)),1)"), process.env, { maxBytes: 8192, timeoutMs: 5000, killGraceMs: 200 });
  assert.equal(outcome.truncated, true);
  assert.equal(outcome.ok, true);
  assert.ok(outcome.stdout.length <= 8192);
});
