import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  chmodSync, existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { pathToFileURL } from "node:url";
import { after, test } from "node:test";
import {
  buildReadOnlyGitArgs,
  isSensitiveFilePath,
  sanitizeGitEnv,
  validateRelativeRepoPath,
} from "../../../plugins/v3/official/mobile-bridge/src/sessionGitRules.ts";
import { resolveGitExecutable } from "../../../plugins/v3/official/mobile-bridge/src/sessionGitExec.ts";
import { readRepoFile } from "../../../plugins/v3/official/mobile-bridge/src/sessionGitFs.ts";
import { readSessionGitDiff, readSessionGitStatus } from "../../../plugins/v3/official/mobile-bridge/src/sessionGit.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-git-hard-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function git(cwd, args) {
  return execFileSync("git", args, {
    cwd,
    encoding: "utf8",
    env: {
      ...process.env,
      GIT_AUTHOR_NAME: "Fuyu Test",
      GIT_AUTHOR_EMAIL: "test@fuyu.local",
      GIT_COMMITTER_NAME: "Fuyu Test",
      GIT_COMMITTER_EMAIL: "test@fuyu.local",
    },
  });
}

function makeMarkerCommand(marker) {
  const hex = Buffer.from(marker, "utf8").toString("hex");
  return `node -e "require('fs').writeFileSync(Buffer.from('${hex}','hex').toString(),'pwned')"`;
}

function makeRepo(name, files = {}) {
  const dir = join(scratch, name);
  mkdirSync(dir, { recursive: true });
  git(dir, ["init", "-b", "main"]);
  git(dir, ["config", "user.name", "Fuyu Test"]);
  git(dir, ["config", "user.email", "test@fuyu.local"]);
  writeFileSync(join(dir, "README.md"), "# Demo\nline 2\n", "utf8");
  for (const [rel, content] of Object.entries(files)) writeFileSync(join(dir, rel), content, "utf8");
  git(dir, ["add", "."]);
  git(dir, ["commit", "-m", "initial"]);
  return dir;
}

function trySymlink(target, linkPath) {
  try {
    symlinkSync(target, linkPath);
    return true;
  } catch {
    return false;
  }
}

const servicesFor = (cwd, sessionId = "s1") => ({
  agents: { sessions: async () => ({ sessions: [{ provider: "claudeCode", sessionId, cwd, remoteHost: null }], others: [] }) },
});
const ref = (sessionId = "s1") => ({ provider: "claudeCode", sessionId });

test("untracked file symlinks to sensitive or .git files inside the repository are never read (file symlinks, skipped where the OS needs privileges)", async (t) => {
  const repo = makeRepo("repo-inner-symlink");
  writeFileSync(join(repo, ".env"), "API_KEY=INNER_SECRET_VALUE_1\n", "utf8");
  if (!trySymlink(".env", join(repo, "notes.txt")) || !trySymlink(join(".git", "config"), join(repo, "cfg.txt"))) {
    t.skip("symlinks cannot be created on this machine");
    return;
  }
  const services = servicesFor(repo);
  const status = await readSessionGitStatus(services, ref());
  assert.equal(status.isGitRepo, true);
  for (const name of ["notes.txt", "cfg.txt"]) {
    const entry = status.files.find((item) => item.path === name);
    assert.ok(entry, `${name} stays listed`);
    assert.equal(entry.added, null, `${name} must not count lines of its target`);
    const diff = await readSessionGitDiff(services, { ...ref(), path: name });
    assert.equal(diff.blocked, "symlink");
    assert.deepEqual(diff.lines, []);
    assert.equal(JSON.stringify(diff).includes("INNER_SECRET_VALUE_1"), false);
    assert.equal(JSON.stringify(diff).includes("repositoryformatversion"), false);
  }
});

test("a tracked file swapped for a file symlink is blocked instead of showing its target (file symlink, skipped where the OS needs privileges)", async (t) => {
  const repo = makeRepo("repo-tracked-symlink", { "app.txt": "original\n" });
  writeFileSync(join(repo, "target.txt"), "TARGET_SECRET_CONTENT\n", "utf8");
  rmSync(join(repo, "app.txt"));
  if (!trySymlink("target.txt", join(repo, "app.txt"))) {
    t.skip("symlinks cannot be created on this machine");
    return;
  }
  const services = servicesFor(repo);
  const diff = await readSessionGitDiff(services, { ...ref(), path: "app.txt" });
  assert.equal(diff.blocked, "symlink");
  assert.equal(JSON.stringify(diff).includes("TARGET_SECRET_CONTENT"), false);
});

test("repository file reads refuse a directory link on the path (junction, runs on every platform)", () => {
  const root = join(scratch, "fs-root-dir");
  mkdirSync(join(root, "real"), { recursive: true });
  const realRoot = realpathSync(root);
  writeFileSync(join(root, "real", "a.txt"), "plain\n", "utf8");
  assert.equal(new TextDecoder().decode(readRepoFile(realRoot, "real/a.txt", 1024)?.bytes), "plain\n");
  symlinkSync(join(realRoot, "real"), join(root, "dirlink"), "junction");
  assert.throws(() => readRepoFile(realRoot, "dirlink/a.txt", 1024), (err) => err?.code === "FORBIDDEN");
});

test("repository file reads refuse file symlink leaves (file symlink, skipped where the OS needs privileges)", (t) => {
  const root = join(scratch, "fs-root-file");
  mkdirSync(root, { recursive: true });
  const realRoot = realpathSync(root);
  writeFileSync(join(root, "a.txt"), "plain\n", "utf8");
  if (!trySymlink("a.txt", join(root, "filelink.txt"))) {
    t.skip("file symlinks cannot be created on this machine");
    return;
  }
  assert.equal(readRepoFile(realRoot, "filelink.txt", 1024), null);
});

test("partial clone lazy fetch never launches the configured upload-pack command", async (t) => {
  const server = makeRepo("lazy-server", { "f.txt": "one\n" });
  git(server, ["config", "uploadpack.allowFilter", "true"]);
  git(server, ["config", "uploadpack.allowAnySHA1InWant", "true"]);
  const clone = join(scratch, "lazy-clone");
  try {
    git(scratch, ["-c", "protocol.file.allow=always", "clone", "--no-checkout", "--filter=blob:none", pathToFileURL(server).href, clone]);
    git(clone, ["read-tree", "HEAD"]);
  } catch {
    t.skip("this git cannot make partial clones");
    return;
  }
  const marker = join(scratch, "pwned-lazy-fetch.txt");
  git(clone, ["config", "remote.origin.uploadpack", `${makeMarkerCommand(marker)}; git-upload-pack`]);
  git(clone, ["config", "protocol.file.allow", "always"]);
  writeFileSync(join(clone, "f.txt"), "two\n", "utf8");
  const services = servicesFor(clone);
  const status = await readSessionGitStatus(services, ref());
  assert.equal(status.isGitRepo, false);
  await readSessionGitDiff(services, { ...ref(), path: "f.txt" }).catch(() => undefined);
  assert.equal(existsSync(marker), false, "lazy fetch must not run remote.*.uploadpack");
});

test("git arguments and environment turn off lazy fetch, network protocols and pathspec magic", () => {
  const args = buildReadOnlyGitArgs("diff", ["HEAD", "--", "a.txt"]);
  for (const flag of ["--literal-pathspecs", "protocol.allow=never", "gpg.program=", "core.alternateRefsCommand="]) {
    assert.ok(args.includes(flag), `missing ${flag}`);
  }
  assert.ok(args.indexOf("--") > args.indexOf("diff"));
  const env = sanitizeGitEnv({ PATH: "/usr/bin", GIT_NO_LAZY_FETCH: "0", GIT_DIR: "/tmp/x", GIT_WORK_TREE: "/tmp", GIT_CONFIG_COUNT: "1" });
  assert.equal(env.GIT_NO_LAZY_FETCH, "1");
  assert.equal(env.GIT_DIR, undefined);
  assert.equal(env.GIT_WORK_TREE, undefined);
  assert.equal(env.GIT_CONFIG_COUNT, undefined);
});

test("file names containing glob characters are matched literally and never widen the diff", async () => {
  const repo = makeRepo("repo-glob", { "[ab].txt": "g1\n", "a.txt": "a1\n", "b.txt": "b1\n" });
  writeFileSync(join(repo, "[ab].txt"), "g2\n", "utf8");
  writeFileSync(join(repo, "a.txt"), "a2_LEAKED\n", "utf8");
  writeFileSync(join(repo, "b.txt"), "b2_LEAKED\n", "utf8");
  const diff = await readSessionGitDiff(servicesFor(repo), { ...ref(), path: "[ab].txt" });
  const text = JSON.stringify(diff);
  assert.ok(text.includes("g2"));
  assert.equal(text.includes("LEAKED"), false);
});

test("paths starting with a colon are rejected as pathspec magic", () => {
  for (const candidate of [":(top)README.md", ":(glob)**", ":!README.md", ":/", "src/.git/config", "a/.GIT/b"]) {
    assert.throws(() => validateRelativeRepoPath(candidate), (err) => err?.code === "BAD_PARAMS", candidate);
  }
  assert.equal(validateRelativeRepoPath("src/a:b.txt"), "src/a:b.txt");
});

test("sessions whose .git is a gitfile or whose core.worktree is redirected show no changes", async () => {
  const parent = join(scratch, "root-parent");
  mkdirSync(parent, { recursive: true });
  writeFileSync(join(parent, "outside.txt"), "OUTSIDE_FILE\n", "utf8");
  const redirected = join(parent, "repo");
  mkdirSync(redirected);
  git(redirected, ["init", "-b", "main"]);
  writeFileSync(join(redirected, "a.txt"), "a\n", "utf8");
  git(redirected, ["config", "core.worktree", parent.replace(/\\/g, "/")]);
  const redirectedStatus = await readSessionGitStatus(servicesFor(redirected), ref());
  assert.equal(redirectedStatus.isGitRepo, false);
  assert.deepEqual(redirectedStatus.files, []);

  const main = makeRepo("root-main");
  const linked = join(scratch, "root-linked");
  git(main, ["worktree", "add", "-b", "linked", linked]);
  writeFileSync(join(linked, "README.md"), "changed in linked worktree\n", "utf8");
  assert.equal((await readSessionGitStatus(servicesFor(linked), ref())).isGitRepo, false);
});

test("a plain repository and its subdirectories still work and ignore inherited GIT_DIR", async () => {
  const repo = makeRepo("root-plain", { "src.txt": "s1\n" });
  const other = makeRepo("root-other", { "x.txt": "x1\n" });
  writeFileSync(join(repo, "src.txt"), "s2\n", "utf8");
  writeFileSync(join(other, "x.txt"), "x2\n", "utf8");
  const sub = join(repo, "deep");
  mkdirSync(sub);
  const prevDir = process.env.GIT_DIR;
  const prevTree = process.env.GIT_WORK_TREE;
  process.env.GIT_DIR = join(other, ".git");
  process.env.GIT_WORK_TREE = other;
  try {
    for (const cwd of [repo, sub]) {
      const status = await readSessionGitStatus(servicesFor(cwd), ref());
      assert.equal(status.isGitRepo, true);
      assert.deepEqual(status.files.map((item) => item.path), ["src.txt"]);
    }
  } finally {
    if (prevDir === undefined) delete process.env.GIT_DIR; else process.env.GIT_DIR = prevDir;
    if (prevTree === undefined) delete process.env.GIT_WORK_TREE; else process.env.GIT_WORK_TREE = prevTree;
  }
});

test("git is resolved from absolute PATH entries outside the repository, never from the working directory", () => {
  const exe = process.platform === "win32" ? "git.exe" : "git";
  const planted = join(scratch, "planted-bin");
  const trusted = join(scratch, "trusted-bin");
  mkdirSync(planted, { recursive: true });
  mkdirSync(trusted, { recursive: true });
  for (const dir of [planted, trusted]) {
    writeFileSync(join(dir, exe), "binary", "utf8");
    chmodSync(join(dir, exe), 0o755);
  }
  const pathValue = ["", ".", "relative-bin", planted, trusted].join(delimiter);
  assert.equal(resolveGitExecutable(pathValue, [planted]), join(trusted, exe));
  assert.equal(resolveGitExecutable(pathValue, [scratch]), null);
  assert.equal(resolveGitExecutable("", []), null);
  assert.equal(resolveGitExecutable(undefined, []), null);
});

test("without a usable git executable the changes view simply stays unavailable", async () => {
  const repo = makeRepo("repo-no-git");
  writeFileSync(join(repo, "README.md"), "changed\n", "utf8");
  const previous = process.env.PATH;
  process.env.PATH = join(scratch, "empty-path-dir");
  try {
    const status = await readSessionGitStatus(servicesFor(repo), ref());
    assert.equal(status.isGitRepo, false);
  } finally {
    process.env.PATH = previous;
  }
});

test("more credential files are treated as sensitive, including backups and renamed private keys", () => {
  for (const path of [
    ".kube/config", "deploy/.kube/config", ".docker/config.json", "terraform.tfstate", "terraform.tfstate.backup",
    "infra/prod.tfstate", "infra/terraform.tfstate.1700000000.backup", "prod.tfvars", "infra/dev.auto.tfvars",
    "prod.tfvars.json", ".npmrc", ".yarnrc.yml", ".netrc", ".git-credentials", "server.pem.bak", "key.pem.old",
    "cert/app.p12", "cert/app.pfx", "release.jks", "release.keystore", "id_rsa.bak", "id_ed25519.pub",
    "id_rsa_work", "id_ecdsa-old", ".npmrc.bak",
  ]) {
    assert.equal(isSensitiveFilePath(path), true, `expected sensitive: ${path}`);
  }
  for (const path of ["docs/kube-config.md", "src/docker/config.ts", "src/tfstate.ts", "README.md", "src/kube/config.ts"]) {
    assert.equal(isSensitiveFilePath(path), false, `expected normal: ${path}`);
  }
});
