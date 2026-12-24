import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { makeDaily, previousCommit } from "../../../scripts/progress/daily/daily.mjs";
import { gitIn, moduleOfPath, moduleOfSubject, parseChecks, parseIsland, parseM0, readFacts, readNewCommits } from "../../../scripts/progress/daily/facts.mjs";
import { findPrivate, visibleText } from "../../../scripts/progress/daily/guard.mjs";
import { FIRST_COMMIT, M0, MODULES, OTHER, PLUGINS, STATUS_LINE, STEPS } from "../../../scripts/progress/daily/names.mjs";
import { inWindow, LOCAL_TIMES } from "../../../scripts/progress/daily/schedule.mjs";
import { beijingClock, beijingDate, buildStory, caption } from "../../../scripts/progress/daily/story.mjs";

const STATES = [
  "[没过一条：帧数过线，审批有漏洞](m0-01.md)",
  "[九样都有做法](m0-02.md)",
  "[一块屏站得住](m0-03.md)",
  "[崩了能自己回来](m0-04.md)",
  "代码写好，等安静时段",
  "代码写好，等安静时段",
  "在做：结果一致，[速度没量](m0-07.md)",
  "[三条标准站得住](m0-08.md)",
  "[过：Windows 上逐条一样](m0-09.md)",
  "[四种外壳都跑通](m0-10.md)",
  "[Windows 的安装版和便携版过：升级、退回都行](m0-11.md)",
  "[Windows 过；Mac 欠着](m0-12.md)",
];

const m0Table = (states) => ["| # | 试什么 | 哪一路 | 状态 |", "|---|---|---|---|", ...states.map((state, index) => `| ${index + 1} | 某样 | 画面 | ${state} |`), "| — | 骨架 | 工具 | 在做 |", ""].join("\n");

const FEATURES = "- **插件 77 个**：四批\n\n| 1 试点 | 8 | M1、M2 |\n| 2 天天用的 | 16 | M3 |\n| 3 常用的 | 21 | M4 |\n| 4 其余的 | 32 | M4 |\n";

function repo(t) {
  const root = mkdtempSync(path.join(tmpdir(), "fuyu-daily-test-"));
  t.after(() => rmSync(root, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }));
  const run = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false", ...args], { cwd: root, encoding: "utf8" });
  const put = (file, text) => {
    mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    writeFileSync(path.join(root, file), text);
  };
  const commit = (subject) => {
    run("add", "-A");
    run("commit", "-q", "-m", subject);
    return run("rev-parse", "HEAD").trim();
  };
  run("init", "-q");
  put("docs/investigations/rust-rewrite/README.md", m0Table(STATES));
  put("docs/architecture/rust-rewrite/features.md", FEATURES);
  put("src/fuyu/app/kernel/src/lib.rs", "fn a() {}\n#[test]\nfn b() {}\n");
  put("src/fuyu/plugins/timer/src/lib.rs", "fn a() {}\n");
  const first = commit("feat(next/kernel): 核");
  return { root, git: gitIn(root), put, commit, first };
}

test("M0 states come from how the table words them, and a missing row is an error", () => {
  const states = parseM0(m0Table(STATES)).map(({ state }) => state);
  assert.deepEqual(states, ["concluded", "concluded", "concluded", "concluded", "running", "running", "running", "concluded", "passed", "concluded", "passed", "passed"]);
  assert.throws(() => parseM0(m0Table(STATES.slice(1))), /12 行/);
});

test("files and commits land in the same module, and unknown ones are only counted as other", () => {
  assert.equal(moduleOfPath("src/fuyu/sdk/relay/src/lib.rs"), "relay");
  assert.equal(moduleOfPath("src/fuyu/sdk/view/src/lib.rs"), "sdk");
  assert.equal(moduleOfPath("src/fuyu/app/brand-new/src/lib.rs"), OTHER.key);
  assert.equal(moduleOfSubject("fix(next/shell-ui): x"), "shell");
  assert.equal(moduleOfSubject("feat(next/timer): x"), "plugins");
  assert.equal(moduleOfSubject("feat(next/secret-hole): x"), OTHER.key);
  assert.equal(moduleOfSubject("fix(island): x"), null);
});

test("checklists add up per plugin and per module, and a plugin without a public name stays out of the picture", () => {
  const checks = parseChecks([
    { file: "src/fuyu/plugins/timer/CHECKLIST.md", text: "- [x] a\n- [ ] b\n  - [X] c\n正文 [x]\n" },
    { file: "src/fuyu/plugins/hidden-thing/CHECKLIST.md", text: "- [x] a\n" },
    { file: "src/fuyu/app/system/net/CHECKLIST.md", text: "- [x] a\r\n- [ ] b\r\n" },
    { file: "src/fuyu/app/system/data/CHECKLIST.md", text: "- [x] a\n" },
    { file: "src/fuyu/app/shell/core/CHECKLIST.md", text: "- 搬了 **407** 条\n" },
  ]);
  assert.deepEqual(checks, { "plugin:timer": { done: 2, total: 3 }, "plugin:hidden-thing": { done: 1, total: 1 }, system: { done: 2, total: 3 } });
});

test("the island test counts are left out when they no longer add up", () => {
  const text = (moved) => `一共 **966** 条旧用例\n- 搬了 **${moved}** 条\n- M1 不搬 **554** 条\n- 漏了 **5** 条\n`;
  assert.deepEqual(parseIsland(text(407)), { total: 966, moved: 407, later: 554, missing: 5 });
  assert.equal(parseIsland(text(400)), null);
  assert.equal(parseIsland("换了写法"), null);
});

test("private words, paths, addresses and machine names are found, the public table has none", () => {
  for (const text of ["审批有漏洞", "绕过", "API Token", "C:\\Users\\x", "/Users/x/a", "a@b.com", "来自 DESK-9"]) assert.notEqual(findPrivate(text, ["desk-9"]).length, 0, text);
  const names = [STATUS_LINE, OTHER.name, ...Object.values(M0), ...MODULES.map(({ name }) => name), ...Object.values(PLUGINS).map(({ name }) => name), ...STEPS.map(({ name }) => name)];
  assert.deepEqual(findPrivate(names.join(" "), []), []);
  assert.equal(visibleText("<style>token</style><p>好</p><script>token</script>").trim(), "好");
});

test("the counts of a day are what the commit holds, compared with the last report", (t) => {
  const { git, put, commit, first } = repo(t);
  put("src/fuyu/app/kernel/src/lib.rs", "fn a() {}\n#[test]\nfn b() {}\n#[gpui::test]\nfn c() {}\n");
  put("src/fuyu/plugins/clipboard-history/src/lib.rs", "fn a() {}\n");
  put("src/fuyu/plugins/hidden-thing/src/lib.rs", "fn a() {}\n");
  put("src/fuyu/plugins/hidden-thing/CHECKLIST.md", "- [x] a\n");
  put("src/fuyu/plugins/timer/CHECKLIST.md", "- [x] a\n- [ ] b\n");
  commit("feat(next/clipboard-history): 板");
  put("a.txt", "旧版");
  const last = commit("fix(island): 旧版的修复");
  const story = buildStory({ now: readFacts(git, last), before: readFacts(git, first), added: readNewCommits(git, first, last), date: beijingDate(Date.now()) });
  assert.deepEqual(story.lines, { total: 8, added: 4 });
  assert.deepEqual(story.tests, { total: 2, added: 1 });
  assert.deepEqual(story.commits, { total: 2, added: 1 });
  assert.deepEqual(story.plugins, { total: 3, planned: 77, added: 2 });
  assert.deepEqual(story.newPlugins, ["剪贴板历史"]);
  assert.deepEqual(story.progress, [{ name: "计时", kind: "插件", done: 1, total: 2 }]);
  assert.equal(story.ticked, 2);
  const text = caption(story);
  assert.match(text, /剪贴板历史/);
  assert.doesNotMatch(text, /hidden-thing/);
  assert.ok(text.length <= 200);
  assert.ok(caption({ ...story, newPlugins: Array(40).fill("剪贴板历史") }).length <= 200);
});

test("a report is written whole, and nothing is left when a private word turns up", (t) => {
  const { root, git, first } = repo(t);
  const dir = path.join(root, "daily");
  mkdirSync(path.join(dir, "20261224"), { recursive: true });
  writeFileSync(path.join(dir, "20261224", "meta.json"), JSON.stringify({ commit: first }));
  const at = Date.UTC(2026, 11, 25, 11, 45);
  const { target } = makeDaily({ git, dir, at, shoot: (_, png) => writeFileSync(png, "png") });
  assert.deepEqual(readdirSync(target).sort(), ["caption.txt", "meta.json", "progress.png"]);
  const meta = JSON.parse(readFileSync(path.join(target, "meta.json"), "utf8"));
  assert.equal(meta.date, "20261225");
  assert.equal(meta.newCommits, 0);
  const name = M0[1];
  t.after(() => (M0[1] = name));
  M0[1] = "审批漏洞";
  assert.throws(() => makeDaily({ git, dir, at: at + 86_400_000, shoot: () => assert.fail("must not draw") }), /不能公开/);
  assert.equal(existsSync(path.join(dir, "20261226")), false);
});

test("a report compares with the last real one, never with a sample", (t) => {
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-daily-prev-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const put = (date, meta) => {
    mkdirSync(path.join(dir, date));
    writeFileSync(path.join(dir, date, "meta.json"), JSON.stringify(meta));
  };
  assert.equal(previousCommit(path.join(dir, "none"), "20261225"), FIRST_COMMIT);
  put("20261224", { commit: "a", sample: true });
  assert.equal(previousCommit(dir, "20261225"), FIRST_COMMIT);
  put("20261225", { commit: "b" });
  put("20261226", { commit: "c", sample: true });
  assert.equal(previousCommit(dir, "20261227"), "b");
  assert.equal(previousCommit(dir, "20261225"), FIRST_COMMIT);
});

test("exactly one of the two Pacific triggers falls in the window, in winter and in summer", () => {
  const hits = (month, offset) => LOCAL_TIMES.map((time) => {
    const [hour, minute] = time.split(":").map(Number);
    return beijingClock(Date.UTC(2027, month, 10, hour + offset, minute));
  }).filter(inWindow);
  assert.deepEqual(hits(0, 8), ["19:45"]);
  assert.deepEqual(hits(6, 7), ["19:45"]);
});
