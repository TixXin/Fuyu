import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { aggregateGitHubData, runContributorsUpdate } from "../../../scripts/build/contributors.mjs";
import { fetchGroupMembers } from "../../../scripts/build/contributorsFetch.mjs";
import {
  COMMIT_SUBJECT,
  computeContributorsDiff,
  DATA_REL_DIR,
  formatCommitBody,
  formatDiffSummary,
  parseContributorsArgs,
} from "../../../scripts/build/contributorsDiff.mjs";
import {
  installSchedule,
  LAUNCHD_LABEL,
  launchdPlist,
  parseScheduleArgs,
  plistPath,
  runScheduleCli,
  scheduleStatus,
  uninstallSchedule,
  WINDOWS_TASK,
  windowsTaskArgs,
} from "../../../scripts/build/contributorsSchedule.mjs";

for (const key of Object.keys(process.env)) if (key.startsWith("GIT_")) delete process.env[key];

function gitIn(cwd, ...args) {
  return execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();
}

function makeTempRepo(t, initialDataset) {
  const base = realpathSync(mkdtempSync(path.join(tmpdir(), "fuyu-contrib-")));
  t.after(() => rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const root = path.join(base, "repo");
  const noHooks = path.join(base, "no-hooks");
  mkdirSync(root, { recursive: true });
  mkdirSync(noHooks, { recursive: true });
  execFileSync("git", ["init", "-q", "-b", "main", root]);
  gitIn(root, "config", "user.email", "t@t");
  gitIn(root, "config", "user.name", "t");
  gitIn(root, "config", "commit.gpgsign", "false");
  gitIn(root, "config", "core.autocrlf", "false");
  gitIn(root, "config", "core.hooksPath", noHooks);

  const notesPath = path.join(root, "scripts", "build", "contributors-notes.json");
  mkdirSync(path.dirname(notesPath), { recursive: true });
  writeFileSync(notesPath, JSON.stringify({
    codeNotes: {
      flyl1u: { tier: "origin", types: ["code", "design"] },
      TixXin: { tier: "maintainer", types: ["code"] },
    },
    reporterNotes: {},
    milestones: [],
    bots: [],
    community: { "zh-CN": "感谢", en: "Thanks" },
  }, null, 2));

  const dataDir = path.join(root, DATA_REL_DIR);
  const avatarsDir = path.join(dataDir, "avatars");
  mkdirSync(avatarsDir, { recursive: true });
  writeFileSync(path.join(dataDir, "contributors.json"), `${JSON.stringify(initialDataset, null, 2)}\n`);
  writeFileSync(path.join(avatarsDir, "gh-TixXin.png"), Buffer.from("old-png"));
  writeFileSync(path.join(avatarsDir, "gh-removed.png"), Buffer.from("stale-png"));
  writeFileSync(path.join(root, "README.md"), "# Fuyu\n");
  gitIn(root, "add", "-A");
  gitIn(root, "commit", "-qm", "chore: initial");
  return { root, notesPath, dataDir, avatarsDir };
}

function baseDataset() {
  return {
    version: 1,
    generatedAt: "2026-12-20",
    stats: { stars: 600, forks: 10, officialPlugins: 28, totalCommits: 100, totalIssues: 3 },
    codeContributors: [
      { id: "TixXin", login: "TixXin", tier: "maintainer", commits: 100, issues: 0, firstDate: "2026-11-03", avatar: "gh-TixXin.png", types: ["code"] },
    ],
    reporters: [
      { id: "alice", login: "alice", issues: 3, firstDate: "2026-12-01", avatar: "gh-alice.png", types: ["feedback"] },
    ],
    groupMembers: [
      { id: "g-1", name: "群友甲", feedback: 4, firstDate: "2026-12-02", avatar: null },
    ],
    milestones: [],
    bots: [],
    community: { "zh-CN": "感谢", en: "Thanks" },
  };
}

test("aggregateGitHubData excludes maintainer, bots and pull requests from totalIssues", () => {
  const result = aggregateGitHubData({
    repoInfo: { stargazers_count: 610, forks_count: 14 },
    officialPlugins: 28,
    rawContributors: [
      { login: "TixXin", contributions: 9000 },
      { login: "ShengLin1001", contributions: 200 },
      { login: "dependabot[bot]", type: "Bot", contributions: 5 },
    ],
    rawIssues: [
      { user: { login: "TixXin" }, created_at: "2026-11-10T00:00:00Z" },
      { user: { login: "tixxin" }, created_at: "2026-11-11T00:00:00Z" },
      { user: { login: "ShengLin1001" }, created_at: "2026-11-12T00:00:00Z" },
      { user: { login: "ShengLin1001" }, created_at: "2026-11-15T00:00:00Z" },
      { user: { login: "reporterA" }, created_at: "2026-12-01T00:00:00Z" },
      { user: { login: "reporterA" }, pull_request: {}, created_at: "2026-12-02T00:00:00Z" },
      { user: { login: "github-actions[bot]", type: "Bot" }, created_at: "2026-12-03T00:00:00Z" },
    ],
    firstCommitDate: () => "2026-11-03",
  });

  assert.equal(result.stats.totalIssues, 3);
  assert.equal(result.stats.totalCommits, 9200);
  assert.equal(result.codeRaw.find((item) => item.login === "TixXin")?.issues, 0);
  assert.equal(result.codeRaw.find((item) => item.login === "ShengLin1001")?.issues, 2);
  assert.deepEqual(result.reporters, [{ login: "reporterA", issues: 1, firstDate: "2026-12-01" }]);
});

test("parseContributorsArgs and diff summary handle flags, additions, removals and stat deltas", () => {
  assert.deepEqual(parseContributorsArgs([]), { dryRun: false, commit: false, help: false });
  assert.deepEqual(parseContributorsArgs(["--dry-run", "--commit"]), { dryRun: true, commit: true, help: false });
  assert.match(parseContributorsArgs(["--unknown"]).error, /Unknown argument/);

  const prev = baseDataset();
  const next = {
    ...prev,
    generatedAt: "2026-12-21",
    stats: { ...prev.stats, stars: 605, totalIssues: 4 },
    reporters: [
      { id: "bob", login: "bob", issues: 4, firstDate: "2026-12-10", avatar: "gh-bob.png", types: ["feedback"] },
    ],
    groupMembers: [
      ...prev.groupMembers,
      { id: "g-2", name: "群友乙", feedback: 2, firstDate: "2026-12-18", avatar: null },
    ],
  };
  const diff = computeContributorsDiff(prev, next);
  assert.equal(diff.dataChanged, true);
  assert.deepEqual(diff.added.reporters, ["bob"]);
  assert.deepEqual(diff.removed.reporters, ["alice"]);
  assert.deepEqual(diff.added.groupMembers, ["群友乙"]);

  const lines = formatDiffSummary(diff, { dryRun: true }).join("\n");
  assert.match(lines, /\+ issue reporters \(1\): bob/);
  assert.match(lines, /- issue reporters \(1\): alice/);
  assert.match(lines, /\+ group members \(1\): 群友乙/);
  assert.match(lines, /GitHub stars: 600 -> 605 \(\+5\)/);
  assert.match(lines, /Group feedback: 4 -> 6 \(\+2\)/);

  const body = formatCommitBody(diff);
  assert.match(body, /Added contributors:/);
  assert.match(body, /- Issue reporters: bob/);
  assert.match(body, /- Group members: 群友乙/);

  const same = computeContributorsDiff(prev, { ...prev, generatedAt: "2026-12-29" });
  assert.equal(same.dataChanged, false);
});

test("runContributorsUpdate --dry-run prints changes without modifying files", async (t) => {
  const initial = baseDataset();
  const repo = makeTempRepo(t, initial);
  const beforeJson = readFileSync(path.join(repo.dataDir, "contributors.json"), "utf8");
  const logs = [];

  const res = await runContributorsUpdate({ dryRun: true }, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    today: () => "2026-12-21",
    log: (line) => logs.push(line),
    fetchGitHub: () => ({
      stats: { stars: 608, forks: 10, officialPlugins: 28, totalCommits: 105, totalIssues: 5 },
      codeRaw: [{ login: "TixXin", commits: 105, issues: 0, firstDate: "2026-11-03" }],
      reporters: [
        { login: "alice", issues: 3, firstDate: "2026-12-01" },
        { login: "charlie", issues: 2, firstDate: "2026-12-21" },
      ],
    }),
    fetchGroup: (prevMembers) => ({ members: prevMembers, refreshed: false }),
    downloadAvatars: async (logins) => new Map(logins.map((login) => [login, `gh-${login}.png`])),
  });

  assert.equal(res.ok, true);
  assert.equal(res.committed, false);
  assert.equal(readFileSync(path.join(repo.dataDir, "contributors.json"), "utf8"), beforeJson);
  assert.ok(existsSync(path.join(repo.avatarsDir, "gh-removed.png")));
  assert.match(logs.join("\n"), /\+ issue reporters \(1\): charlie/);
  assert.match(logs.join("\n"), /GitHub stars: 600 -> 608 \(\+8\)/);
});

test("runContributorsUpdate drops people listed in notes.excluded from every group", async (t) => {
  const initial = baseDataset();
  const repo = makeTempRepo(t, initial);
  const notes = JSON.parse(readFileSync(repo.notesPath, "utf8"));
  writeFileSync(repo.notesPath, JSON.stringify({ ...notes, excluded: ["charlie", "g-1"] }, null, 2));
  const requested = [];

  const res = await runContributorsUpdate({}, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    today: () => "2026-12-21",
    log: () => {},
    fetchGitHub: () => ({
      stats: { stars: 608, forks: 10, officialPlugins: 28, totalCommits: 105, totalIssues: 5 },
      codeRaw: [{ login: "TixXin", commits: 105, issues: 0, firstDate: "2026-11-03" }],
      reporters: [
        { login: "alice", issues: 3, firstDate: "2026-12-01" },
        { login: "charlie", issues: 2, firstDate: "2026-12-21" },
      ],
    }),
    fetchGroup: (prevMembers) => ({ members: prevMembers, refreshed: false }),
    downloadAvatars: async (logins) => {
      requested.push(...logins);
      return new Map(logins.map((login) => [login, `gh-${login}.png`]));
    },
  });

  assert.equal(res.ok, true);
  const written = JSON.parse(readFileSync(path.join(repo.dataDir, "contributors.json"), "utf8"));
  assert.deepEqual(written.reporters.map((item) => item.login), ["alice"]);
  assert.deepEqual(written.groupMembers, []);
  assert.equal(requested.includes("charlie"), false);
});

test("runContributorsUpdate --commit commits only data/ changes with added names, skips when unchanged, and aborts when dirty or GitHub fails", async (t) => {
  const initial = baseDataset();
  const repo = makeTempRepo(t, initial);
  writeFileSync(path.join(repo.root, "README.md"), "# Unrelated local edit\n");

  const failLogs = [];
  const ghFailed = await runContributorsUpdate({ commit: true }, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    today: () => "2026-12-21",
    log: () => {},
    error: (line) => failLogs.push(line),
    fetchGitHub: () => { throw new Error("gh api rate limited"); },
  });
  assert.equal(ghFailed.ok, false);
  assert.equal(ghFailed.exitCode, 1);
  assert.match(failLogs.join("\n"), /rate limited/);

  const commitRes = await runContributorsUpdate({ commit: true }, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    today: () => "2026-12-21",
    log: () => {},
    fetchGitHub: () => ({
      stats: { stars: 605, forks: 10, officialPlugins: 28, totalCommits: 102, totalIssues: 4 },
      codeRaw: [{ login: "TixXin", commits: 102, issues: 0, firstDate: "2026-11-03" }],
      reporters: [
        { login: "alice", issues: 3, firstDate: "2026-12-01" },
        { login: "newcomer", issues: 1, firstDate: "2026-12-21" },
      ],
    }),
    fetchGroup: (prevMembers) => ({ members: prevMembers, refreshed: false }),
    downloadAvatars: async (logins, { avatarsDir }) => {
      writeFileSync(path.join(avatarsDir, "gh-newcomer.png"), Buffer.from("new-png"));
      return new Map(logins.map((login) => [login, `gh-${login}.png`]));
    },
  });

  assert.equal(commitRes.ok, true);
  assert.equal(commitRes.committed, true);
  const subject = gitIn(repo.root, "log", "-1", "--format=%s");
  const body = gitIn(repo.root, "log", "-1", "--format=%b");
  const committedFiles = gitIn(repo.root, "show", "--name-only", "--format=", "HEAD").split("\n").filter(Boolean);
  assert.equal(subject, COMMIT_SUBJECT);
  assert.match(body, /Added contributors:/);
  assert.match(body, /newcomer/);
  assert.ok(committedFiles.every((file) => file.startsWith(`${DATA_REL_DIR}/`)));
  assert.ok(committedFiles.some((file) => file.endsWith("gh-newcomer.png")));
  assert.ok(committedFiles.some((file) => file.endsWith("gh-removed.png")));
  assert.match(gitIn(repo.root, "status", "--porcelain", "--", "README.md"), /M README\.md/);

  const headBeforeNoop = gitIn(repo.root, "rev-parse", "HEAD");
  const noopRes = await runContributorsUpdate({ commit: true }, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    today: () => "2026-12-22",
    log: () => {},
    fetchGitHub: () => ({
      stats: { stars: 605, forks: 10, officialPlugins: 28, totalCommits: 102, totalIssues: 4 },
      codeRaw: [{ login: "TixXin", commits: 102, issues: 0, firstDate: "2026-11-03" }],
      reporters: [
        { login: "alice", issues: 3, firstDate: "2026-12-01" },
        { login: "newcomer", issues: 1, firstDate: "2026-12-21" },
      ],
    }),
    fetchGroup: (prevMembers) => ({ members: prevMembers, refreshed: false }),
    downloadAvatars: async (logins) => new Map(logins.map((login) => [login, `gh-${login}.png`])),
  });
  assert.equal(noopRes.ok, true);
  assert.equal(noopRes.committed, false);
  assert.equal(gitIn(repo.root, "rev-parse", "HEAD"), headBeforeNoop);

  writeFileSync(path.join(repo.dataDir, "contributors.json"), "{\"dirty\":true}\n");
  const dirtyErrors = [];
  const dirtyRes = await runContributorsUpdate({ commit: true }, {
    root: repo.root,
    notesPath: repo.notesPath,
    dataDir: repo.dataDir,
    log: () => {},
    error: (line) => dirtyErrors.push(line),
    fetchGitHub: () => { throw new Error("should not fetch when dirty"); },
  });
  assert.equal(dirtyRes.ok, false);
  assert.equal(dirtyRes.exitCode, 1);
  assert.match(dirtyErrors.join("\n"), /uncommitted changes/);
  assert.equal(readFileSync(path.join(repo.dataDir, "contributors.json"), "utf8"), "{\"dirty\":true}\n");
});

test("contributors schedule generates launchd plist and schtasks args for daily 04:30 updates", () => {
  const plist = launchdPlist({
    node: "/opt/homebrew/bin/node",
    root: "/work/Fuyu",
    dir: "/Users/u/.fuyu-dispatch",
    pathEnv: "/opt/homebrew/bin:/usr/bin:/bin",
    home: "/Users/u",
  });
  assert.match(plist, new RegExp(`<string>${LAUNCHD_LABEL}</string>`));
  assert.match(
    plist,
    /<string>\/opt\/homebrew\/bin\/node<\/string>\s*<string>\/work\/Fuyu\/scripts\/build\/contributors\.mjs<\/string>\s*<string>--commit<\/string>/,
  );
  assert.match(plist, /<key>WorkingDirectory<\/key>\s*<string>\/work\/Fuyu<\/string>/);
  assert.match(plist, /<key>StartCalendarInterval<\/key>\s*<dict>\s*<key>Hour<\/key>\s*<integer>4<\/integer>\s*<key>Minute<\/key>\s*<integer>30<\/integer>\s*<\/dict>/);
  assert.match(plist, /<key>StandardOutPath<\/key>\s*<string>\/Users\/u\/\.fuyu-dispatch\/contributors\.out\.log<\/string>/);
  assert.match(plist, /<key>StandardErrorPath<\/key>\s*<string>\/Users\/u\/\.fuyu-dispatch\/contributors\.out\.log<\/string>/);

  const args = windowsTaskArgs({ node: "C:\\node\\node.exe", root: "C:\\Fuyu", dir: "C:\\Users\\u\\.fuyu-dispatch" });
  assert.deepEqual(args.slice(0, 7), ["/Create", "/TN", WINDOWS_TASK, "/SC", "DAILY", "/ST", "04:30"]);
  assert.equal(args[7], "/TR");
  assert.match(args[8], /cd \/d "C:\\Fuyu" && "C:\\node\\node\.exe" scripts\\build\\contributors\.mjs --commit/);
  assert.match(args[8], /contributors\.out\.log/);
  assert.equal(args[9], "/F");

  assert.deepEqual(parseScheduleArgs(["--status"]), { action: "status" });
  assert.deepEqual(parseScheduleArgs(["--install"]), { action: "install" });
  assert.deepEqual(parseScheduleArgs(["--uninstall"]), { action: "uninstall" });
  assert.match(parseScheduleArgs(["--install", "--status"]).error, /只能写一个/);
  assert.match(parseScheduleArgs(["--bogus"]).error, /不认识参数/);
});

test("installSchedule, uninstallSchedule and scheduleStatus work on macOS and Windows mocks", (t) => {
  const base = mkdtempSync(path.join(tmpdir(), "fuyu-contrib-sched-"));
  t.after(() => rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const home = path.join(base, "home");
  const dir = path.join(base, "dispatch");
  const calls = [];
  const mockSpawn = (cmd, args) => {
    calls.push([cmd, args]);
    return { status: 0, stdout: "", stderr: "" };
  };

  const macInstall = installSchedule({
    root: "/work/Fuyu",
    dir,
    platform: "darwin",
    env: { PATH: "/usr/bin:/bin" },
    node: "/opt/node",
    home,
    uid: 501,
    spawn: mockSpawn,
  });
  assert.equal(macInstall.ok, true);
  assert.equal(macInstall.where, plistPath(home));
  assert.ok(existsSync(plistPath(home)));
  assert.match(readFileSync(plistPath(home), "utf8"), /<integer>30<\/integer>/);
  assert.deepEqual(calls.map(([cmd, args]) => `${cmd} ${args[0]}`), ["launchctl bootout", "launchctl bootstrap"]);

  const macStatus = scheduleStatus({ dir, platform: "darwin", home, uid: 501, spawn: mockSpawn });
  assert.equal(macStatus.installed, true);
  assert.equal(macStatus.loaded, true);

  const macUninstall = uninstallSchedule({ platform: "darwin", home, uid: 501, spawn: mockSpawn });
  assert.equal(macUninstall.ok, true);
  assert.equal(existsSync(plistPath(home)), false);

  const winCalls = [];
  const winSpawn = (cmd, args) => {
    winCalls.push([cmd, args]);
    return { status: 0, stdout: "", stderr: "" };
  };
  const winInstall = installSchedule({
    root: "C:\\Fuyu",
    dir,
    platform: "win32",
    node: "C:\\node\\node.exe",
    spawn: winSpawn,
  });
  assert.equal(winInstall.ok, true);
  assert.equal(winCalls[0][0], "schtasks");
  assert.equal(winCalls[0][1][2], WINDOWS_TASK);

  const cliLines = [];
  const code = runScheduleCli(["--status"], {
    env: { FUYU_DISPATCH_DIR: dir },
    platform: "darwin",
    home,
    uid: 501,
    exists: () => false,
    spawn: () => ({ status: 1, stdout: "", stderr: "" }),
    log: (line) => cliLines.push(line),
  });
  assert.equal(code, 0);
  assert.match(cliLines.join("\n"), /状态：未安装/);

  const kept = [{ id: "g-1", name: "群友甲", feedback: 4, firstDate: "2026-12-01", avatar: null }];
  const fallback = fetchGroupMembers(kept, {
    dryRun: true,
    spawn: () => ({ status: 1, stdout: "", stderr: "fuxi-fb offline" }),
    warn: () => {},
  });
  assert.deepEqual(fallback, { members: kept, refreshed: false });
});
