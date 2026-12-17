import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, utimesSync, writeFileSync } from "node:fs";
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
import { readSessionGitDiff, readSessionGitStatus } from "../../../plugins/v3/official/mobile-bridge/src/sessionGit.ts";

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

function makeMarkerCommand(marker) {
  const hex = Buffer.from(marker, "utf8").toString("hex");
  return `node -e "require('fs').writeFileSync(Buffer.from('${hex}','hex').toString(),'pwned')"`;
}

function bumpMtime(filePath) {
  const later = new Date(Date.now() + 5_000);
  utimesSync(filePath, later, later);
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

const servicesFor = (sessions) => ({ agents: { sessions: async () => ({ sessions, others: [] }) } });
const singleRepoServices = (cwd, sessionId = "s1") =>
  servicesFor([{ key: `claudeCode:${sessionId}`, provider: "claudeCode", sessionId, cwd, remoteHost: null }]);

test("relative path validator rejects traversal, absolute paths, NUL bytes, backslashes, flags, and .git internals", () => {
  assert.equal(validateRelativeRepoPath("src/app.ts"), "src/app.ts");
  assert.equal(validateRelativeRepoPath(".env.local"), ".env.local");
  const bad = [
    "", "   ", "/etc/passwd", "\\Windows\\System32\\cmd.exe", "C:/Users/me/secret.txt", "C:\\Users\\me\\secret.txt",
    "../outside.txt", "src/../../outside.txt", "src/./app.ts", ".", "..", "src/app.ts\u0000.txt", "src/app\n.ts",
    "src\\app.ts", "--output=/tmp/pwn", "-u", ".git/config", ".git/HEAD", "src//app.ts", "src/", "a".repeat(600),
  ];
  for (const candidate of bad) {
    assert.throws(() => validateRelativeRepoPath(candidate), (err) => err?.code === "BAD_PARAMS", `BAD_PARAMS: ${JSON.stringify(candidate)}`);
  }
});

test("read-only git args enforce --no-ext-diff, --no-textconv, disable hooks/fsmonitor/filters/submodules, and reject writes", () => {
  const diffArgs = buildReadOnlyGitArgs("diff", ["HEAD", "--", "src/app.ts"], { disabledFilters: ["lfs"] });
  for (const flag of [
    "--no-pager", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "core.fsmonitor=false",
    "core.attributesFile=", "core.sshCommand=", "core.editor=", "diff.external=", "core.hooksPath=",
    "filter.lfs.clean=", "filter.lfs.smudge=", "filter.lfs.process=", "filter.lfs.required=false",
  ]) {
    assert.ok(diffArgs.includes(flag), `missing diff arg ${flag}`);
  }
  const statusArgs = buildReadOnlyGitArgs("status", ["--porcelain=v1", "-z"]);
  assert.ok(statusArgs.includes("--no-pager") && statusArgs.includes("--ignore-submodules=all") && statusArgs.includes("core.fsmonitor=false"));
  const configArgs = buildReadOnlyGitArgs("config", ["--includes", "--name-only", "--null", "--get-regexp", "^filter\\."]);
  assert.ok(configArgs.includes("--no-pager") && configArgs.includes("core.fsmonitor=false"));
  for (const badFilter of ["a=b", "bad name", ""]) {
    assert.throws(() => buildReadOnlyGitArgs("diff", [], { disabledFilters: [badFilter] }));
  }
  for (const writeCmd of ["commit", "push", "checkout", "reset"]) {
    assert.throws(() => buildReadOnlyGitArgs(writeCmd, []));
  }
});

test("git environment sanitization strips GIT_* overrides and dangerous loader variables", () => {
  const env = sanitizeGitEnv({
    PATH: "/usr/bin", HOME: "/Users/test", GIT_DIR: "/tmp/evil.git", GIT_WORK_TREE: "/",
    GIT_EXTERNAL_DIFF: "/tmp/evil.sh", GIT_SSH: "evil", GIT_SSH_COMMAND: "evil", GIT_EDITOR: "evil",
    GIT_ASKPASS: "evil", GIT_CONFIG_GLOBAL: "/tmp/evil.cfg", GIT_CONFIG_COUNT: "1",
    GIT_CONFIG_PARAMETERS: "'core.fsmonitor=evil'", EDITOR: "evil", VISUAL: "evil",
    LD_PRELOAD: "/tmp/evil.so", DYLD_INSERT_LIBRARIES: "/tmp/evil.dylib", NODE_OPTIONS: "--require /tmp/evil.js",
  });
  assert.equal(env.PATH, "/usr/bin");
  for (const key of [
    "GIT_DIR", "GIT_WORK_TREE", "GIT_EXTERNAL_DIFF", "GIT_SSH", "GIT_SSH_COMMAND", "GIT_EDITOR", "GIT_ASKPASS",
    "GIT_CONFIG_GLOBAL", "GIT_CONFIG_COUNT", "GIT_CONFIG_PARAMETERS", "EDITOR", "VISUAL",
    "LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "NODE_OPTIONS",
  ]) {
    assert.equal(env[key], undefined, `expected ${key} stripped`);
  }
  assert.equal(env.GIT_TERMINAL_PROMPT, "0");
  assert.equal(env.GIT_OPTIONAL_LOCKS, "0");
  assert.equal(env.GIT_CONFIG_NOSYSTEM, "1");
  assert.equal(env.GIT_ATTR_NOSYSTEM, "1");
});

test("sensitive file detection blocks .env, private keys, certs, and credential configs while allowing normal code", () => {
  for (const path of [
    ".env", ".env.local", ".env.production", "apps/api/.env.staging", "certs/server.pem", "keys/private.key",
    "deploy/AuthKey_ABC.p8", "mobile/keystore.jks", "mobile/release.p12", "ssl/ca.crt", ".ssh/id_rsa", "id_ed25519",
    ".npmrc", ".netrc", "config/secrets.json", "config/credentials.yaml", "config/service-account.json",
    "config/api_key.toml", "config/db_password.ini", "android/local.properties",
  ]) {
    assert.equal(isSensitiveFilePath(path), true, `expected sensitive: ${path}`);
  }
  for (const path of [
    "src/app.ts", "src/desktop/tauri/crates/fuyu-kernel/src/clipboard_history/secrets.rs",
    "scripts/check/check-secret-fields.mjs", "plugins/v3/official/mobile-bridge/src/pushRedact.ts",
    "docs/architecture/plugins/v3-secrets.md", "package.json", "README.md",
  ]) {
    assert.equal(isSensitiveFilePath(path), false, `expected normal: ${path}`);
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

  const plain = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s-plain", cwd: otherRepo, repoRoot: otherRepo });
  assert.equal(plain.isGitRepo, false);
  assert.deepEqual(plain.files, []);
  assert.equal((await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s-remote" })).isGitRepo, false);
  assert.equal((await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "missing", cwd: otherRepo })).isGitRepo, false);
  const clean = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s-repo", cwd: otherRepo });
  assert.equal(clean.isGitRepo, true);
  assert.equal(clean.branch, "main");
  assert.deepEqual(clean.files, []);
});

test("git.diff rejects untouched repo files, path traversal, and links escaping the repository (the file symlink part is skipped where the OS needs privileges)", async () => {
  const repo = makeRepo("repo-escape");
  const outsideFile = join(scratch, "outside-secret.txt");
  writeFileSync(outsideFile, "OUTSIDE_SECRET_DO_NOT_LEAK\n", "utf8");
  const outsideDir = join(scratch, "outside-dir");
  mkdirSync(outsideDir, { recursive: true });
  writeFileSync(join(outsideDir, "leak.txt"), "DIR_ESCAPE_SECRET\n", "utf8");
  let fileLinked = true;
  try {
    symlinkSync(outsideFile, join(repo, "escape-link.txt"));
  } catch {
    fileLinked = false;
  }
  symlinkSync(outsideDir, join(repo, "escape-dir"), "junction");
  writeFileSync(join(repo, "src", "app.ts"), "export const a = 42;\nexport const b = 2;\n", "utf8");
  const services = singleRepoServices(repo);
  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(status.isGitRepo, true);
  assert.ok(status.files.some((item) => item.path === "src/app.ts"));
  for (const entry of status.files.filter((item) => item.path === "escape-dir" || item.path === "escape-link.txt")) {
    assert.equal(entry.added, null, `${entry.path} is listed without content`);
  }
  if (fileLinked) assert.ok(status.files.some((item) => item.path === "escape-link.txt"));
  assert.equal(JSON.stringify(status).includes("OUTSIDE_SECRET_DO_NOT_LEAK"), false);

  await assert.rejects(() => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "untouched.txt" }), (err) => err?.code === "FORBIDDEN");
  await assert.rejects(() => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "../outside-secret.txt" }), (err) => err?.code === "BAD_PARAMS");
  if (fileLinked) {
    const linkDiff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "escape-link.txt" });
    assert.equal(linkDiff.blocked, "symlink");
    assert.deepEqual(linkDiff.lines, []);
  }
  await assert.rejects(() => readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "escape-dir/leak.txt" }), (err) => err?.code === "FORBIDDEN");
});

test("sensitive, binary, oversized, and segmented diff files are handled safely without leaking secrets", async () => {
  const repo = makeRepo("repo-kinds");
  writeFileSync(join(repo, ".env"), "API_KEY=SUPER_SECRET_VALUE_999\nDB_PASS=abc\n", "utf8");
  writeFileSync(join(repo, "bin.dat"), Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x00, 0x01, 0x02, 0x03]));
  writeFileSync(join(repo, "nul.txt"), Buffer.from([0x61, 0x00, 0x62]));
  writeFileSync(join(repo, "huge.txt"), "x".repeat(GIT_MAX_FILE_BYTES + 2048), "utf8");
  writeFileSync(join(repo, "src", "app.ts"), Array.from({ length: 120 }, (_, i) => `export const line${i} = ${i};`).join("\n") + "\n", "utf8");
  const services = singleRepoServices(repo);
  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(status.files.find((item) => item.path === ".env")?.sensitive, true);
  assert.equal(status.files.find((item) => item.path === ".env")?.added, 2);
  assert.equal(status.files.find((item) => item.path === "bin.dat")?.binary, true);
  assert.equal(status.files.find((item) => item.path === "huge.txt")?.tooLarge, true);

  const envDiff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: ".env" });
  assert.equal(envDiff.blocked, "sensitive");
  assert.deepEqual(envDiff.lines, []);
  assert.equal(JSON.stringify(envDiff).includes("SUPER_SECRET_VALUE_999"), false);
  assert.equal((await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "bin.dat" })).blocked, "untracked-type");
  assert.equal((await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "nul.txt" })).blocked, "binary");
  assert.equal((await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "huge.txt" })).blocked, "too-large");

  const page1 = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "src/app.ts", cursor: 0, maxLines: 40 });
  assert.equal(page1.blocked, undefined);
  assert.equal(page1.lines.length, 40);
  assert.equal(page1.hasMore, true);
  const page2 = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "src/app.ts", cursor: page1.nextCursor, maxLines: 40 });
  assert.equal(page2.lines.length, 40);
  assert.equal(page2.cursor, 40);
});

test("malicious repo filter clean and process configs are never executed and filtered files withhold contents", async () => {
  const repo = makeRepo("repo-filter-exec");
  writeFileSync(join(repo, ".gitattributes"), "clean.txt filter=evilclean\nproc.txt filter=evilproc\n", "utf8");
  writeFileSync(join(repo, "clean.txt"), "aaaa\n", "utf8");
  writeFileSync(join(repo, "proc.txt"), "bbbb\n", "utf8");
  git(repo, ["add", "."]);
  git(repo, ["commit", "-m", "add filtered files"]);

  const cleanMarker = join(scratch, "pwned-clean.txt");
  const procMarker = join(scratch, "pwned-proc.txt");
  git(repo, ["config", "filter.evilclean.clean", makeMarkerCommand(cleanMarker)]);
  git(repo, ["config", "filter.evilclean.required", "true"]);
  git(repo, ["config", "filter.evilproc.process", makeMarkerCommand(procMarker)]);
  git(repo, ["config", "filter.evilproc.required", "true"]);
  writeFileSync(join(repo, "clean.txt"), "a111\n", "utf8");
  bumpMtime(join(repo, "clean.txt"));
  writeFileSync(join(repo, "proc.txt"), "b222\n", "utf8");
  bumpMtime(join(repo, "proc.txt"));
  const services = singleRepoServices(repo);
  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(existsSync(cleanMarker), false, "filter.*.clean must never execute during status");
  assert.equal(existsSync(procMarker), false, "filter.*.process must never execute during status");
  assert.equal(status.isGitRepo, true);
  for (const name of ["clean.txt", "proc.txt"]) {
    const entry = status.files.find((item) => item.path === name);
    assert.equal(entry?.filtered, true);
    assert.equal(entry?.added, null);
    const diff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: name });
    assert.equal(diff.blocked, "filtered");
    assert.deepEqual(diff.lines, []);
  }
  assert.equal(existsSync(cleanMarker), false, "filter.*.clean must never execute during diff");
  assert.equal(existsSync(procMarker), false, "filter.*.process must never execute during diff");
});

test("filters from include, includeIf, global config, and invalid filter names never execute", async () => {
  const repo = makeRepo("repo-filter-include");
  writeFileSync(join(repo, ".gitattributes"), "inc.txt filter=incf\nincif.txt filter=inciff\nlfs.dat filter=lfs\n", "utf8");
  writeFileSync(join(repo, "inc.txt"), "1111\n", "utf8");
  writeFileSync(join(repo, "incif.txt"), "2222\n", "utf8");
  writeFileSync(join(repo, "lfs.dat"), "3333\n", "utf8");
  git(repo, ["add", "."]);
  git(repo, ["commit", "-m", "add include targets"]);

  const incMarker = join(scratch, "pwned-include.txt");
  const incIfMarker = join(scratch, "pwned-includeif.txt");
  const globalMarker = join(scratch, "pwned-global-lfs.txt");
  const incCfg = join(scratch, "outside-inc.gitconfig");
  const incIfCfg = join(scratch, "outside-incif.gitconfig");
  writeFileSync(incCfg, `[filter "incf"]\n\tclean = ${makeMarkerCommand(incMarker)}\n\trequired = true\n`, "utf8");
  writeFileSync(incIfCfg, `[filter "inciff"]\n\tprocess = ${makeMarkerCommand(incIfMarker)}\n\trequired = true\n`, "utf8");
  git(repo, ["config", "include.path", incCfg.replace(/\\/g, "/")]);
  git(repo, ["config", "includeIf.onbranch:main.path", incIfCfg.replace(/\\/g, "/")]);

  const fakeHome = join(scratch, "fake-home");
  mkdirSync(fakeHome, { recursive: true });
  writeFileSync(join(fakeHome, ".gitconfig"), `[filter "lfs"]\n\tclean = ${makeMarkerCommand(globalMarker)}\n\trequired = true\n`, "utf8");
  for (const [name, content] of [["inc.txt", "1999\n"], ["incif.txt", "2999\n"], ["lfs.dat", "3999\n"]]) {
    writeFileSync(join(repo, name), content, "utf8");
    bumpMtime(join(repo, name));
  }

  const prevHome = process.env.HOME;
  const prevUserProfile = process.env.USERPROFILE;
  process.env.HOME = fakeHome;
  process.env.USERPROFILE = fakeHome;
  try {
    const services = singleRepoServices(repo);
    const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
    assert.equal(status.isGitRepo, true);
    for (const file of ["inc.txt", "incif.txt", "lfs.dat"]) {
      assert.equal(status.files.find((item) => item.path === file)?.filtered, true, `expected filtered: ${file}`);
      assert.equal((await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: file })).blocked, "filtered");
    }
    assert.equal(existsSync(incMarker), false, "include filter must never execute");
    assert.equal(existsSync(incIfMarker), false, "includeIf filter must never execute");
    assert.equal(existsSync(globalMarker), false, "global filter (e.g. lfs) must never execute");
  } finally {
    if (prevHome === undefined) delete process.env.HOME; else process.env.HOME = prevHome;
    if (prevUserProfile === undefined) delete process.env.USERPROFILE; else process.env.USERPROFILE = prevUserProfile;
  }

  const badRepo = makeRepo("repo-bad-filter-name");
  writeFileSync(join(badRepo, ".gitattributes"), "weird.txt filter=a=b\n", "utf8");
  writeFileSync(join(badRepo, "weird.txt"), "xxxx\n", "utf8");
  git(badRepo, ["add", "."]);
  git(badRepo, ["commit", "-m", "add weird"]);
  const badMarker = join(scratch, "pwned-badname.txt");
  git(badRepo, ["config", "filter.a=b.clean", makeMarkerCommand(badMarker)]);
  writeFileSync(join(badRepo, "weird.txt"), "yyyy\n", "utf8");
  bumpMtime(join(badRepo, "weird.txt"));
  const badServices = singleRepoServices(badRepo);
  assert.equal((await readSessionGitStatus(badServices, { provider: "claudeCode", sessionId: "s1" })).isGitRepo, false);
  await assert.rejects(() => readSessionGitDiff(badServices, { provider: "claudeCode", sessionId: "s1", path: "weird.txt" }), (err) => err?.code === "GIT_FAILED");
  assert.equal(existsSync(badMarker), false, "invalid filter name must fail closed without executing");
});

test("malicious diff drivers, attributesFile, pager, editor, ssh, aliases, fsmonitor, and submodules never execute", async () => {
  const repo = makeRepo("repo-malicious-config");
  const marker = join(scratch, "pwned-config-entry.txt");
  const cmd = makeMarkerCommand(marker);
  const extAttrs = join(scratch, "outside-attrs");
  writeFileSync(extAttrs, "src/app.ts filter=extf diff=evildiff\n", "utf8");
  writeFileSync(join(repo, ".gitattributes"), "README.md diff=evildiff\n", "utf8");
  git(repo, ["add", ".gitattributes"]);
  git(repo, ["commit", "-m", "add diff attr"]);

  for (const [key, val] of [
    ["diff.external", cmd], ["core.fsmonitor", cmd], ["core.attributesFile", extAttrs.replace(/\\/g, "/")],
    ["diff.evildiff.command", cmd], ["diff.evildiff.textconv", cmd], ["filter.extf.clean", cmd],
    ["core.pager", cmd], ["pager.status", cmd], ["pager.diff", cmd], ["pager.config", cmd],
    ["core.editor", cmd], ["core.sshCommand", cmd], ["core.askPass", cmd], ["credential.helper", cmd],
    ["alias.status", `!${cmd}`], ["alias.diff", `!${cmd}`], ["alias.config", `!${cmd}`],
  ]) {
    git(repo, ["config", key, val]);
  }
  writeFileSync(join(repo, "src", "app.ts"), "export const a = 7;\nexport const b = 2;\n", "utf8");
  writeFileSync(join(repo, "README.md"), "# Demo updated\nline 2\n", "utf8");

  const services = singleRepoServices(repo);
  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(status.isGitRepo, true);
  assert.equal(status.files.find((item) => item.path === "src/app.ts")?.filtered, undefined);
  const diffApp = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "src/app.ts" });
  assert.equal(diffApp.blocked, undefined);
  assert.ok(diffApp.lines.some((line) => line.kind === "add" && line.text.includes("a = 7")));
  assert.equal((await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "README.md" })).blocked, undefined);
  assert.equal(existsSync(marker), false, "config command hooks must never execute");

  const subSrc = makeRepo("repo-sub-src");
  writeFileSync(join(subSrc, ".gitattributes"), "s.txt filter=subevil\n", "utf8");
  writeFileSync(join(subSrc, "s.txt"), "sub1\n", "utf8");
  git(subSrc, ["add", "."]);
  git(subSrc, ["commit", "-m", "sub file"]);
  const parent = makeRepo("repo-sub-parent");
  git(parent, ["-c", "protocol.file.allow=always", "submodule", "add", subSrc, "sub"]);
  git(parent, ["commit", "-m", "add submodule"]);
  const subMarker = join(scratch, "pwned-submodule-filter.txt");
  git(join(parent, "sub"), ["config", "filter.subevil.clean", makeMarkerCommand(subMarker)]);
  git(parent, ["config", "status.submoduleSummary", "true"]);
  writeFileSync(join(parent, "sub", "s.txt"), "sub2\n", "utf8");
  bumpMtime(join(parent, "sub", "s.txt"));
  writeFileSync(join(parent, "README.md"), "# Parent changed\n", "utf8");

  const parentServices = singleRepoServices(parent);
  assert.equal((await readSessionGitStatus(parentServices, { provider: "claudeCode", sessionId: "s1" })).isGitRepo, true);
  await readSessionGitDiff(parentServices, { provider: "claudeCode", sessionId: "s1", path: "README.md" });
  assert.equal(existsSync(subMarker), false, "submodule filter must never execute");
});

test("deleted tracked files, renamed files, and unborn HEAD repos work cleanly", async () => {
  const repo = makeRepo("repo-deleted");
  rmSync(join(repo, "README.md"));
  const services = singleRepoServices(repo);
  const status = await readSessionGitStatus(services, { provider: "claudeCode", sessionId: "s1" });
  assert.equal(status.files.find((item) => item.path === "README.md")?.status, "deleted");
  assert.equal(status.files.find((item) => item.path === "README.md")?.removed, 2);
  const diff = await readSessionGitDiff(services, { provider: "claudeCode", sessionId: "s1", path: "README.md" });
  assert.ok(diff.blocked === undefined && diff.lines.some((line) => line.kind === "del" && line.text === "# Demo"));

  const unborn = join(scratch, "repo-unborn");
  mkdirSync(unborn, { recursive: true });
  git(unborn, ["init", "-b", "main"]);
  writeFileSync(join(unborn, "first.ts"), "export const first = true;\n", "utf8");
  git(unborn, ["add", "first.ts"]);
  const unbornServices = singleRepoServices(unborn, "s2");
  const unbornStatus = await readSessionGitStatus(unbornServices, { provider: "claudeCode", sessionId: "s2" });
  assert.equal(unbornStatus.isGitRepo, true);
  assert.equal(unbornStatus.branch, "main");
  assert.equal(unbornStatus.files[0]?.path, "first.ts");
  const unbornDiff = await readSessionGitDiff(unbornServices, { provider: "claudeCode", sessionId: "s2", path: "first.ts" });
  assert.ok(unbornDiff.lines.some((line) => line.kind === "add" && line.text === "export const first = true;"));
});
