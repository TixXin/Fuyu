import assert from "node:assert/strict";
import test from "node:test";
import { commandProblems, docProblems, finishedPlan, inScope, pathsIn, repoPaths, staleAllowances } from "../../../scripts/check/check-doc-paths.mjs";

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

test("the rule files only name commands, packages and folders of the new app that exist", () => {
  const known = repoPaths(["src/fuyu/sdk/view/Cargo.toml", "src/fuyu/app/shell/core/Cargo.toml", "src/fuyu/Cargo.toml", "scripts/a.mjs"]);
  const said = (text, file = "src/fuyu/app/AGENTS.md") => commandProblems({
    file, text, scripts: new Set(["heavy", "dev:next"]), packages: new Set(["fuyu-view", "fuyu"]), skills: ["fuyu-next"], exists: (found) => known.has(found),
  }).map((problem) => `${problem.line} ${problem.text}`);
  assert.deepEqual(said("`pnpm heavy -- cargo test --manifest-path src/fuyu/Cargo.toml -p fuyu-view`，`pnpm check:*`，`pnpm <命令>`，`pnpm install`"), []);
  assert.deepEqual(said("\n先跑 `pnpm dev:old`"), ["2 package.json 里没有 pnpm dev:old"]);
  assert.deepEqual(said("```bash\npnpm heavy -- cargo test --manifest-path src/gone/Cargo.toml -p fuyu-gone\nnode scripts/gone.mjs\n```"), [
    "2 没有叫 fuyu-gone 的 cargo 包", "2 命令里的文件不存在：src/gone/Cargo.toml", "3 命令里的文件不存在：scripts/gone.mjs",
  ]);
  assert.deepEqual(said("`sdk/view` → `fuyu-view`，见 `fuyu-next`；`shell/core/`、`system/<组>/`、`shell/*`、`fs/v1`、`text/zh.toml`"), []);
  assert.deepEqual(said("`sdk/gone` → `fuyu-gone`，`shell/gone/`"), ["1 src/fuyu 下没有 sdk/gone", "1 没有叫 fuyu-gone 的 cargo 包或 skill", "1 src/fuyu 下没有 shell/gone/"]);
  assert.deepEqual(said("`sdk/gone`，`pnpm dev:old`", "AGENTS.md"), ["1 package.json 里没有 pnpm dev:old"]);
  assert.deepEqual(said("`sdk/gone`，`pnpm dev:old`", "docs/features/sync.md"), []);
});
