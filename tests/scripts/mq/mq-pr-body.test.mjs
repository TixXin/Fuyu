import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import {
  closingIssues,
  extractClosingIssuesFromChanges,
  isKeepOpenTask,
  parseIssueNumber,
  parseTaskFrontmatter,
} from "../../../scripts/mq/closingIssues.mjs";
import { prText } from "../../../scripts/mq/github.mjs";
import { land } from "../../../scripts/mq/land.mjs";
import {
  appendClosesToPrBody,
  areas,
  missingCloses,
  skeletonBody,
  stripClosesFromPrBody,
  taskIds,
  unwrap,
  writtenBody,
} from "../../../scripts/mq/prBody.mjs";

test("hard-wrapped commit text is joined back into paragraphs and list items, code fences stay as written", () => {
  const body = [
    "The last names that users touch:",
    "",
    "- QQ repair backs up to the data folder",
    "  (not the install folder) instead of FocuSD.",
    "- Signing keys: one helper",
    "  picks the folder.",
    "",
    "```",
    "pnpm verify",
    "  indented",
    "```",
    "Verified on",
    "Windows.",
  ].join("\r\n");
  assert.equal(unwrap(body), [
    "The last names that users touch:",
    "",
    "- QQ repair backs up to the data folder (not the install folder) instead of FocuSD.",
    "- Signing keys: one helper picks the folder.",
    "",
    "```",
    "pnpm verify",
    "  indented",
    "```",
    "Verified on Windows.",
  ].join("\n"));
  assert.equal(unwrap("## Heading\nline one\nline two"), "## Heading\nline one line two");
});

test("tasks touched by the lane and the areas it changed are read from the file list", () => {
  const files = ["docs/tasks/0-archive/D/D31.md", "docs/tasks/F/F31.md", "docs/tasks/README.md", "scripts/mq/land.mjs", "scripts/mq/prBody.mjs", "tests/scripts/mq.test.mjs", "package.json"];
  assert.deepEqual(taskIds(files), ["D31", "F31"]);
  assert.deepEqual(areas(files), ["`docs/tasks/`（3）", "`package.json`", "`scripts/mq/`（2）", "`tests/scripts/`"]);
});

test("without a written body the PR gets a Chinese skeleton, the English commit notes folded away", () => {
  const body = skeletonBody({
    commits: [{ subject: "fix(a): one", body: "Because it\nbroke.\n" }, { subject: "docs: two", body: "" }],
    files: ["scripts/a.mjs", "docs/tasks/D/D9.md"],
    branch: "lane/3",
  });
  assert.equal(body, [
    "## 改了什么",
    "",
    "> land 时没有给中文说明（`pnpm mq:land --yes --body <文件>`），下面是从提交自动生成的。",
    "",
    "- `fix(a): one`",
    "- `docs: two`",
    "",
    "## 范围",
    "",
    "`docs/tasks/`、`scripts/`",
    "",
    "## 关联",
    "",
    "任务 D9",
    "",
    "<details><summary>提交说明（英文）</summary>",
    "",
    "### fix(a): one",
    "",
    "Because it broke.",
    "",
    "</details>",
    "",
    "---",
    "由 `pnpm mq:land` 从 `lane/3` 开出，CI 通过后自动合入。",
  ].join("\n"));
});

test("a written body is kept as given, with the land footer under a rule", () => {
  assert.equal(writtenBody("\r\n## 改了什么\r\n\r\n- 一\r\n\r\n", "lane/1"), "## 改了什么\n\n- 一\n\n---\n由 `pnpm mq:land` 从 `lane/1` 开出，CI 通过后自动合入。");
});

test("writtenBody, skeletonBody, prText and appendClosesToPrBody append deduplicated Closes lines before the land footer", () => {
  const written = writtenBody("## 改了什么\n\n- 修好了 Fixes #1737\n", "main", [1800, 1737, 173, 1800]);
  assert.equal(written, [
    "## 改了什么",
    "",
    "- 修好了 Fixes #1737",
    "",
    "Closes #173",
    "Closes #1800",
    "",
    "---",
    "由 `pnpm mq:land` 从 `main` 开出，CI 通过后自动合入。",
  ].join("\n"));

  const skeleton = skeletonBody({
    commits: [{ subject: "fix(a): done", body: "resolves #55\n" }],
    files: ["docs/tasks/0-archive/D/D184.md"],
    branch: "main",
    closes: [1737, 55, 12],
  });
  assert.match(skeleton, /<\/details>\n\nCloses #12\nCloses #1737\n\n---\n由 `pnpm mq:land`/);
  assert.doesNotMatch(skeleton, /Closes #55/);

  assert.deepEqual(missingCloses("Fixes #17\ncloses #1730", [17, 173, 1730, 1737]), [173, 1737]);

  const viaPrText = prText([{ subject: "feat: one", body: "" }], "main", { body: "## 说明\n\n- 一", closes: [99] });
  assert.match(viaPrText.body, /\n\nCloses #99\n\n---\n由 `pnpm mq:land`/);

  const appendedOnce = appendClosesToPrBody(writtenBody("## 改了什么\n\n- 首批", "main"), [1700]);
  assert.equal(appendedOnce, "## 改了什么\n\n- 首批\n\nCloses #1700\n\n---\n由 `pnpm mq:land` 从 `main` 开出，CI 通过后自动合入。");
  const appendedTwice = appendClosesToPrBody(appendedOnce, [1700, 1737]);
  assert.equal(appendedTwice, "## 改了什么\n\n- 首批\n\nCloses #1700\nCloses #1737\n\n---\n由 `pnpm mq:land` 从 `main` 开出，CI 通过后自动合入。");
  assert.equal(appendClosesToPrBody(appendedTwice, [1700, 1737]), appendedTwice);

  assert.equal(
    stripClosesFromPrBody(appendedTwice, [1737]),
    "## 改了什么\n\n- 首批\n\nCloses #1700\n\n---\n由 `pnpm mq:land` 从 `main` 开出，CI 通过后自动合入。",
  );
  assert.equal(
    stripClosesFromPrBody(appendedOnce, [1700]),
    "## 改了什么\n\n- 首批\n\n---\n由 `pnpm mq:land` 从 `main` 开出，CI 通过后自动合入。",
  );
  assert.equal(stripClosesFromPrBody(appendedOnce, [9999]), appendedOnce);
});

test("task frontmatter and change scanning extract issues only for newly archived or newly completed tasks", () => {
  assert.deepEqual(parseTaskFrontmatter("---\nid: D184\nstatus: 已完成\nissue: 1737\n---\n"), { id: "D184", status: "已完成", issue: "1737" });
  assert.equal(parseIssueNumber("1737"), 1737);
  assert.equal(parseIssueNumber("0"), null);
  assert.equal(parseIssueNumber("-5"), null);
  assert.equal(parseIssueNumber("#1737"), null);
  assert.equal(parseIssueNumber(""), null);

  const baseFiles = {
    "docs/tasks/D/D10.md": "---\nid: D10\nstatus: 进行中\nissue: 1010\n---\n",
    "docs/tasks/D/D11.md": "---\nid: D11\nstatus: 已完成\nissue: 1011\n---\n",
    "docs/tasks/D/D12.md": "---\nid: D12\nstatus: 进行中\nissue: 1012\n---\n",
    "docs/tasks/0-archive/D/D13.md": "---\nid: D13\nstatus: 已完成\nissue: 1013\n---\n",
  };
  const headFiles = {
    "docs/tasks/0-archive/D/D184.md": "---\nid: D184\nstatus: 已完成\nissue: 1737\n---\n",
    "docs/tasks/0-archive/C/C9.md": "---\nid: C9\nstatus: 已完成\nissue: invalid\n---\n",
    "docs/tasks/D/D10.md": "---\nid: D10\nstatus: 完成\nissue: 1010\n---\n",
    "docs/tasks/D/D11.md": "---\nid: D11\nstatus: 已完成\nissue: 1011\n---\n",
    "docs/tasks/D/D12.md": "---\nid: D12\nstatus: 待用户确认\nissue: 1012\n---\n",
    "docs/tasks/D/D14.md": "---\nid: D14\nstatus: 等真机验收\nissue: 1014\n---\n",
    "docs/tasks/D/D15.md": "---\nid: D15\nstatus: 已完成\nissue: 500\n---\n",
    "docs/tasks/0-archive/D/D16.md": "---\nid: D16\nstatus: 已完成\nissue: 1016\nkeep-open: 等真机验证\n---\n",
    "docs/tasks/0-archive/D/D17.md": "---\nid: D17\nstatus: 已完成\nissue: 1017\n---\n",
    "docs/tasks/0-archive/D/D18.md": "---\nid: D18\nstatus: 已完成\nissue: 1017\nkeep-open: true\n---\n",
    "docs/tasks/0-archive/D/D13.md": "---\nid: D13\nstatus: 已完成\nissue: 1013\n---\nupdated typo\n",
  };
  const changes = [
    { status: "A", path: "docs/tasks/0-archive/D/D184.md" },
    { status: "A", path: "docs/tasks/0-archive/C/C9.md" },
    { status: "M", path: "docs/tasks/D/D10.md" },
    { status: "M", path: "docs/tasks/D/D11.md" },
    { status: "M", path: "docs/tasks/D/D12.md" },
    { status: "A", path: "docs/tasks/D/D14.md" },
    { status: "A", path: "docs/tasks/D/D15.md" },
    { status: "A", path: "docs/tasks/0-archive/D/D16.md" },
    { status: "A", path: "docs/tasks/0-archive/D/D17.md" },
    { status: "A", path: "docs/tasks/0-archive/D/D18.md" },
    { status: "M", path: "docs/tasks/0-archive/D/D13.md" },
  ];
  assert.equal(isKeepOpenTask({ "keep-open": "等真机验证" }), true);
  assert.equal(isKeepOpenTask({ "keep-open": "false" }), false);
  assert.equal(isKeepOpenTask({ status: "等真机验收" }), true);
  const issues = extractClosingIssuesFromChanges(changes, (side, file) => (side === "base" ? baseFiles[file] : headFiles[file]) ?? null);
  assert.deepEqual(issues, [500, 1010, 1737]);
  const kept = extractClosingIssuesFromChanges(changes, (side, file) => (side === "base" ? baseFiles[file] : headFiles[file]) ?? null, { keepOpen: [1010] });
  assert.deepEqual(kept, [500, 1737]);
});

test("closingIssues and land append Closes lines for archived and newly finished tasks, including reused PR updates", async () => {
  const savedEnv = Object.keys(process.env).filter((name) => name.startsWith("GIT_")).map((name) => [name, process.env[name]]);
  for (const [name] of savedEnv) delete process.env[name];
  const cwd = process.cwd();
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-closes-")));
  const git = (args, dir) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd: dir, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const write = (dir, rel, content) => {
    const full = path.join(dir, rel);
    mkdirSync(path.dirname(full), { recursive: true });
    writeFileSync(full, content);
  };
  try {
    const remote = path.join(root, "remote.git");
    const app = path.join(root, "app");
    git(["init", "-q", "--bare", "-b", "main", remote], root);
    git(["clone", "-q", remote, app], root);
    git(["config", "user.email", "t@t"], app);
    git(["config", "user.name", "t"], app);

    write(app, "docs/tasks/D/D184.md", "---\nid: D184\nstatus: 进行中\nissue: 1737\n---\n");
    write(app, "docs/tasks/C/C99.md", "---\nid: C99\nstatus: 进行中\nissue: 1800\n---\n");
    write(app, "docs/tasks/D/D98.md", "---\nid: D98\nstatus: 待用户确认\nissue: 1801\n---\n");
    git(["add", "docs"], app);
    git(["commit", "-q", "-m", "seed tasks"], app);
    git(["push", "-q", "origin", "main"], app);

    git(["rm", "-q", "docs/tasks/D/D184.md"], app);
    write(app, "docs/tasks/0-archive/D/D184.md", "---\nid: D184\nstatus: 已完成\nissue: 1737\n---\n");
    write(app, "docs/tasks/D/D98.md", "---\nid: D98\nstatus: 等真机验收\nissue: 1801\n---\n");
    git(["add", "docs/tasks/0-archive/D/D184.md", "docs/tasks/D/D98.md"], app);
    git(["commit", "-q", "-m", "archive D184 and keep D98 waiting"], app);

    assert.deepEqual(closingIssues("HEAD", "origin/main", app), [1737]);

    process.chdir(app);
    const created = [];
    const bodyUpdates = [];
    const prs = new Map();
    let currentBody = "";
    const gh = {
      login: () => "tester",
      findPr: (head) => prs.get(head) ?? null,
      createPr: (pr) => {
        created.push(pr);
        currentBody = pr.body;
        const entry = { number: 42, url: "https://example.invalid/pull/42" };
        prs.set(pr.head, entry);
        return entry;
      },
      editPr: (pr) => { currentBody = pr.body; },
      prBody: () => currentBody,
      setBody: (number, next) => {
        bodyUpdates.push({ number, body: next });
        currentBody = next;
      },
      autoMerge: () => {},
      openPrHeads: () => [],
    };

    assert.equal(await land({ github: gh, host: "Test-PC" }), 0);
    assert.equal(created.length, 1);
    assert.match(created[0].body, /\n\nCloses #1737\n\n---\n由 `pnpm mq:land`/);
    assert.doesNotMatch(created[0].body, /#1800|#1801/);

    write(app, "docs/tasks/C/C99.md", "---\nid: C99\nstatus: 已完成\nissue: 1800\n---\n");
    git(["add", "docs/tasks/C/C99.md"], app);
    git(["commit", "-q", "-m", "mark C99 done"], app);

    assert.equal(await land({ github: gh, host: "Test-PC" }), 0);
    assert.equal(bodyUpdates.length, 1);
    assert.match(bodyUpdates[0].body, /\n\nCloses #1737\nCloses #1800\n\n---\n由 `pnpm mq:land`/);

    write(app, "note.txt", "extra\n");
    git(["add", "note.txt"], app);
    git(["commit", "-q", "-m", "unrelated follow-up"], app);

    assert.equal(await land({ github: gh, host: "Test-PC" }), 0);
    assert.equal(bodyUpdates.length, 1);

    assert.equal(await land({ github: gh, host: "Test-PC", keepOpen: [1800] }), 0);
    assert.equal(bodyUpdates.length, 2);
    assert.match(bodyUpdates[1].body, /\n\nCloses #1737\n\n---\n由 `pnpm mq:land`/);
    assert.doesNotMatch(bodyUpdates[1].body, /Closes #1800/);
  } finally {
    process.chdir(cwd);
    for (const [name, value] of savedEnv) process.env[name] = value;
    try {
      rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    } catch {}
  }
});
