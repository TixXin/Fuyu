import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { autoland } from "../../../scripts/mq/autoland.mjs";
import { alertMessage, raiseAlert, readAlert, reviewMessage } from "../../../scripts/mq/autolandAlert.mjs";
import { autolandRequest, batchDue, batchKind, openReleasePr, failedChecks, hasDoneReply, insertLandLogRow, landLogRow, mergedIssues, mergedPr, v3Hold } from "../../../scripts/mq/autolandPlan.mjs";
import { readWakeState, writeWakeState } from "../../../scripts/mq/autolandPending.mjs";
import { launchdPlist, stableNode, windowsTaskArgs } from "../../../scripts/mq/autolandSchedule.mjs";

for (const key of Object.keys(process.env)) if (key.startsWith("GIT_")) delete process.env[key];

const MINUTE = 60_000;
const FIXED_NOW = Date.UTC(2026, 11, 20, 12, 0, 0);
const LOG_HEAD = "# 推 PR 记录\n\n| 日期 | 机器 | PR | 提交数 | 等待 | 用时 | 验证轮数 | 故障 | 改进 |\n|---|---|---|---|---|---|---|---|---|\n| 2026-12-09 | Mac | #1877 | 2 | 约 10 分 | 13 分 | 1 | 无 | 无 |\n";

test("autoland options: thresholds, dry run and schedule switches", () => {
  assert.deepEqual(autolandRequest([]), { maxAgeMinutes: 60, maxCommits: 10, dryRun: false, install: false, uninstall: false });
  assert.deepEqual(autolandRequest(["--dry-run", "--max-age", "30", "--max-commits", "5"]), { maxAgeMinutes: 30, maxCommits: 5, dryRun: true, install: false, uninstall: false });
  assert.match(autolandRequest(["--max-age", "0"]).error, /--max-age/);
  assert.match(autolandRequest(["--install", "--uninstall"]).error, /只能写一个/);
  assert.match(autolandRequest(["--yes"]).error, /不认识参数 --yes/);
});

test("a batch is due once its oldest commit waited long enough or enough commits piled up", () => {
  const now = 1_000 * MINUTE;
  const at = (minutesAgo) => ({ at: now - minutesAgo * MINUTE });
  const limits = { maxAgeMinutes: 60, maxCommits: 10 };
  assert.equal(batchDue([], limits, now).due, false);
  assert.equal(batchDue([at(59), at(5)], limits, now).due, false);
  assert.equal(batchDue([at(60), at(5)], limits, now).due, true);
  assert.equal(batchDue(Array.from({ length: 10 }, () => at(1)), limits, now).due, true);
  assert.equal(batchDue([at(70)], limits, now).ageMinutes, 70);
  assert.equal(batchDue([at(1)], limits, now, batchKind(["scripts/mq/land.mjs"])).due, true);
  assert.equal(batchDue([at(1)], limits, now, batchKind(["src/desktop/tauri/src/lib.rs"])).due, true);
  assert.equal(batchDue([at(1)], limits, now, batchKind(["src/desktop/ui/App.tsx"])).due, false);
  assert.equal(batchDue([], limits, now, batchKind(["scripts/mq/land.mjs"])).due, false);
});

test("a bold 等…修完 line under 当前状态 holds the batch; other sections and plain text do not", () => {
  const doc = (status, after = "") => `# v3\n\n## 当前状态\n\n${status}\n\n## 各节在哪\n\n${after}\n`;
  assert.equal(v3Hold(doc("**第 6 阶段进行中，等 E36.7 修完再合。**")), "等 E36.7 修完");
  assert.equal(v3Hold(doc("**等两台机器的真岛验收，之后再结束。**")), null);
  assert.equal(v3Hold(doc("等 E1 修完", "**等 E2 修完**")), null);
  assert.equal(v3Hold(doc("**等 E1 修完**").replace(/\n/g, "\r\n")), "等 E1 修完");
});

test("Rust batches are verified first, protected paths are verified and left for review", () => {
  assert.deepEqual(batchKind(["src/desktop/ui/App.tsx", "docs/a.md"]), { verify: false, review: false, protectedFiles: [], gatedFiles: [] });
  assert.deepEqual(batchKind(["src/desktop/tauri/src/lib.rs"]), { verify: true, review: false, protectedFiles: [], gatedFiles: [] });
  for (const file of [".github/workflows/ci.yml", "scripts/mq/land.mjs", "scripts/heavy/heavy.mjs", "scripts/release/x.mjs", "scripts/gate/gate.mjs", "scripts/githooks/pre-push", "src/desktop/tauri/capabilities/default.json"]) {
    assert.deepEqual(batchKind([file]), { verify: true, review: true, protectedFiles: [file], gatedFiles: file.includes("capabilities/") ? [file] : [] }, file);
  }
  assert.equal(batchKind(["scripts/mqx/a.mjs"]).review, false);
});

test("the merged PR, failed checks and open issues are read from mq:wait's output", () => {
  const merged = "[wait] 等 PR #1890 合入 main…\n✓ PR #1890 已合入 main（abcdef12）。\n[wait] 这一批里完成的任务还有 2 个 issue 开着，回复完成情况后关闭（docs/tasks/README.md「GitHub issue」）：\n  #812  C190  标题一\n  #815  C191、C192  标题二\n[labels] #812 已完成\n";
  assert.equal(mergedPr(merged), 1890);
  assert.deepEqual(mergedIssues(merged), [812, 815]);
  assert.deepEqual(mergedIssues("✓ PR #1 已合入 main（x）。\n"), []);
  const failed = "[wait] PR #1890 的检查没通过，自动合并会一直等着：\r\n  regression (1/3)  https://github.com/o/r/actions/runs/1\r\n  rust  https://github.com/o/r/actions/runs/2\r\n修好、提交，再 pnpm mq:land --yes，PR 会自动更新。\r\n";
  assert.deepEqual(failedChecks(failed), ["regression (1/3)", "rust"]);
  assert.deepEqual(failedChecks(merged), []);
});

test("an issue counts as answered only when the gh user wrote a completion reply", () => {
  const comment = (login, body) => ({ author: { login }, body });
  assert.equal(hasDoneReply([comment("me", "已完成，提交 1d02a6030")], "me"), true);
  assert.equal(hasDoneReply([comment("me", "Fixed in the latest build")], "me"), true);
  assert.equal(hasDoneReply([comment("me", "我看看")], "me"), false);
  assert.equal(hasDoneReply([comment("someone", "已完成")], "me"), false);
});

test("the land-log row goes right under the table header, newest first", () => {
  const row = landLogRow({ date: "2026-12-10", machine: "Mac", pr: 1890, commits: 12, waitMinutes: 75, tookMinutes: 32, verifyRounds: 0, fault: "" });
  assert.equal(row, "| 2026-12-10 | Mac | #1890 | 12 | 约 1 小时 15 分 | 32 分 | 0 | 无 | autoland |");
  const next = insertLandLogRow(LOG_HEAD, row).split("\n");
  assert.equal(next[4], row);
  assert.match(next[5], /#1877/);
  assert.equal(insertLandLogRow("# no table\n", row), null);
  assert.match(landLogRow({ date: "d", machine: "Mac", pr: null, commits: 1, waitMinutes: 5, tookMinutes: null, verifyRounds: 1, fault: "a | b" }), /\| — \| 1 \| 约 5 分 \| — \| 1 \| a \\\| b \|/);
});

test("the schedule runs mq.mjs autoland every 10 minutes from the repo, on both platforms", () => {
  const plist = launchdPlist({ node: "/opt/node", root: "/work/Fuyu", dir: "/Users/u/.fuyu-dispatch", pathEnv: "/opt/bin:/usr/bin", home: "/Users/u" });
  assert.match(plist, /<integer>600<\/integer>/);
  assert.match(plist, /<string>\/opt\/node<\/string>\s*<string>\/work\/Fuyu\/scripts\/mq\/mq\.mjs<\/string>\s*<string>autoland<\/string>/);
  assert.match(plist, /<key>WorkingDirectory<\/key>\s*<string>\/work\/Fuyu<\/string>/);
  assert.match(plist, /\.fuyu-dispatch\/autoland\.out\.log/);
  assert.equal(stableNode("/opt/homebrew/Cellar/node/26.12.0/bin/node", (file) => file === "/opt/homebrew/bin/node"), "/opt/homebrew/bin/node");
  assert.equal(stableNode("/Users/u/.nvm/versions/node/v26/bin/node", () => true), "/Users/u/.nvm/versions/node/v26/bin/node");
  const args = windowsTaskArgs({ node: "C:\\node\\node.exe", root: "C:\\Fuyu" });
  assert.deepEqual(args.slice(0, 7), ["/Create", "/TN", "FuyuAutoland", "/SC", "MINUTE", "/MO", "10"]);
  assert.match(args[8], /cd \/d "C:\\Fuyu" && "C:\\node\\node\.exe" scripts\\mq\\mq\.mjs autoland/);
});

test("an alert writes the json file and a selfcheck line, wakes the lander and keeps the next round quiet", (t) => {
  const dir = mkdtempSync(path.join(tmpdir(), "autoland-alert-"));
  t.after(() => rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const sent = [];
  const { woke } = raiseAlert(dir, { kind: "failed", summary: "PR 的 CI 没过", pr: 1890, failed: ["rust"], log: "/tmp/x.log", batch: "a".repeat(40), commits: 3 }, {
    wake: (message, summary) => { sent.push([message, summary]); return { ok: false, tried: ["测试"], barked: true }; },
    notifyUser: () => true,
    log: () => {},
  });
  assert.equal(woke.ok, false);
  const alert = readAlert(dir);
  assert.deepEqual([alert.pr, alert.failed, alert.log, alert.file], [1890, ["rust"], "/tmp/x.log", path.join(dir, "land-alert.json")]);
  assert.equal(sent[0][1], "PR 的 CI 没过");
  assert.match(sent[0][0], /PR：#1890[\s\S]*挂的项：rust[\s\S]*日志：\/tmp\/x\.log[\s\S]*删掉它/);
  assert.match(readFileSync(path.join(dir, "selfcheck.log"), "utf8"), /autoland: PR 的 CI 没过 PR #1890；没叫醒推手会话（测试），已推 Bark；日志 \/tmp\/x\.log/);
  assert.equal(alertMessage({ summary: "s", file: "f" }), "[autoland] s\n报警文件：f（处理完删掉它，autoland 下一轮自动恢复）");
  assert.match(alertMessage({ summary: "s", file: "f", startedAt: "2026-12-10T12:21:00.000Z", waitMinutes: 75 }), /开始验证：2026-12-10T12:21:00\.000Z；land-log「等待」写约 1 小时 15 分/);
  const notice = reviewMessage({ summary: "请审", batch: "b".repeat(40), base: "origin/main", commits: 2, files: ["scripts/mq/a.mjs", ".github/x.yml"], startedAt: "T", waitMinutes: 5, log: "/l.log" });
  assert.match(notice, /git diff origin\/main\.\.\.bbbbbbbbb -- scripts\/mq\/a\.mjs \.github\/x\.yml/);
  assert.doesNotMatch(notice, /报警文件：/);
});

function gitIn(cwd, ...args) {
  return execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
}

function repoWith(t, { files = {}, hold = false, ageMinutes = 90, now = FIXED_NOW } = {}) {
  const base = realpathSync(mkdtempSync(path.join(tmpdir(), "autoland-repo-")));
  t.after(() => rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const origin = path.join(base, "origin.git");
  const root = path.join(base, "work");
  const dispatch = path.join(base, "dispatch");
  const emptyHooks = path.join(base, "no-hooks");
  mkdirSync(emptyHooks, { recursive: true });
  execFileSync("git", ["init", "-q", "--bare", "-b", "main", origin]);
  execFileSync("git", ["clone", "-q", origin, root], { stdio: "ignore" });
  gitIn(root, "config", "user.email", "t@t");
  gitIn(root, "config", "user.name", "t");
  gitIn(root, "config", "commit.gpgsign", "false");
  gitIn(root, "config", "core.autocrlf", "false");
  gitIn(root, "config", "core.hooksPath", emptyHooks);
  const write = (rel, text) => {
    mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    writeFileSync(path.join(root, rel), text);
  };
  write("docs/architecture/workflow/land-log.md", LOG_HEAD);
  write("docs/architecture/plugins/v3-progress.md", `## 当前状态\n\n**${hold ? "等 E9 修完" : "一切正常"}**\n`);
  gitIn(root, "add", "-A");
  gitIn(root, "commit", "-qm", "base");
  gitIn(root, "push", "-q", "origin", "main");
  const date = new Date(now - ageMinutes * MINUTE).toISOString();
  for (const [rel, text] of Object.entries(files)) {
    write(rel, text);
    gitIn(root, "add", rel);
    execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-qm", `feat: ${rel}`], { cwd: root, env: { ...process.env, GIT_COMMITTER_DATE: date, GIT_AUTHOR_DATE: date } });
  }
  return { root, dispatch, now, head: gitIn(root, "rev-parse", "--short=9", "HEAD") };
}

async function runAutoland({ root, dispatch, now = FIXED_NOW }, outputs = {}, options = {}) {
  const calls = [];
  const alerts = [];
  const reviews = [];
  const closed = [];
  const { openPrs, env = {}, ...flags } = options;
  const code = await autoland({ maxAgeMinutes: 60, maxCommits: 10, dryRun: false, ...flags }, {
    root,
    env: { FUYU_DISPATCH_DIR: dispatch, ...env },
    now: () => now,
    log: () => {},
    platform: "darwin",
    run: async (_root, args, logFile) => {
      calls.push(args.join(" "));
      const result = outputs[args[0]] ?? { code: 0, output: "" };
      writeFileSync(logFile, result.output, { flag: "a" });
      return { stuck: false, ...result };
    },
    alert: (_dir, alert) => alerts.push(alert),
    review: (_dir, notice) => {
      reviews.push(notice);
      calls.push("review");
    },
    closeIssues: (_root, numbers) => { closed.push(...numbers); return []; },
    notifyUser: () => true,
    openPrHeads: () => {
      if (openPrs instanceof Error) throw openPrs;
      return openPrs ?? [];
    },
  });
  return { code, calls, alerts, reviews, closed, landLog: readFileSync(path.join(root, "docs/architecture/workflow/land-log.md"), "utf8") };
}

test("a regular batch past the age threshold lands unverified, waits, closes issues and logs a row", async (t) => {
  const repo = repoWith(t, { files: { "src/desktop/ui/a.ts": "export {};\n", "docs/b.md": "# b\n" } });
  const merged = "✓ PR #1890 已合入 main（abc）。\n[wait] 这一批里完成的任务还有 1 个 issue 开着，回复完成情况后关闭：\n  #812  C190  t\n";
  const result = await runAutoland(repo, { wait: { code: 0, output: merged } });
  assert.equal(result.code, 0);
  assert.deepEqual(result.calls, [`land --yes --unverified --upto ${repo.head}`, "wait"]);
  assert.deepEqual(result.closed, [812]);
  assert.deepEqual(result.alerts, []);
  assert.match(result.landLog.split("\n")[4], /^\| \d{4}-\d{2}-\d{2} \| Mac \| #1890 \| 2 \| 约 1 小时 30 分 \| \d+ 分 \| 0 \| 无 \| autoland \|$/);
  assert.equal(execFileSync("git", ["status", "--porcelain", "--", "docs/architecture/workflow/land-log.md"], { cwd: repo.root, encoding: "utf8" }), "");
  assert.match(execFileSync("git", ["log", "-1", "--format=%s", "--name-only"], { cwd: repo.root, encoding: "utf8" }).replace(/\r\n/g, "\n"), /log the autoland land\n\ndocs\/architecture\/workflow\/land-log\.md/);
});

test("a rebase or merge left halfway in the main checkout stops the batch with an error", async (t) => {
  const repo = repoWith(t, { files: { "docs/two.md": "# two\n" } });
  gitIn(repo.root, "checkout", "-q", "-b", "side", "origin/main");
  gitIn(repo.root, "commit", "-q", "--allow-empty", "-m", "side");
  gitIn(repo.root, "checkout", "-q", "main");
  gitIn(repo.root, "merge", "-q", "--no-commit", "--no-ff", "side");
  const result = await runAutoland(repo);
  assert.deepEqual([result.calls, result.code], [[], 1]);
  gitIn(repo.root, "merge", "--abort");
  assert.notDeepEqual((await runAutoland(repo)).calls, []);
});

test("after two machines were merged, the batch goes up to the merge and carries the commits of both", async (t) => {
  const repo = repoWith(t, { files: { "scripts/mq/one.mjs": "export {};\n", "docs/two.md": "# two\n" } });
  gitIn(repo.root, "checkout", "-q", "-b", "theirs", "origin/main");
  writeFileSync(path.join(repo.root, "docs/three.md"), "# three\n");
  gitIn(repo.root, "add", "docs/three.md");
  gitIn(repo.root, "commit", "-qm", "docs: three, committed last");
  gitIn(repo.root, "checkout", "-q", "main");
  gitIn(repo.root, "merge", "-q", "--no-edit", "theirs");
  const merge = gitIn(repo.root, "rev-parse", "--short=9", "HEAD");
  const result = await runAutoland(repo);
  assert.deepEqual(result.calls, ["review", `verify ${merge}`], "the protected file on the other line is part of the batch");
  assert.equal(result.alerts[0].commits, 3);
});

test("a commit that only touches land-log.md does not start a batch by itself", async (t) => {
  const repo = repoWith(t, { files: { "docs/architecture/workflow/land-log.md": `${LOG_HEAD}| 2026-12-12 | Mac | #1 | 1 | x | x | 0 | 无 | x |\n` }, ageMinutes: 600 });
  assert.deepEqual((await runAutoland(repo)).calls, []);
});

test("nothing runs before the threshold, while an alert is open, or while v3-progress says to wait", async (t) => {
  const young = repoWith(t, { files: { "a.ts": "1\n" }, ageMinutes: 10 });
  assert.deepEqual((await runAutoland(young)).calls, []);
  const alerted = repoWith(t, { files: { "a.ts": "1\n" } });
  mkdirSync(alerted.dispatch, { recursive: true });
  writeFileSync(path.join(alerted.dispatch, "land-alert.json"), JSON.stringify({ summary: "上一批挂了" }));
  assert.deepEqual((await runAutoland(alerted)).calls, []);
  const stale = repoWith(t, { files: { "a.ts": "1\n" } });
  mkdirSync(stale.dispatch, { recursive: true });
  writeFileSync(path.join(stale.dispatch, "land-alert.json"), JSON.stringify({ summary: "上一批挂了", batch: execFileSync("git", ["rev-parse", "origin/main"], { cwd: stale.root, encoding: "utf8" }).trim() }));
  assert.notDeepEqual((await runAutoland(stale)).calls, []);
  assert.equal(readAlert(stale.dispatch), null);
  const held = repoWith(t, { files: { "a.ts": "1\n" }, hold: true });
  assert.deepEqual((await runAutoland(held)).calls, []);
  assert.match(readFileSync(path.join(held.dispatch, "selfcheck.log"), "utf8"), /等 E9 修完/);
  assert.deepEqual((await runAutoland(repoWith(t, { files: { "a.ts": "1\n" } }), {}, { dryRun: true })).calls, []);
});

test("a round that stops at an open alert still retries its unsent message; a dry run and a landed batch do not", async (t) => {
  const repo = repoWith(t, { files: { "a.ts": "1\n" } });
  const env = { FUYU_AUTOLAND_NO_WAKE: "1", FUYU_BARK: "0" };
  const at = "2026-12-20T11:00:00.000Z";
  mkdirSync(repo.dispatch, { recursive: true });
  writeFileSync(path.join(repo.dispatch, "land-alert.json"), JSON.stringify({ at, summary: "上一批挂了" }));
  writeWakeState(repo.dispatch, { login: null, pending: [{ file: "land-alert.json", at, summary: "上一批挂了", alert: "全文" }] });
  await runAutoland(repo, {}, { env, dryRun: true });
  assert.equal(readWakeState(repo.dispatch).pending[0].misses, 0);
  assert.deepEqual((await runAutoland(repo, {}, { env })).calls, []);
  assert.equal(readWakeState(repo.dispatch).pending[0].misses, 1);
  const batch = execFileSync("git", ["rev-parse", "origin/main"], { cwd: repo.root, encoding: "utf8" }).trim();
  writeFileSync(path.join(repo.dispatch, "land-alert.json"), JSON.stringify({ at, summary: "上一批挂了", batch }));
  writeWakeState(repo.dispatch, { login: null, pending: [{ file: "land-alert.json", at, batch, summary: "上一批挂了", alert: "全文" }] });
  await runAutoland(repo, {}, { env });
  assert.deepEqual(readWakeState(repo.dispatch).pending, []);
});

test("Rust and protected batches start right away; protected ones ask for review as verify starts and alert after it", async (t) => {
  const rust = repoWith(t, { files: { "src/desktop/tauri/src/lib.rs": "fn main() {}\n" }, ageMinutes: 2 });
  const rustRun = await runAutoland(rust);
  assert.deepEqual(rustRun.calls, [`verify ${rust.head}`, `land --yes --upto ${rust.head}`, "wait"]);
  assert.deepEqual(rustRun.reviews, []);
  const guarded = repoWith(t, { files: { "scripts/mq/x.mjs": "export {};\n" }, ageMinutes: 3 });
  const result = await runAutoland(guarded);
  assert.deepEqual(result.calls, ["review", `verify ${guarded.head}`]);
  assert.deepEqual(result.reviews.map((notice) => [notice.files, notice.waitMinutes, notice.base]), [[["scripts/mq/x.mjs"], 3, "origin/main"]]);
  assert.equal(readAlert(guarded.dispatch), null);
  assert.deepEqual(result.alerts.map((alert) => [alert.kind, alert.files, alert.waitMinutes, alert.startedAt]), [["review", ["scripts/mq/x.mjs"], 3, result.reviews[0].startedAt]]);
  assert.match(result.alerts[0].startedAt, /^\d{4}-\d{2}-\d{2}T/);
});

test("a failed step stops the round, raises one alert and records the fault in land-log", async (t) => {
  const repo = repoWith(t, { files: { "src/desktop/ui/a.ts": "export {};\n" } });
  const ciFailed = "[wait] PR #1890 的检查没通过，自动合并会一直等着：\n  rust  https://github.com/o/r/actions/runs/2\n";
  const result = await runAutoland(repo, { land: { code: 0, output: "[land] 开了 PR #1890\n" }, wait: { code: 1, output: ciFailed } });
  assert.equal(result.code, 1);
  assert.deepEqual(result.alerts.map((alert) => [alert.summary, alert.pr, alert.failed]), [["PR 的 CI 没过", 1890, ["rust"]]]);
  assert.ok(existsSync(result.alerts[0].log));
  assert.match(result.landLog.split("\n")[4], /\| #1890 \| 1 \|.*PR 的 CI 没过：rust；这一批到 [0-9a-f]{9}/);
  const verifyFailed = repoWith(t, { files: { "src/desktop/tauri/src/lib.rs": "fn main() {}\n" } });
  const failed = await runAutoland(verifyFailed, { verify: { code: 1, output: "[verify] abc 还差：regression、exe；挂的页：x\n" } });
  assert.deepEqual(failed.calls, [`verify ${verifyFailed.head}`]);
  assert.deepEqual(failed.alerts[0].failed, ["regression", "exe"]);
});

test("an open release PR, or not being able to list PRs, keeps the round from landing", async (t) => {
  assert.equal(openReleasePr([{ number: 5, headRefName: "land/TixXin/mac-main" }]), null);
  assert.equal(openReleasePr([{ number: 6, headRefName: "land/TixXin/release-1.4.0" }]).number, 6);
  const repo = repoWith(t, { files: { "src/desktop/ui/a.ts": "export {};\n" } });
  assert.deepEqual((await runAutoland(repo, {}, { openPrs: [{ number: 6, headRefName: "land/TixXin/release-1.4.0" }] })).calls, []);
  assert.deepEqual((await runAutoland(repo, {}, { openPrs: new Error("gh: offline") })).calls, []);
  assert.deepEqual((await runAutoland(repo, {}, { openPrs: [{ number: 5, headRefName: "land/TixXin/mac-main" }] })).calls.length, 2);
});

test("batches that touch remote control or plugin gates wait for the dispatcher's review", async (t) => {
  for (const file of ["src/desktop/ui/features/agent-status/host/a.mjs", "src/desktop/ui/features/clipboard/host/a.mjs", "packages/plugin-base/src/host/a.mjs", "plugins/v3/official/mobile-bridge/src/a.ts"]) {
    assert.deepEqual(batchKind([file]).gatedFiles, [file], file);
  }
  assert.deepEqual(batchKind(["src/desktop/ui/features/agent-status/view.ts", "src/mobile/src/a.ts"]).gatedFiles, []);
  const repo = repoWith(t, { files: { "src/desktop/tauri/src/a.rs": "#[host_service(\"a.b\")]\nfn b() {}\n" }, ageMinutes: 2 });
  const result = await runAutoland(repo);
  assert.deepEqual(result.calls, [`verify ${repo.head}`]);
  assert.deepEqual(result.alerts.map((alert) => [alert.kind, alert.files]), [["manual", ["src/desktop/tauri/src/a.rs"]], ["manual", ["src/desktop/tauri/src/a.rs"]]]);
});
