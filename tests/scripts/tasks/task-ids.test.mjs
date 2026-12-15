import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { isPlaceholderTask, parseTask } from "../../../scripts/tasks/taskFile.mjs";
import { idsInPaths, idsInTitles, nextId, parseAddTarget, recentClosedSince, reserveNextId, runGit, usedIds, verifyIssueTitleId } from "../../../scripts/tasks/taskIds.mjs";
import { checkTasks } from "../../../scripts/tasks/taskRepo.mjs";

const execFileAsync = promisify(execFile);
const TASKS_SCRIPT = fileURLToPath(new URL("../../../scripts/tasks/tasks.mjs", import.meta.url));
const README = "# 任务\n\n## 分组\n\n| 分组 | 名称 | 放什么 |\n|---|---|---|\n| B | 扩展 | x |\n| C | 功能 | y |\n| D | 质量 | z |\n| F | 协作 | w |\n";

const task = (id) => `---\nid: ${id}\ntitle: t ${id}\nstatus: 待做\n---\n\n## 说明\n\nx\n`;

function repo(dir) {
  const run = (...args) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd: dir, stdio: "pipe" });
  const write = (id) => {
    mkdirSync(path.join(dir, "docs/tasks", id[0]), { recursive: true });
    writeFileSync(path.join(dir, "docs/tasks", id[0], `${id}.md`), task(id));
  };
  return { run, write };
}

function machines() {
  const base = mkdtempSync(path.join(os.tmpdir(), "task-ids-"));
  const origin = path.join(base, "origin.git");
  const other = path.join(base, "other");
  const here = path.join(base, "here");
  execFileSync("git", ["init", "-q", "--bare", "-b", "main", origin]);
  execFileSync("git", ["clone", "-q", origin, other], { stdio: "pipe" });
  const them = repo(other);
  them.run("symbolic-ref", "HEAD", "refs/heads/main");
  them.write("B3");
  them.run("add", ".");
  them.run("commit", "-qm", "B3");
  them.run("push", "-q", "origin", "main");
  execFileSync("git", ["clone", "-q", origin, here], { stdio: "pipe" });
  repo(here).write("B4");
  them.write("B7");
  them.write("B6.2.3");
  them.run("add", ".");
  them.run("commit", "-qm", "B7");
  them.run("push", "-q", "origin", "HEAD:land/other-machine");
  return { base, here, other };
}

const noIssues = async () => [];

test("ids are read from task paths and from [X1] in issue titles, skipping the issue being filed", () => {
  assert.deepEqual(idsInPaths("docs/tasks/README.md\r\ndocs/tasks/B/B6.md\ndocs/tasks/0-archive/C/C9b.md\ndocs/tasks/B/B6.2.7.md\n"), ["B6", "C9b", "B6.2.7"]);
  const issues = [{ number: 5, title: "[B62] x" }, { number: 6, title: "no id [later]" }, { number: 7, title: "[F56] y" }];
  assert.deepEqual(idsInTitles(issues, 7), [{ id: "B62", where: "#5" }]);
});

test("the next id is one past the largest seen, per group or per parent", () => {
  const used = new Map(["B6", "B62", "B6.2.7", "B6.2.10", "B6.2.10.1", "C9b"].map((id) => [id, "本地"]));
  assert.equal(nextId("B", used), "B63");
  assert.equal(nextId("B6.2", used), "B6.2.11");
  assert.equal(nextId("C", used), "C10");
  assert.equal(nextId("G", used), "G1");
});

test("ids pushed to a land branch on the other machine count as used", async () => {
  const { base, here } = machines();
  try {
    const warnings = [];
    const used = await usedIds(here, { gh: noIssues, warn: (line) => warnings.push(line) });
    assert.deepEqual(warnings, []);
    assert.equal(used.get("B4"), "本地");
    assert.equal(used.get("B3"), "本地");
    assert.equal(used.get("B7"), "origin/land/other-machine");
    assert.equal(nextId("B", used), "B8");
    assert.equal(nextId("B6.2", used), "B6.2.4");
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test("ids in issue titles count as used, so a task not pushed yet still blocks its number", async () => {
  const { base, here } = machines();
  try {
    const calls = [];
    const gh = async (args) => {
      calls.push(args.join(" "));
      return args.includes("open") ? [{ number: 690, title: "[B12] other machine" }] : [{ number: 600, title: "[B9] closed" }];
    };
    const used = await usedIds(here, { gh, warn: () => {}, now: new Date("2026-12-07T00:00:00Z") });
    assert.equal(used.get("B12"), "#690");
    assert.equal(used.get("B9"), "#600");
    assert.equal(nextId("B", used), "B13");
    assert.equal(recentClosedSince(new Date("2026-12-07T00:00:00Z")), "2026-11-07");
    assert.ok(calls.some((call) => call.includes("--state closed --search closed:>=2026-11-07 --limit 1000")));
    const skipping = await usedIds(here, { gh, warn: () => {}, skipIssue: 690, now: new Date("2026-12-07T00:00:00Z") });
    assert.equal(skipping.has("B12"), false);
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test("a failed fetch or gh only warns and falls back to what is already here", async () => {
  const { base, here } = machines();
  try {
    const warnings = [];
    const git = async (root, args) => {
      if (args[0] === "fetch") throw Object.assign(new Error("fetch"), { stderr: "fatal: unable to access origin\n" });
      return runGit(root, args);
    };
    const gh = async () => {
      throw Object.assign(new Error("gh"), { killed: true });
    };
    const used = await usedIds(here, { git, gh, warn: (line) => warnings.push(line) });
    assert.equal(warnings.length, 2);
    assert.match(warnings[0], /git fetch 失败（fatal: unable to access origin）/);
    assert.match(warnings[1], /GitHub issue（超时）/);
    assert.equal(used.has("B7"), false);
    assert.equal(nextId("B", used), "B5");
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test("single-branch clones fetch origin/main, origin/land/*-main, origin/try/* and open land/* PR heads", async () => {
  const { base, here, other } = machines();
  try {
    repo(here).run("config", "remote.origin.fetch", "+refs/heads/main:refs/remotes/origin/main");
    const them = repo(other);
    them.write("C230");
    them.run("add", ".");
    them.run("commit", "-qm", "C230");
    them.run("push", "-q", "origin", "main");
    them.write("C231");
    them.run("add", ".");
    them.run("commit", "-qm", "C231");
    them.run("push", "-q", "origin", "HEAD:land/TixXin/win-main");
    them.write("C232");
    them.run("add", ".");
    them.run("commit", "-qm", "C232");
    them.run("push", "-q", "origin", "HEAD:land/TixXin/win-main-upto-c232");
    them.write("C233");
    them.run("add", ".");
    them.run("commit", "-qm", "C233");
    them.run("push", "-q", "origin", "HEAD:try/TixXin/win-main");
    const used = await usedIds(here, { gh: noIssues, warn: () => {} });
    assert.equal(used.get("C230"), "origin/main");
    assert.equal(used.get("C231"), "origin/land/TixXin/win-main");
    assert.equal(used.get("C232"), "origin/land/TixXin/win-main-upto-c232");
    assert.equal(used.get("C233"), "origin/try/TixXin/win-main");
    assert.equal(nextId("C", used), "C234");

    them.write("C234");
    them.run("add", ".");
    them.run("commit", "-qm", "C234");
    them.run("push", "-q", "origin", "HEAD:land/TixXin/late-pr");
    let bulkSkipped = false;
    const git = async (root, args) => {
      if (args[0] === "fetch" && args.includes("--prune") && !bulkSkipped) {
        bulkSkipped = true;
        return "";
      }
      return runGit(root, args);
    };
    const gh = async (args) => {
      if (args[0] === "pr") return [{ number: 1690, title: "late land", headRefName: "land/TixXin/late-pr" }];
      return [];
    };
    const usedLate = await usedIds(here, { git, gh, warn: () => {} });
    assert.equal(usedLate.get("C234"), "origin/land/TixXin/late-pr");
    assert.equal(nextId("C", usedLate), "C235");
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test("reserveNextId uses O_EXCL to skip files created concurrently and writes a check-valid placeholder", () => {
  const base = mkdtempSync(path.join(os.tmpdir(), "task-reserve-"));
  try {
    mkdirSync(path.join(base, "docs/tasks/D"), { recursive: true });
    mkdirSync(path.join(base, "docs/tasks/0-archive/D"), { recursive: true });
    writeFileSync(path.join(base, "docs/tasks/README.md"), README);
    writeFileSync(path.join(base, "docs/tasks/D/D170.md"), task("D170"));
    writeFileSync(path.join(base, "docs/tasks/0-archive/D/D171.md"), "---\nid: D171\ntitle: done\nstatus: 已完成\ndone: 2026-12-07\n---\n\n## 提交\n\n- `fix(x): y`\n");
    const staleUsed = new Map([["D169", "本地"]]);
    const reserved = reserveNextId(base, "D", staleUsed);
    assert.equal(reserved.id, "D172");
    assert.equal(reserved.file, "docs/tasks/D/D172.md");
    const parsed = parseTask(readFileSync(path.join(base, reserved.file), "utf8"));
    assert.equal(isPlaceholderTask(parsed), true);
    assert.deepEqual(checkTasks(base), []);
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test("concurrent tasks id CLI calls reserve distinct IDs and tasks add upgrades placeholders safely", async () => {
  const base = mkdtempSync(path.join(os.tmpdir(), "task-cli-id-"));
  try {
    const r = repo(base);
    r.run("init", "-q", "-b", "main");
    mkdirSync(path.join(base, "docs/tasks"), { recursive: true });
    writeFileSync(path.join(base, "docs/tasks/README.md"), README);
    r.run("add", ".");
    r.run("commit", "-qm", "init");

    const env = {
      ...process.env,
      GH_CONFIG_DIR: path.join(base, ".gh-empty"),
      GH_TOKEN: "",
      GITHUB_TOKEN: "",
      PATH: `${path.dirname(process.execPath)}${path.delimiter}${process.env.PATH ?? ""}`,
    };
    const runCli = (args) => execFileAsync(process.execPath, [TASKS_SCRIPT, ...args], { cwd: base, env, encoding: "utf8" });

    const results = await Promise.all([
      runCli(["id", "D"]),
      runCli(["id", "D"]),
      runCli(["id", "D"]),
      runCli(["id", "D"]),
    ]);
    const picked = results.map((res) => res.stdout.trim()).sort();
    assert.deepEqual(picked, ["D1", "D2", "D3", "D4"]);
    for (const id of picked) {
      const file = path.join(base, "docs/tasks/D", `${id}.md`);
      assert.equal(existsSync(file), true);
      assert.equal(isPlaceholderTask(parseTask(readFileSync(file, "utf8"))), true);
    }

    await assert.rejects(() => runCli(["claim", "D1", "--as", "s", "--no-commit"]), /占位文件/);
    await runCli(["add", "D1", "--title", "真实任务", "--no-commit"]);
    const upgraded = parseTask(readFileSync(path.join(base, "docs/tasks/D/D1.md"), "utf8"));
    assert.equal(upgraded.fields.title, "真实任务");
    assert.equal(isPlaceholderTask(upgraded), false);
    await assert.rejects(() => runCli(["add", "D1", "--title", "重复", "--no-commit"]), /已经存在/);

    await runCli(["add", "D", "--title", "自动挑号", "--no-commit"]);
    assert.equal(existsSync(path.join(base, "docs/tasks/D/D5.md")), true);
    assert.deepEqual(checkTasks(base), []);
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test("verifyIssueTitleId enforces matching [id] in issue titles, warns on untagged external issues, and tolerates gh errors", async () => {
  const warnings = [];
  const viewOf = (title) => async (args) => {
    assert.deepEqual(args, ["issue", "view", "1689", "--json", "number,title"]);
    return { number: 1689, title };
  };

  await verifyIssueTitleId("F81", 1689, { gh: viewOf("[F81] 跨机防撞"), warn: (line) => warnings.push(line) });
  assert.deepEqual(warnings, []);

  await verifyIssueTitleId("F81", 1689, { gh: viewOf("[F81] [群反馈] 标题里多个标"), warn: (line) => warnings.push(line) });
  assert.deepEqual(warnings, []);

  await assert.rejects(
    () => verifyIssueTitleId("F81", 1689, { gh: viewOf("[F80] 另一个任务"), warn: (line) => warnings.push(line) }),
    /issue #1689 的标题编号是 \[F80\]，和要建的 F81 不一致/,
  );

  await verifyIssueTitleId("F81", 1689, { gh: viewOf("[群反馈] 外部反馈无编号"), warn: (line) => warnings.push(line) });
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /issue #1689 标题里没有 \[F81\]/);

  const ghDown = async () => {
    throw Object.assign(new Error("no gh"), { code: "ENOENT" });
  };
  await verifyIssueTitleId("F81", 1689, { gh: ghDown, warn: (line) => warnings.push(line) });
  assert.equal(warnings.length, 2);
  assert.match(warnings[1], /读不到 issue #1689 标题（找不到命令），跳过编号一致性校验/);
});

test("tasks add <parent>.next picks the next unused child id including archived tasks and sets parent", async () => {
  const base = mkdtempSync(path.join(os.tmpdir(), "task-cli-next-"));
  try {
    const r = repo(base);
    r.run("init", "-q", "-b", "main");
    mkdirSync(path.join(base, "docs/tasks/B"), { recursive: true });
    mkdirSync(path.join(base, "docs/tasks/0-archive/B"), { recursive: true });
    writeFileSync(path.join(base, "docs/tasks/README.md"), README);
    writeFileSync(path.join(base, "docs/tasks/B/B6.md"), task("B6"));
    writeFileSync(path.join(base, "docs/tasks/B/B6.2.md"), "---\nid: B6.2\ntitle: 父任务\nstatus: 进行中\nparent: B6\n---\n");
    writeFileSync(path.join(base, "docs/tasks/B/B6.2.1.md"), "---\nid: B6.2.1\ntitle: 子一\nstatus: 待做\nparent: B6.2\n---\n");
    writeFileSync(path.join(base, "docs/tasks/0-archive/B/B6.2.2.md"), "---\nid: B6.2.2\ntitle: 已归档子二\nstatus: 已完成\nparent: B6.2\ndone: 2026-12-15\n---\n\n## 提交\n\n- `fix(b): done`\n");
    r.run("add", ".");
    r.run("commit", "-qm", "init");

    const env = {
      ...process.env,
      GH_CONFIG_DIR: path.join(base, ".gh-empty"),
      GH_TOKEN: "",
      GITHUB_TOKEN: "",
      PATH: `${path.dirname(process.execPath)}${path.delimiter}${process.env.PATH ?? ""}`,
    };
    const runCli = (args) => execFileAsync(process.execPath, [TASKS_SCRIPT, ...args], { cwd: base, env, encoding: "utf8" });

    const out = await runCli(["add", "B6.2.next", "--title", "自动子三", "--no-labels"]);
    assert.match(out.stdout, /docs\/tasks\/B\/B6\.2\.3\.md/);
    const created = parseTask(readFileSync(path.join(base, "docs/tasks/B/B6.2.3.md"), "utf8"));
    assert.equal(created.fields.id, "B6.2.3");
    assert.equal(created.fields.parent, "B6.2");

    const concurrent = await Promise.all([
      runCli(["add", "B6.2.next", "--title", "并发一", "--parent", "B6.2", "--no-labels"]),
      runCli(["add", "B6.2.next", "--title", "并发二", "--no-labels"]),
    ]);
    const files = concurrent.map((res) => /docs\/tasks\/B\/(B6\.2\.\d+)\.md/.exec(res.stdout)?.[1]).sort();
    assert.deepEqual(files, ["B6.2.4", "B6.2.5"]);

    await assert.rejects(() => runCli(["add", "B6.2.1", "--title", "重复子任务", "--no-labels"]), /已经存在.*B6\.2\.next/);
    await assert.rejects(() => runCli(["add", "B99.next", "--title", "无父", "--no-labels"]), /没有父任务 B99/);
    await assert.rejects(() => runCli(["add", "B6.2.next", "--parent", "B6", "--title", "父冲突", "--no-labels"]), /和 --parent B6 不一致/);
    assert.deepEqual(parseAddTarget("E"), { mode: "group", prefix: "E" });
    assert.deepEqual(parseAddTarget("E113.19.next"), { mode: "child", prefix: "E113.19" });
    assert.deepEqual(parseAddTarget("E113.19.38"), { mode: "exact", id: "E113.19.38" });
    assert.equal(parseAddTarget("E.next"), null);
    assert.equal(parseAddTarget(".next"), null);
    assert.deepEqual(checkTasks(base), []);
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});
