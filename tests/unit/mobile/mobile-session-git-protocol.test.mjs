import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, existsSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, parse } from "node:path";
import { pathToFileURL } from "node:url";
import { after, test } from "node:test";
import * as rules from "../../../plugins/v3/official/mobile-bridge/src/sessionGitRules.ts";
import * as exec from "../../../plugins/v3/official/mobile-bridge/src/sessionGitExec.ts";
import * as repoMod from "../../../plugins/v3/official/mobile-bridge/src/sessionGitRepo.ts";
import { readSessionGitStatus } from "../../../plugins/v3/official/mobile-bridge/src/sessionGit.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-git-proto-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function git(cwd, args) {
  return execFileSync("git", args, {
    cwd,
    encoding: "utf8",
    env: { ...process.env, GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t.local", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t.local" },
  });
}

function makeRepo(name, files = { "f.txt": "one\n" }) {
  const dir = join(scratch, name);
  mkdirSync(dir, { recursive: true });
  git(dir, ["init", "-b", "main"]);
  for (const [rel, content] of Object.entries(files)) writeFileSync(join(dir, rel), content, "utf8");
  git(dir, ["add", "."]);
  git(dir, ["commit", "-m", "initial"]);
  return dir;
}

const fwd = (value) => value.replace(/\\/g, "/");
const ref = { provider: "claudeCode", sessionId: "s1" };
const servicesFor = (cwd) => ({ agents: { sessions: async () => ({ sessions: [{ provider: "claudeCode", sessionId: "s1", cwd, remoteHost: null }], others: [] }) } });

function versionRunner(text, counter) {
  return (cwd, sub, args, options) => {
    if (sub === "version") {
      counter.calls += 1;
      return Promise.resolve({ ok: true, code: 0, stdout: text, stderr: "", truncated: false, timedOut: false, missing: false });
    }
    return exec.defaultGitRunner(cwd, sub, args, options);
  };
}

function partialClone(name, configure) {
  const server = makeRepo(`${name}-server`);
  git(server, ["config", "uploadpack.allowFilter", "true"]);
  git(server, ["config", "uploadpack.allowAnySHA1InWant", "true"]);
  const clone = join(scratch, `${name}-clone`);
  git(scratch, ["-c", "protocol.file.allow=always", "clone", "--no-checkout", "--filter=blob:none", pathToFileURL(server).href, clone]);
  git(clone, ["read-tree", "HEAD"]);
  const marker = join(scratch, `${name}-marker.txt`);
  const script = join(scratch, `${name}-mark.cjs`);
  writeFileSync(script, `require("fs").writeFileSync(${JSON.stringify(marker)}, "pwned");\n`, "utf8");
  configure(clone, fwd(script));
  writeFileSync(join(clone, "f.txt"), "two\n", "utf8");
  return { clone, marker };
}

function runDiff(clone, mutateEnv) {
  const env = rules.sanitizeGitEnv(process.env);
  mutateEnv(env);
  const args = ["-C", clone, ...rules.buildReadOnlyGitArgs("diff", ["HEAD", "--numstat", "-z", "--", "f.txt"])];
  try {
    execFileSync("git", args, { cwd: tmpdir(), env, stdio: "ignore" });
  } catch {
    return;
  }
}

const transports = [
  ["file transport with remote.origin.uploadpack", (clone, script) => {
    git(clone, ["config", "remote.origin.uploadpack", `node ${script}; git-upload-pack`]);
    git(clone, ["config", "protocol.file.allow", "always"]);
  }],
  ["ext transport url", (clone, script) => {
    git(clone, ["config", "remote.origin.url", `ext::node ${script}`]);
    git(clone, ["config", "protocol.ext.allow", "always"]);
  }],
];

for (const [label, configure] of transports) {
  test(`an older git that ignores GIT_NO_LAZY_FETCH still never runs the ${label}`, (t) => {
    let control;
    let guarded;
    try {
      control = partialClone(`ctl-${label.split(" ")[0]}`, configure);
      guarded = partialClone(`grd-${label.split(" ")[0]}`, configure);
    } catch {
      t.skip("this git cannot make partial clones");
      return;
    }
    runDiff(control.clone, (env) => {
      delete env.GIT_NO_LAZY_FETCH;
      delete env.GIT_ALLOW_PROTOCOL;
    });
    if (!existsSync(control.marker)) {
      t.skip("lazy fetch does not run the configured command on this platform");
      return;
    }
    runDiff(guarded.clone, (env) => {
      delete env.GIT_NO_LAZY_FETCH;
    });
    assert.equal(existsSync(guarded.marker), false, `${label} ran with GIT_NO_LAZY_FETCH removed`);
  });
}

test("git environment denies every transport protocol outright", () => {
  assert.equal(rules.sanitizeGitEnv({ PATH: "/usr/bin", GIT_ALLOW_PROTOCOL: "file:ext" }).GIT_ALLOW_PROTOCOL, "none");
});

test("git older than 2.44 makes the changes view unavailable and the version is read only once per runner", async () => {
  const repo = makeRepo("version-gate");
  writeFileSync(join(repo, "f.txt"), "two\n", "utf8");
  const old = { calls: 0 };
  const oldRunner = versionRunner("git version 2.43.0\n", old);
  assert.equal((await readSessionGitStatus(servicesFor(repo), ref, oldRunner)).isGitRepo, false);
  assert.equal((await readSessionGitStatus(servicesFor(repo), ref, oldRunner)).isGitRepo, false);
  const fresh = { calls: 0 };
  const freshRunner = versionRunner("git version 2.44.0 (Apple Git-154)\n", fresh);
  for (let i = 0; i < 2; i += 1) {
    const status = await readSessionGitStatus(servicesFor(repo), ref, freshRunner);
    assert.equal(status.isGitRepo, true);
    assert.equal(status.files.length, 1);
  }
  assert.equal(fresh.calls, 1);
  assert.ok(old.calls >= 1);
  const garbage = versionRunner("not git at all\n", { calls: 0 });
  assert.equal((await readSessionGitStatus(servicesFor(repo), ref, garbage)).isGitRepo, false);
});

test("repositories that are partial clones are never inspected", async () => {
  for (const [name, key, value] of [
    ["pc-ext", "extensions.partialclone", "origin"],
    ["pc-promisor", "remote.origin.promisor", "true"],
    ["pc-filter", "remote.origin.partialclonefilter", "blob:none"],
  ]) {
    const repo = makeRepo(name);
    writeFileSync(join(repo, "f.txt"), "two\n", "utf8");
    assert.equal((await readSessionGitStatus(servicesFor(repo), ref)).isGitRepo, true, `${name} control`);
    git(repo, ["config", key, value]);
    assert.equal((await readSessionGitStatus(servicesFor(repo), ref)).isGitRepo, false, name);
  }
});

test("a repository rooted at the home folder or at one of its ancestors is refused", async () => {
  const repo = makeRepo("home-root");
  mkdirSync(join(repo, "sub", "deeper"), { recursive: true });
  writeFileSync(join(repo, "f.txt"), "two\n", "utf8");
  const saved = { HOME: process.env.HOME, USERPROFILE: process.env.USERPROFILE };
  const setHome = (dir) => {
    process.env.HOME = dir;
    process.env.USERPROFILE = dir;
  };
  try {
    setHome(repo);
    assert.equal((await readSessionGitStatus(servicesFor(repo), ref)).isGitRepo, false, "home equals root");
    setHome(join(repo, "sub", "deeper"));
    assert.equal((await readSessionGitStatus(servicesFor(repo), ref)).isGitRepo, false, "home below root");
    setHome(scratch);
    assert.equal((await readSessionGitStatus(servicesFor(repo), ref)).isGitRepo, true, "unrelated home");
  } finally {
    for (const [key, value] of Object.entries(saved)) {
      if (value === undefined) delete process.env[key];
      else process.env[key] = value;
    }
  }
});

test("filesystem roots and the home folder's ancestors count as too broad for a repository root", () => {
  const root = parse(scratch).root;
  assert.equal(repoMod.isRepoRootTooBroad(root, scratch), true);
  assert.equal(repoMod.isRepoRootTooBroad(scratch, scratch), true);
  assert.equal(repoMod.isRepoRootTooBroad(scratch, join(scratch, "a", "b")), true);
  assert.equal(repoMod.isRepoRootTooBroad(join(scratch, "proj"), scratch), false);
});
