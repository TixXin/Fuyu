import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { boardLines, claimable, jsonRows, nextLines, relationLines } from "../../../scripts/tasks/taskBoard.mjs";
import {
  addHandoff, addLine, claimState, claimText, claimed, filesInScope, formatAddBody, formatTask, isKeepOpen, parseTask, placeholderTask,
  scopeOverlap, sectionItems, unclaimed,
} from "../../../scripts/tasks/taskFile.mjs";
import { doneProblems, placeholderProblems } from "../../../scripts/tasks/taskLanding.mjs";
import { checkEntries, commitRef, parseGroups } from "../../../scripts/tasks/taskRules.mjs";
import { checkTasks, parseArgs, staleReason } from "../../../scripts/tasks/tasks.mjs";

const TASKS_SCRIPT = fileURLToPath(new URL("../../../scripts/tasks/tasks.mjs", import.meta.url));

const README = "# 任务\n\n## 分组\n\n| 分组 | 名称 | 放什么 |\n|---|---|---|\n| A | Agent 会话定位 | x |\n| F | 多会话协作 | y |\n\n## 头部字段\n\n| `id` | 和文件名一致 |\n";
const GROUPS = parseGroups(README);
const TEXT = "---\r\nid: F1\r\ntitle: 认领脚本\r\nstatus: 待做\r\nscope: scripts/, docs/tasks/\r\n---\r\n\r\n## 说明\r\n\r\n说明：a: b\r\n";

function task(id, fields = {}, body = "") {
  return { fields: { id, title: `任务 ${id}`, status: "待做", scope: [], depends: [], ...fields }, body };
}

function done(id, fields = {}, commit = "`feat(x): y`") {
  return task(id, { status: "已完成", owner: "s", done: "2026-11-09", ...fields }, `## 提交\n\n- ${commit}`);
}

function problems(...entries) {
  return checkEntries(entries.map(([t, archived = false]) => ({ id: t.fields.id, archived, task: t })), GROUPS);
}

test("task files round-trip; empty optional fields are left out", () => {
  const parsed = parseTask(TEXT);
  assert.deepEqual(parsed.fields.scope, ["scripts/", "docs/tasks/"]);
  assert.deepEqual(parsed.fields.depends, []);
  assert.equal(parsed.body, "## 说明\n\n说明：a: b");
  const again = formatTask(parsed);
  assert.ok(!again.includes("\r"));
  assert.ok(!again.includes("depends:"), "an empty list is not written");
  assert.deepEqual(parseTask(again), parsed);
  assert.throws(() => parseTask("no front matter"), /front matter/);
});

test("body lines go into their section, which is created in template order", () => {
  let body = addHandoff("## 说明\n\nx", "下一步：写测试");
  assert.equal(body, "## 说明\n\nx\n\n## 交接\n\n- 下一步：写测试");
  body = addLine(body, "提交", "`feat(a): b`");
  assert.equal(body, "## 说明\n\nx\n\n## 提交\n\n- `feat(a): b`\n\n## 交接\n\n- 下一步：写测试");
  body = addLine(addHandoff(body, "第二条"), "提交", "abc1234");
  assert.deepEqual(sectionItems(body, "提交"), ["`feat(a): b`", "abc1234"]);
  assert.deepEqual(sectionItems(body, "交接"), ["下一步：写测试", "第二条"]);
});

test("claiming: free, mine for the same session on the same machine, theirs otherwise; giving back clears the claim", () => {
  const free = parseTask(TEXT);
  assert.equal(claimState(free, { owner: "s", host: "pc" }), "free");
  const mine = claimed(free, { owner: "s", host: "pc", at: "2026-11-07 02:00" });
  assert.equal(mine.fields.status, "进行中");
  assert.equal(claimState(mine, { owner: "s", host: "pc" }), "mine");
  assert.equal(claimState(mine, { host: "pc" }), "mine", "without a session name, the machine is enough");
  assert.equal(claimState(mine, { owner: "s", host: "mac" }), "theirs", "the same session name on another machine is someone else (#153)");
  assert.equal(claimState(mine, { owner: "t", host: "pc" }), "theirs");
  assert.equal(claimState(mine, { owner: "s", host: "pc-new", aliases: ["pc"] }), "mine", "a claim under a name this machine used before is still this machine's (F47)");
  assert.equal(claimState(mine, { owner: "t", host: "pc-new", aliases: ["pc"] }), "theirs");
  assert.equal(claimState(mine, { owner: "s", host: "pc-new", aliases: ["other"] }), "theirs");
  const legacy = { fields: { ...mine.fields, host: undefined, lane: "5" } };
  assert.equal(claimState(legacy, { owner: "s", host: "pc" }), "theirs", "an old lane claim is never taken for mine");
  assert.equal(claimText(legacy.fields), "s · lane 5");
  assert.equal(claimText(mine.fields), "s · pc");
  assert.equal(claimed(legacy, { owner: "s", host: "pc", at: "x" }).fields.lane, undefined, "a new claim drops the lane");
  assert.deepEqual(mine.fields.scope, ["scripts/", "docs/tasks/"], "no --scope keeps the declared one");
  assert.deepEqual(unclaimed(mine, "待做").fields, { ...free.fields, status: "待做" });
});

test("stale claims: a day with no handoff or commit on the task file", () => {
  const claim = claimed(parseTask(TEXT), { owner: "s", host: "pc", at: "2026-11-07 02:00" });
  const now = Date.parse("2026-11-07T03:00");
  assert.equal(staleReason(claim, { now }), null);
  const later = Date.parse("2026-11-08T03:00");
  assert.match(staleReason(claim, { now: later }), /24 小时/);
  assert.equal(staleReason(claim, { lastActivityMs: later - 1000, now: later }), null, "a handoff note keeps it alive");
  assert.equal(staleReason(parseTask(TEXT), { now: later }), null, "free tasks are never stale");
});

test("scopes overlap by file or folder; changed files fall in a scope", () => {
  assert.deepEqual(scopeOverlap(["scripts/"], ["scripts/tasks/tasks.mjs", "src/"]), ["scripts/"]);
  assert.deepEqual(scopeOverlap(["docs/a.md"], ["docs/b.md"]), []);
  assert.deepEqual(filesInScope(["scripts/x.mjs", "src/y.ts"], ["scripts/"]), ["scripts/x.mjs"]);
});

test("the group table is read from the README, in order, and stops at the next heading", () => {
  assert.deepEqual(GROUPS, [{ code: "A", name: "Agent 会话定位" }, { code: "F", name: "多会话协作" }]);
  assert.deepEqual(parseGroups("# 没有分组\n"), []);
});

test("check accepts well-formed open, done and dropped tasks", () => {
  const dropped = task("A2", { status: "不做" }, "## 备注\n\n- 2026-11-09 不做：太窄");
  const parent = task("F2", { status: "进行中" }, "## 说明\n\n见 [方案](/docs/x.md)");
  const child = task("F2.1", { parent: "F2", depends: ["A1"] });
  const keepOpenDone = done("F3", { issue: "100", "keep-open": "等真机验证" });
  assert.deepEqual(problems([task("F1")], [done("A1"), true], [dropped, true], [parent], [child], [keepOpenDone, true]), []);
  assert.equal(isKeepOpen(keepOpenDone.fields), true);
  assert.equal(isKeepOpen({ "keep-open": "true" }), true);
  assert.equal(isKeepOpen({ "keep-open": "false" }), false);
  assert.equal(isKeepOpen({}), false);
});

test("check reports each broken rule", () => {
  const cases = [
    [[task("Z1")], /group Z/],
    [[{ ...task("F1"), fields: { ...task("F1").fields, section: "x" } }], /unknown field "section"/],
    [[done("F1")], /belongs in docs\/tasks\/0-archive/],
    [[task("F1"), true], /move it out of 0-archive/],
    [[done("F1", { done: "" }), true], /done date/],
    [[{ ...done("F1"), body: "" }, true], /## 提交/],
    [[task("F1", { status: "不做" }), true], /reason/],
    [[task("F1", { owner: "s" })], /待做 with an owner/],
    [[task("F1", { status: "进行中" })], /without an owner/],
    [[task("F1", { depends: ["F9"] })], /unknown task F9/],
    [[task("F1", { needs: "me" })], /needs "me"/],
    [[task("F1", { issue: "#13" })], /issue/],
    [[task("F1", { "keep-open": "false" })], /keep-open/],
    [[task("F1", {}, "开头的字")], /above the first heading/],
    [[task("F1", {}, "## 说明\n\n任务 F1")], /repeating the title/],
    [[task("F1", {}, "## 交接\n\n- a\n\n## 说明\n\nb")], /out of order/],
    [[task("F1", {}, "## 想法\n\nb")], /not one of/],
    [[task("F1", {}, "## 说明\n\n[a](architecture/x.md)")], /relative link/],
  ];
  for (const [entry, pattern] of cases) {
    const found = problems(entry);
    assert.ok(found.some((problem) => pattern.test(problem)), `${pattern} in ${JSON.stringify(found)}`);
  }
  assert.ok(problems([task("F1")], [done("F1"), true]).some((problem) => /used twice/.test(problem)));
});

test("check reads the group folders of both trees and the README of a repo", () => {
  const root = mkdtempSync(path.join(tmpdir(), "tasks-"));
  for (const dir of ["docs/tasks/F", "docs/tasks/0-archive/A"]) mkdirSync(path.join(root, dir), { recursive: true });
  writeFileSync(path.join(root, "docs/tasks/README.md"), README);
  writeFileSync(path.join(root, "docs/tasks/F/F1.md"), TEXT);
  writeFileSync(path.join(root, "docs/tasks/0-archive/A/A1.md"), formatTask(done("A1")));
  assert.deepEqual(checkTasks(root), []);
  writeFileSync(path.join(root, "docs/tasks/F/F2.md"), "oops");
  assert.deepEqual(checkTasks(root), ["docs/tasks/F/F2.md: missing the --- front matter block"]);
  writeFileSync(path.join(root, "docs/tasks/F/F2.md"), formatTask(task("A2")));
  assert.ok(checkTasks(root).some((problem) => /A2 .*file name|belongs in the A\/ folder/.test(problem)));
  writeFileSync(path.join(root, "docs/tasks/F/F2.md"), formatTask(task("F2")));
  writeFileSync(path.join(root, "docs/tasks/F3.md"), formatTask(task("F3")));
  assert.deepEqual(checkTasks(root), ["docs/tasks/F3.md: belongs in the F/ folder of docs/tasks"]);
});

const stale = (t) => (t.fields.owner === "gone" ? "认领后超过 24 小时没有动静" : null);

test("the board lists the user's tasks first, then groups in order, with children under their parent", () => {
  const tasks = [
    task("F1", { status: "进行中", owner: "s", host: "pc" }),
    task("F3", { status: "进行中" }),
    task("F3.1", { parent: "F3", depends: ["F1"] }),
    done("F3.2", { parent: "F3" }),
    task("A6", { needs: "user", issue: "13" }),
    task("A7", {}, "## 交接\n\n- 下一步"),
    done("A1"),
  ];
  const lines = boardLines(tasks, { groups: GROUPS, stale });
  const ids = lines.map((line) => line.trim().split(/\s+/)[0]).filter((word) => /^[A-Z][0-9]/.test(word));
  assert.deepEqual(ids, ["A6", "A7", "F1", "F3", "F3.1"], "closed tasks are left out; F3.1 nests under F3");
  const text = lines.join("\n");
  assert.match(text, /## 需要你（1）[\s\S]*A6 +待做 · 需要你本人 · #13/);
  assert.match(text, /## A Agent 会话定位[\s\S]*A7 +待做 · 有交接/);
  assert.match(text, /F3 +进行中 · 子任务 1\/2/);
  assert.match(text, /\n {4}F3\.1 +待做 · 等 F1/);
  assert.ok(boardLines(tasks, { groups: GROUPS, stale, all: true }).join("\n").includes("A1"));
  const rows = jsonRows(tasks, { stale });
  assert.deepEqual(rows.find((row) => row.id === "F3.1").blockedBy, ["F1"]);
  assert.equal(rows.find((row) => row.id === "A6").needsUser, true);
});

test("next offers what an agent can claim, and stale claims to take over", () => {
  const tasks = [
    task("F2"),
    task("A3"),
    task("A6", { needs: "user" }),
    task("F3", { depends: ["F2"] }),
    task("F4"),
    task("F4.1", { parent: "F4" }),
    task("F5", { status: "进行中", owner: "gone", host: "mac" }),
  ];
  assert.deepEqual(claimable(tasks, GROUPS).map((t) => t.fields.id), ["A3", "F2", "F4.1"]);
  const text = nextLines(tasks, { groups: GROUPS, stale }).join("\n");
  assert.match(text, /task:claim A3/);
  assert.match(text, /F5 +gone：认领后超过 24 小时没有动静/);
});

test("show lists the parent, children, dependencies, dependents and linked files", () => {
  const parent = task("F3", { status: "进行中" }, "## 说明\n\n见 [a](/docs/a.md) 和 [b](/docs/b.md#x)");
  const tasks = [parent, task("F3.1", { parent: "F3" }), task("F4", { depends: ["F3"] })];
  const text = relationLines(parent, tasks, { exists: (link) => link === "docs/a.md" }).join("\n");
  assert.match(text, /子任务（0\/1 已结束）/);
  assert.match(text, /依赖它的任务：\n {2}F4/);
  assert.match(text, /docs\/a\.md\n {2}docs\/b\.md（不存在）/);
});

test("commit entries are a subject in backticks or a hash", () => {
  assert.deepEqual(commitRef("`feat(a): b, c` 等 2 个"), { subject: "feat(a): b, c" });
  assert.deepEqual(commitRef("`abc1234`"), { hash: "abc1234" });
  assert.deepEqual(commitRef("abc1234 的后半"), { hash: "abc1234" });
  assert.equal(commitRef("同 B6.1.1"), null);
});

test("a landing that marks tasks done must name commits that exist", () => {
  const facts = {
    changed: new Set(["F1", "F2", "F3", "F4", "F5"]),
    landing: ["feat(x): y"],
    history: ["fix(old): z"],
    commitExists: (hash) => hash === "abc1234",
    wasDone: (id) => id === "F5",
  };
  const tasks = [
    done("F1"),
    done("F2", {}, "`fix(old): z`"),
    done("F3", {}, "`feat(typo): y`"),
    done("F4", {}, "deadbee"),
    done("F5", {}, "没有提交号"),
    done("F6", {}, "没有提交号"),
  ];
  const found = doneProblems(tasks, facts);
  assert.equal(found.length, 2, found.join("\n"));
  assert.match(found[0], /F3 .*feat\(typo\): y/);
  assert.match(found[1], /F4 .*deadbee/);
  assert.match(doneProblems([done("F1", {}, "同 F0")], facts)[0], /没有提交标题/);
});

test("placeholder tasks are excluded from claimable and rejected by landing checks", () => {
  const placeholder = placeholderTask("F9");
  const real = task("F10");
  assert.deepEqual(claimable([placeholder, real], GROUPS).map((t) => t.fields.id), ["F10"]);
  const problems = placeholderProblems([placeholder, real], new Set(["F9", "F10"]));
  assert.equal(problems.length, 1);
  assert.match(problems[0], /F9.*占位文件/);
});

test("parseArgs treats --commit as a boolean flag except for done where it collects commit subjects", () => {
  assert.deepEqual(parseArgs(["F1", "--as", "s"], "claim"), { _: ["F1"], commit: false, as: "s" });
  assert.deepEqual(parseArgs(["--commit", "F1", "--as", "s"], "claim"), { _: ["F1"], commit: true, as: "s" });
  assert.deepEqual(parseArgs(["F1", "下一步", "--commit"], "note"), { _: ["F1", "下一步"], commit: true });
  assert.deepEqual(parseArgs(["F1", "--commit", "feat: a", "--commit", "fix: b"], "done"), { _: ["F1"], commit: ["feat: a", "fix: b"] });
  assert.deepEqual(parseArgs(["F1", "--no-labels", "--title", "新任务"], "add"), { _: ["F1"], commit: false, "no-labels": true, title: "新任务" });
});

test("claim, add --claim and note skip standalone commits by default and commit only when --commit is passed", () => {
  const root = mkdtempSync(path.join(tmpdir(), "tasks-cli-"));
  try {
    const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", stdio: "pipe" }).trim();
    const cli = (...args) => execFileSync(process.execPath, [TASKS_SCRIPT, ...args], { cwd: root, encoding: "utf8", stdio: "pipe" });
    git("init", "-q", "-b", "main");
    git("config", "user.email", "t@t");
    git("config", "user.name", "t");
    git("config", "fuyu.machine", "test-host");
    mkdirSync(path.join(root, "docs/tasks/F"), { recursive: true });
    writeFileSync(path.join(root, "docs/tasks/README.md"), README);
    writeFileSync(path.join(root, "docs/tasks/F/F1.md"), formatTask(task("F1")));
    writeFileSync(path.join(root, "docs/tasks/F/F2.md"), formatTask(task("F2")));
    git("add", ".");
    git("commit", "-qm", "init");

    const claimOut = cli("claim", "F1", "--as", "s", "--scope", "scripts/");
    assert.match(claimOut, /未单独提交/);
    assert.equal(git("rev-list", "--count", "HEAD"), "1");
    assert.equal(parseTask(readFileSync(path.join(root, "docs/tasks/F/F1.md"), "utf8")).fields.status, "进行中");

    const noteOut = cli("note", "F1", "做到一半");
    assert.match(noteOut, /未单独提交/);
    assert.equal(git("rev-list", "--count", "HEAD"), "1");
    assert.match(readFileSync(path.join(root, "docs/tasks/F/F1.md"), "utf8"), /做到一半/);

    cli("note", "F1", "需要跨机交接", "--commit");
    assert.equal(git("rev-list", "--count", "HEAD"), "2");
    assert.equal(git("log", "-1", "--format=%s"), "docs(tasks): s notes F1");

    cli("claim", "F2", "--as", "s", "--commit");
    assert.equal(git("rev-list", "--count", "HEAD"), "3");
    assert.equal(git("log", "-1", "--format=%s"), "docs(tasks): s takes F2");

    cli("add", "F3", "--title", "新任务", "--claim", "--as", "s");
    assert.equal(git("rev-list", "--count", "HEAD"), "3");
    assert.equal(parseTask(readFileSync(path.join(root, "docs/tasks/F/F3.md"), "utf8")).fields.owner, "s");

    cli("add", "F4", "--title", "显式单提", "--claim", "--as", "s", "--commit");
    assert.equal(git("rev-list", "--count", "HEAD"), "4");
    assert.equal(git("log", "-1", "--format=%s"), "docs(tasks): s adds and takes F4");

    cli("done", "F1", "--commit", "feat(tasks): finish F1");
    assert.equal(existsSync(path.join(root, "docs/tasks/0-archive/F/F1.md")), true);
    assert.match(readFileSync(path.join(root, "docs/tasks/0-archive/F/F1.md"), "utf8"), /`feat\(tasks\): finish F1`/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("tasks add --body avoids duplicating ## 说明 when the body already starts with a section heading", () => {
  const root = mkdtempSync(path.join(tmpdir(), "tasks-body-"));
  try {
    const env = { ...process.env, GH_CONFIG_DIR: path.join(root, ".gh-empty"), GH_TOKEN: "", GITHUB_TOKEN: "" };
    const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", stdio: "pipe" }).trim();
    const cli = (...args) => execFileSync(process.execPath, [TASKS_SCRIPT, ...args], { cwd: root, env, encoding: "utf8", stdio: "pipe" });
    git("init", "-q", "-b", "main");
    git("config", "user.email", "t@t");
    git("config", "user.name", "t");
    mkdirSync(path.join(root, "docs/tasks/F"), { recursive: true });
    writeFileSync(path.join(root, "docs/tasks/README.md"), README);
    git("add", ".");
    git("commit", "-qm", "init");

    cli("add", "F1", "--title", "普通正文", "--body", "第一段内容", "--no-labels");
    assert.equal(parseTask(readFileSync(path.join(root, "docs/tasks/F/F1.md"), "utf8")).body, "## 说明\n\n第一段内容");

    cli("add", "F2", "--title", "自带说明标题", "--body", "\r\n## 说明\r\n\r\n已有标题\r\n\r\n## 验收\r\n\r\n- [ ] 过测试\r\n", "--no-labels");
    const f2 = readFileSync(path.join(root, "docs/tasks/F/F2.md"), "utf8");
    assert.equal((f2.match(/^## 说明$/gm) ?? []).length, 1);
    assert.equal(parseTask(f2).body, "## 说明\n\n已有标题\n\n## 验收\n\n- [ ] 过测试");

    cli("add", "F3", "--title", "仅给验收", "--body", "## 验收\n\n- [ ] 过测试", "--no-labels");
    assert.equal(parseTask(readFileSync(path.join(root, "docs/tasks/F/F3.md"), "utf8")).body, "## 验收\n\n- [ ] 过测试");

    assert.equal(formatAddBody(""), "");
    assert.equal(formatAddBody("   \n  "), "");
    assert.equal(formatAddBody("### 细节\n\n内容"), "## 说明\n\n### 细节\n\n内容");
    assert.equal(formatAddBody("## 说明（背景）\n\n内容"), "## 说明（背景）\n\n内容");

    assert.deepEqual(checkTasks(root), []);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
