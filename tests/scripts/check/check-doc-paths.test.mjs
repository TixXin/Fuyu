import assert from "node:assert/strict";
import test from "node:test";
import { docProblems, finishedPlan, inScope, pathsIn, repoPaths, staleAllowances } from "../../../scripts/check/check-doc-paths.mjs";

const files = {
  "src/desktop/tauri/crates/fuyu-kernel/src/outlet.rs": "",
  "docs/architecture/workflow/land.md": "# 合入\n\n## 谁来推：每台一个推手\n\n## PR 的`标题`\n",
};
const exists = (file) => file in files || Object.keys(files).some((known) => known.startsWith(`${file}/`));
const check = (text, allowed = [], file = "docs/architecture/a.md") => docProblems({ file, text, exists, read: (name) => files[name], allowed }).map((problem) => `${problem.line} ${problem.text}`);

test("a path that moved away is reported with its line; the new path is not", () => {
  assert.deepEqual(check("提醒出口在 `src/desktop/tauri/crates/fuyu-kernel/src/outlet.rs`。\n\n旧的在 `src/desktop/tauri/src/kernel/outlet.rs`。"), ["3 路径不存在：src/desktop/tauri/src/kernel/outlet.rs"]);
  assert.deepEqual(check("旧的在 `src/desktop/tauri/src/kernel/outlet.rs`。", ["src/desktop/tauri/src/kernel/outlet.rs"]), []);
});

test("placeholders, globs, build output, commands and code blocks are not taken for paths", () => {
  assert.deepEqual(pathsIn("`docs/releases/v<版本号>.md` `docs/readme/README.<语言>.md` `tests/regression/*.html`").filter((found) => !/^(docs\/(releases|readme)|tests\/regression)$/.test(found)), []);
  assert.deepEqual(pathsIn("`src/desktop/tauri/target/agents` `node_modules/.cache/x` `src/host.ts`"), []);
  assert.deepEqual(pathsIn("跑 `node scripts/check/check-a.mjs --dry-run`"), ["scripts/check/check-a.mjs"]);
  assert.deepEqual(check("```\n`scripts/gone.mjs`\n```"), []);
});

test("a section named after a document has to be in it, by repo path or relative link", () => {
  assert.deepEqual(check("见 `docs/architecture/workflow/land.md`「谁来推：每台一个推手」和 [land.md](workflow/land.md)「PR 的标题」。"), []);
  assert.deepEqual(check("见 [land.md](workflow/land.md)「整批推」。"), ["1 docs/architecture/workflow/land.md 里没有「整批推」"]);
});

test("rules, skills and living docs are checked; history and dated logs are not", () => {
  for (const file of ["AGENTS.md", ".claude/skills/fuyu-land/SKILL.md", "docs/features/sync.md"]) assert.equal(inScope(file), true, file);
  for (const file of ["docs/architecture/history/lanes.md", "docs/architecture/workflow/land-log.md", "docs/research/a.md", "scripts/a.mjs"]) assert.equal(inScope(file), false, file);
});

test("a plan whose task is archived has to say it is implemented", () => {
  const tasks = new Set(["docs/tasks/0-archive/C/C253.md", "docs/tasks/G/G1.md"]);
  const plan = (status, task) => finishedPlan("docs/architecture/p.md", `---\nstatus: ${status}\ntask: ${task}\n---\n\n# p\n`, (file) => tasks.has(file));
  assert.match(plan("active", "C253"), /已归档/);
  assert.equal(plan("implemented", "C253"), null);
  assert.equal(plan("active", "G1"), null);
  assert.match(plan("active", "Z9"), /不存在/);
  assert.equal(finishedPlan("docs/architecture/p.md", "# p\n", () => false), null);
});

test("an allowance nobody needs any more is reported, so the list only holds live exceptions", () => {
  const list = { "docs/a.md": { "scripts/v3": "在别的仓库", "docs/gone.md": "旧文件" } };
  assert.deepEqual(staleAllowances(list, () => "见 `scripts/v3`", () => false), ["docs/a.md: docs/gone.md"]);
  assert.deepEqual(staleAllowances(list, () => null, () => false), ["docs/a.md: scripts/v3", "docs/a.md: docs/gone.md"]);
});

test("folders count as existing when the repo has a file in them", () => {
  const known = repoPaths(["docs/architecture/workflow/land.md", "AGENTS.md"]);
  assert.deepEqual(["docs/architecture", "docs/architecture/workflow/land.md", "AGENTS.md"].map((found) => known.has(found)), [true, true, true]);
  assert.equal(known.has("docs/architecture/plugins"), false);
});
