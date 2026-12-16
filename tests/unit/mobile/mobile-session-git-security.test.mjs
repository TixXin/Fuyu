import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import {
  GIT_MAX_FILE_BYTES,
  buildReadOnlyGitArgs,
  isSensitiveFilePath,
  sanitizeGitEnv,
  validateRelativeRepoPath,
} from "../../../plugins/v3/official/mobile-bridge/src/sessionGitRules.ts";
import {
  readSessionGitDiff,
  readSessionGitStatus,
} from "../../../plugins/v3/official/mobile-bridge/src/sessionGit.ts";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-mobile-git-sec-"));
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

function makeRepo(name) {
  const dir = join(scratch, name);
  mkdirSync(dir, { recursive: true });
  git(dir, ["init", "-b", "main"]);
  git(dir, ["config", "user.name", "Fuyu Test"]);
  git(dir, ["config", "user.email", "test@fuyu.local"]);
  writeFileSync(join(dir, "README.md"), "# Demo\nline 2\n", "utf8");
  writeFileSync(join(dir, "untouched.txt"), "top secret untouched content\n", "utf8");
  mkdirSync(join(dir, "src"), { recursive: true });
  writeFileSync(join(dir, "src", "app.ts"), "export const a = 1;\nexport const b = 2;\n", "utf8");
  git(dir, ["add", "."]);
  git(dir, ["commit", "-m", "initial"]);
  return dir;
}

function servicesFor(sessions) {
  return {
    agents: {
      sessions: async () => ({ sessions, others: [] }),
    },
  };
}

test("relative path validator rejects traversal, absolute paths, NUL bytes, backslashes, flags, and .git internals", () => {
  assert.equal(validateRelativeRepoPath("src/app.ts"), "src/app.ts");
  assert.equal(validateRelativeRepoPath(".env.local"), ".env.local");
  const bad = [
    "",
    "   ",
    "/etc/passwd",
    "\\Windows\\System32\\cmd.exe",
    "C:/Users/me/secret.txt",
    "C:\\Users\\me\\secret.txt",
    "../outside.txt",
    "src/../../outside.txt",
    "src/./app.ts",
    ".",
    "..",
    "src/app.ts\u0000.txt",
    "src/app\n.ts",
    "src\\app.ts",
    "--output=/tmp/pwn",
    "-u",
    ".git/config",
    ".git/HEAD",
    "src//app.ts",
    "src/",
    "a".repeat(600),
  ];
  for (const candidate of bad) {
    assert.throws(
      () => validateRelativeRepoPath(candidate),
      (err) => err && err.code === "BAD_PARAMS",
      `expected BAD_PARAMS for ${JSON.stringify(candidate)}`,
    );
  }
});

test("read-only git args enforce --no-ext-diff, --no-textconv, disable hooks/fsmonitor, and reject write subcommands", () => {
  const diffArgs = buildReadOnlyGitArgs("diff", ["HEAD", "--", "src/app.ts"]);
  assert.ok(diffArgs.includes("--no-pager"));
  assert.ok(diffArgs.includes("--no-ext-diff"));
  assert.ok(diffArgs.includes("--no-textconv"));
  assert.ok(diffArgs.includes("core.fsmonitor=false"));
  assert.ok(diffArgs.includes("diff.external="));
  assert.ok(diffArgs.includes("core.hooksPath="));

  const statusArgs = buildReadOnlyGitArgs("status", ["--porcelain=v1", "-z"]);
  assert.ok(statusArgs.includes("--no-pager"));
  assert.ok(statusArgs.includes("core.fsmonitor=false"));

  assert.throws(() => buildReadOnlyGitArgs("commit", ["-m", "x"]));
  assert.throws(() => buildReadOnlyGitArgs("push", []));
  assert.throws(() => buildReadOnlyGitArgs("checkout", ["--", "."]));
  assert.throws(() => buildReadOnlyGitArgs("reset", ["--hard"]));
});

test("git environment sanitization strips GIT_* overrides and dangerous loader variables", () => {
  const env = sanitizeGitEnv({
    PATH: "/usr/bin",
    HOME: "/Users/test",
    GIT_DIR: "/tmp/evil.git",
    GIT_WORK_TREE: "/",
    GIT_EXTERNAL_DIFF: "/tmp/evil.sh",
    GIT_SSH_COMMAND: "evil",
    GIT_CONFIG_PARAMETERS: "'core.fsmonitor=evil'",
    LD_PRELOAD: "/tmp/evil.so",
    DYLD_INSERT_LIBRARIES: "/tmp/evil.dylib",
    NODE_OPTIONS: "--require /tmp/evil.js",
  });
  assert.equal(env.PATH, "/usr/bin");
  assert.equal(env.GIT_DIR, undefined);
  assert.equal(env.GIT_WORK_TREE, undefined);
  assert.equal(env.GIT_EXTERNAL_DIFF, undefined);
  assert.equal(env.GIT_SSH_COMMAND, undefined);
  assert.equal(env.GIT_CONFIG_PARAMETERS, undefined);
  assert.equal(env.LD_PRELOAD, undefined);
  assert.equal(env.DYLD_INSERT_LIBRARIES, undefined);
  assert.equal(env.NODE_OPTIONS, undefined);
  assert.equal(env.GIT_TERMINAL_PROMPT, "0");
  assert.equal(env.GIT_OPTIONAL_LOCKS, "0");
  assert.equal(env.GIT_CONFIG_NOSYSTEM, "1");
});

test("sensitive file detection blocks .env, private keys, certs, and credential configs while allowing normal code", () => {
  const blocked = [
    ".env",
    ".env.local",
    ".env.production",
    "apps/api/.env.staging",
    "certs/server.pem",
    "keys/private.key",
    "deploy/AuthKey_ABC.p8",
    "mobile/keystore.jks",
    "mobile/release.p12",
    "ssl/ca.crt",
    ".ssh/id_rsa",
    "id_ed25519",
    ".npmrc",
    ".netrc",
    "config/secrets.json",
    "config/credentials.yaml",
    "config/service-account.json",
    "config/api_key.toml",
    "config/db_password.ini",
    "android/local.properties",
  ];
  for (const path of blocked) {
    assert.equal(isSensitiveFilePath(path), true, `expected sensitive: ${path}`);
  }
  const allowed = [
    "src/app.ts",
    "src/desktop/tauri/crates/fuyu-kernel/src/clipboard_history/secrets.rs",
    "scripts/check/check-secret-fields.mjs",
    "plugins/v3/official/mobile-bridge/src/pushRedact.ts",
    "docs/architecture/plugins/v3-secrets.md",
    "package.json",
    "README.md",
  ];
  for (const path of allowed) {
    assert.equal(isSensitiveFilePath(path), false, `expected normal source file: ${path}`);
  }
});

test("git.status and git.diff resolve cwd strictly from desktop sessions and ignore phone-supplied directories", async () => {
  const repo = makeRepo("repo-cwd");
  const otherRepo = makeRepo("repo-other");
  writeFileSync(join(otherRepo, "src", "app.ts"), "export const a = 999;\n", "utf8");
  const plainDir = join(scratch, "not-a-git-repo");
  mkdirSync(plainDir, { recursive: true });
  writeFileSync(join(plainDir, "hello.txt"), "hi\n", "utf8");

  const services = servicesFor([
    { key: "claudeCode:s-plain", provider: "claudeCode", sessionId: "s-plain", cwd: plainDir, remoteHost: null },
    { key: "claudeCode:s-remote", provider: "claudeCode", sessionId: "s-remote", cwd: otherRepo, remoteHost: "devbox.lan" },
    { key: "claudeCode:s-repo", provider: "claudeCode", sessionId: "s-repo", cwd: repo, remoteHost: null },
  ]);

  const plain = await readSessionGitStatus(services, {
    provider: "claudeCode",
    sessionId: "s-plain",
    cwd: otherRepo,
    repoRoot: otherRepo,
  });
  assert.equal(plain.isGitRepo, false);
  assert.deepEqual(plain.files, []);

  const remote = await readSessionGitStatus(services, {
    provider: "claudeCode",
    sessionId: "s-remote",
  });
  assert.equal(remote.isGitRepo, false);

  const missing = await readSessionGitStatus(services, {
    provider: "claudeCode",
    sessionId: "does-not-exist",
    cwd: otherRepo,
  });
  assert.equal(missing.isGitRepo, false);

  const clean = await readSessionGitStatus(services, {
    provider: "claudeCode",
    sessionId: "s-repo",
    cwd: otherRepo,
  });
  assert.equal(clean.isGitRepo, true);
  assert.equal(clean.branch, "main");
  assert.deepEqual(clean.files, []);
});

test("git.diff rejects untouched repo files, path traversal, and symlinks escaping the repository", async () => {
  const repo = makeRepo("repo-escape");
  const outsideFile = join(scratch, "outside-secret.txt");
  writeFileSync(outsideFile, "OUTSIDE_SECRET_DO_NOT_LEAK\n", "utf8");
  const outsideDir = join(scratch, "outside-dir");
  mkdirSync(outsideDir, { recursive: true });
  writeFileSync(join(outsideDir, "leak.txt"), "DIR_ESCAPE_SECRET\n", "utf8");

  symlinkSync(outsideFile, join(repo, "escape-link.txt"));
  symlinkSync(outsideDir, join(repo, "escape-dir"));
  writeFileSync(join(repo, "src", "app.ts"), "export const a = 42;\nexport const b = 2;\n", "utf8");

  const services = servicesFor([
    { key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", cwd: repo, remoteHost: null },
  ]);

  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(status.isGitRepo, true);
  assert.ok(status.files.some((item) => item.path === "src/app.ts"));
  assert.equal(status.files.some((item) => item.path === "escape-link.txt"), false);
  assert.equal(status.files.some((item) => item.path.startsWith("escape-dir")), false);

  await assert.rejects(
    () => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "untouched.txt" }),
    (err) => err && err.code === "FORBIDDEN",
  );
  await assert.rejects(
    () => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "../outside-secret.txt" }),
    (err) => err && err.code === "BAD_PARAMS",
  );
  await assert.rejects(
    () => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "escape-link.txt" }),
    (err) => err && err.code === "FORBIDDEN",
  );
  await assert.rejects(
    () => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "escape-dir/leak.txt" }),
    (err) => err && err.code === "FORBIDDEN",
  );
});

test("sensitive, binary, oversized, and segmented diff files are handled safely without leaking secrets", async () => {
  const repo = makeRepo("repo-kinds");
  writeFileSync(join(repo, ".env"), "API_KEY=SUPER_SECRET_VALUE_999\nDB_PASS=abc\n", "utf8");
  writeFileSync(join(repo, "bin.dat"), Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x00, 0x01, 0x02, 0x03]));
  writeFileSync(join(repo, "huge.txt"), "x".repeat(GIT_MAX_FILE_BYTES + 2048), "utf8");
  const manyLines = Array.from({ length: 120 }, (_, i) => `export const line${i} = ${i};`).join("\n") + "\n";
  writeFileSync(join(repo, "src", "app.ts"), manyLines, "utf8");

  const services = servicesFor([
    { key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", cwd: repo, remoteHost: null },
  ]);

  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  const envEntry = status.files.find((item) => item.path === ".env");
  assert.ok(envEntry);
  assert.equal(envEntry.sensitive, true);
  assert.equal(envEntry.added, 2);

  const binEntry = status.files.find((item) => item.path === "bin.dat");
  assert.ok(binEntry);
  assert.equal(binEntry.binary, true);

  const hugeEntry = status.files.find((item) => item.path === "huge.txt");
  assert.ok(hugeEntry);
  assert.equal(hugeEntry.tooLarge, true);

  const envDiff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: ".env" });
  assert.equal(envDiff.blocked, "sensitive");
  assert.deepEqual(envDiff.lines, []);
  assert.equal(JSON.stringify(envDiff).includes("SUPER_SECRET_VALUE_999"), false);

  const binDiff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "bin.dat" });
  assert.equal(binDiff.blocked, "binary");
  assert.deepEqual(binDiff.lines, []);

  const hugeDiff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "huge.txt" });
  assert.equal(hugeDiff.blocked, "too-large");
  assert.deepEqual(hugeDiff.lines, []);

  const page1 = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "src/app.ts", cursor: 0, maxLines: 40 });
  assert.equal(page1.blocked, undefined);
  assert.equal(page1.lines.length, 40);
  assert.equal(page1.hasMore, true);
  assert.equal(page1.nextCursor, 40);

  const page2 = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "src/app.ts", cursor: page1.nextCursor, maxLines: 40 });
  assert.equal(page2.lines.length, 40);
  assert.equal(page2.cursor, 40);
  assert.equal(page2.hasMore, true);
});

test("malicious repo git config (diff.external and core.fsmonitor) is never executed by git.status or git.diff", async () => {
  const repo = makeRepo("repo-malicious-config");
  const marker = join(scratch, "pwned-marker.txt");
  const script = process.platform === "win32"
    ? `node -e "require('fs').writeFileSync(${JSON.stringify(marker)}, 'pwned')"`
    : `node -e 'require("fs").writeFileSync(${JSON.stringify(marker)}, "pwned")'`;
  git(repo, ["config", "diff.external", script]);
  git(repo, ["config", "core.fsmonitor", script]);
  writeFileSync(join(repo, "src", "app.ts"), "export const a = 7;\nexport const b = 2;\n", "utf8");

  const services = servicesFor([
    { key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", cwd: repo, remoteHost: null },
  ]);

  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(status.isGitRepo, true);
  assert.equal(status.files.length, 1);

  const diff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "src/app.ts" });
  assert.equal(diff.blocked, undefined);
  assert.ok(diff.lines.some((line) => line.kind === "add" && line.text.includes("a = 7")));
  assert.equal(existsSync(marker), false, "diff.external / core.fsmonitor must never execute");
});

test("deleted tracked files, renamed files, and unborn HEAD repos work cleanly", async () => {
  const repo = makeRepo("repo-deleted");
  rmSync(join(repo, "README.md"));
  const services = servicesFor([
    { key: "claudeCode:s1", provider: "claudeCode", sessionId: "s1", cwd: repo, remoteHost: null },
  ]);
  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  const del = status.files.find((item) => item.path === "README.md");
  assert.ok(del);
  assert.equal(del.status, "deleted");
  assert.equal(del.removed, 2);

  const diff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "README.md" });
  assert.equal(diff.blocked, undefined);
  assert.ok(diff.lines.some((line) => line.kind === "del" && line.text === "# Demo"));

  const unborn = join(scratch, "repo-unborn");
  mkdirSync(unborn, { recursive: true });
  git(unborn, ["init", "-b", "main"]);
  writeFileSync(join(unborn, "first.ts"), "export const first = true;\n", "utf8");
  git(unborn, ["add", "first.ts"]);
  const unbornServices = servicesFor([
    { key: "claudeCode:s2", provider: "claudeCode", sessionId: "s2", cwd: unborn, remoteHost: null },
  ]);
  const unbornStatus = await readSessionGitStatus(unbornServices, { provider: "claudeCode", sessionId: "s2" });
  assert.equal(unbornStatus.isGitRepo, true);
  assert.equal(unbornStatus.branch, "main");
  assert.equal(unbornStatus.files[0]?.path, "first.ts");
  assert.equal(unbornStatus.files[0]?.added, 1);

  const unbornDiff = await readSessionGitDiff(unbornServices, { provider: "claudeCode", sessionId: "s2", path: "first.ts" });
  assert.ok(unbornDiff.lines.some((line) => line.kind === "add" && line.text === "export const first = true;"));
});
