import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { localDate, runContributorsUpdate } from "../../../scripts/build/contributors.mjs";
import { ALERT_FILE, readGuardState, recordFailure } from "../../../scripts/build/contributorsGuard.mjs";
import { COMMIT_SUBJECT, DATA_REL_DIR, runGitPatiently } from "../../../scripts/build/contributorsDiff.mjs";

for (const key of Object.keys(process.env)) if (key.startsWith("GIT_")) delete process.env[key];

const git = (cwd, ...args) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();

function makeRepo(t) {
  const base = realpathSync(mkdtempSync(path.join(tmpdir(), "fuyu-contrib-guard-")));
  t.after(() => rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const root = path.join(base, "repo");
  const hooks = path.join(base, "hooks");
  mkdirSync(hooks, { recursive: true });
  execFileSync("git", ["init", "-q", "-b", "main", root]);
  for (const [key, value] of [["user.email", "t@t"], ["user.name", "t"], ["commit.gpgsign", "false"], ["core.autocrlf", "false"], ["core.hooksPath", hooks]]) git(root, "config", key, value);
  const notesPath = path.join(root, "scripts", "build", "contributors-notes.json");
  mkdirSync(path.dirname(notesPath), { recursive: true });
  writeFileSync(notesPath, JSON.stringify({ codeNotes: { TixXin: { tier: "maintainer" } }, reporterNotes: {}, milestones: [], bots: [], community: { "zh-CN": "感谢", en: "Thanks" } }));
  const dataDir = path.join(root, DATA_REL_DIR);
  mkdirSync(path.join(dataDir, "avatars"), { recursive: true });
  writeFileSync(path.join(dataDir, "contributors.json"), `${JSON.stringify({ version: 1, generatedAt: "2026-12-20", stats: { stars: 600 }, codeContributors: [], reporters: [], groupMembers: [] }, null, 2)}\n`);
  git(root, "add", "-A");
  git(root, "commit", "-qm", "chore: initial");
  return { root, hooks, notesPath, dataDir, stateDir: path.join(base, "dispatch") };
}

function rejectCommits(repo, reject) {
  const hook = path.join(repo.hooks, "pre-commit");
  if (reject) writeFileSync(hook, "#!/bin/sh\necho rejected by hook >&2\nexit 1\n", { mode: 0o755 });
  else rmSync(hook, { force: true });
}

function run(repo, stars, alerts, errors = []) {
  return runContributorsUpdate({ commit: true }, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    stateDir: repo.stateDir,
    raiseAlert: (dir, alert) => {
      alerts.push(alert);
      writeFileSync(path.join(dir, ALERT_FILE), JSON.stringify(alert));
    },
    today: () => "2026-12-22",
    log: () => {},
    warn: () => {},
    error: (line) => errors.push(line),
    fetchPlugins: async () => [],
    fetchGitHub: () => ({ stats: { stars }, codeRaw: [{ login: "TixXin", commits: 1, issues: 0, firstDate: "2026-11-03" }], reporters: [] }),
    fetchGroup: (members) => ({ members, refreshed: false }),
    downloadAvatars: async (logins) => new Map(logins.map((login) => [login, null])),
  });
}

test("a failed daily commit is picked up the next day, alerts once it keeps failing, and clears after a success", { skip: process.platform === "win32" && "pre-commit hook needs sh" }, async (t) => {
  const repo = makeRepo(t);
  const alerts = [];
  rejectCommits(repo, true);

  const first = await run(repo, 610, alerts);
  assert.equal(first.ok, false);
  assert.match(first.reason, /rejected by hook/);
  assert.equal(readGuardState(repo.stateDir).failures, 1);
  assert.ok(readGuardState(repo.stateDir).pending.some((item) => item.file === `${DATA_REL_DIR}/contributors.json`));
  assert.equal(alerts.length, 0, "one failure does not alert");

  const errors = [];
  const second = await run(repo, 611, alerts, errors);
  assert.doesNotMatch(errors.join("\n"), /refusing/, "the leftovers of its own failed run do not block the next run");
  assert.equal(second.ok, false);
  assert.equal(alerts.length, 1, "the second failure in a row raises an alert");
  assert.match(alerts[0].summary, /连续失败 2 次/);

  const contributors = path.join(repo.dataDir, "contributors.json");
  const written = readFileSync(contributors, "utf8");
  writeFileSync(contributors, written.replace("611", "999"));
  const tampered = [];
  const refused = await run(repo, 612, alerts, tampered);
  assert.equal(refused.ok, false);
  assert.match(tampered.join("\n"), /refusing/, "a leftover someone edited afterwards is not taken as its own");
  writeFileSync(contributors, written);

  rejectCommits(repo, false);
  const third = await run(repo, 613, alerts);
  assert.equal(third.ok, true);
  assert.equal(third.committed, true);
  assert.equal(git(repo.root, "log", "-1", "--format=%s"), COMMIT_SUBJECT);
  assert.match(git(repo.root, "show", "HEAD:" + `${DATA_REL_DIR}/contributors.json`), /"stars": 613/);
  assert.deepEqual(readGuardState(repo.stateDir), { failures: 0, pending: [], lastError: null });
  assert.equal(existsSync(path.join(repo.stateDir, ALERT_FILE)), false, "a success removes the alert file");
});

test("git commands that hit a held index.lock wait and retry before giving up", () => {
  const replies = [
    { status: 128, stdout: "", stderr: "fatal: Unable to create '/repo/.git/index.lock': File exists." },
    { status: 128, stdout: "", stderr: "fatal: Unable to create '/repo/.git/index.lock': File exists." },
    { status: 0, stdout: "ok", stderr: "" },
  ];
  const waits = [];
  const result = runGitPatiently(["commit"], "/repo", { spawn: () => replies.shift(), sleep: (ms) => waits.push(ms), waitMs: 10 });
  assert.equal(result.ok, true);
  assert.deepEqual(waits, [10, 10]);

  const other = runGitPatiently(["commit"], "/repo", { spawn: () => ({ status: 1, stdout: "", stderr: "hook failed" }), sleep: () => assert.fail("only index.lock is retried") });
  assert.equal(other.ok, false);
});

test("recordFailure keeps counting until the alert threshold and the dataset date is the local day", (t) => {
  const dir = realpathSync(mkdtempSync(path.join(tmpdir(), "fuyu-contrib-state-")));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const raised = [];
  assert.deepEqual(recordFailure(dir, "boom", { raise: (_, alert) => raised.push(alert) }), { failures: 1, alerted: false });
  assert.deepEqual(recordFailure(dir, "boom", { raise: (_, alert) => raised.push(alert) }), { failures: 2, alerted: true });
  assert.equal(raised[0].reason, "boom");
  assert.equal(localDate(new Date(2026, 11, 22, 4, 30)), "2026-12-22");
});
