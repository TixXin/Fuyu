import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseFrontMatter } from "./check-doc-age.mjs";

const ALLOWLIST = "scripts/check/doc-paths-allowlist.json";
const SCOPES = ["AGENTS.md", "src/desktop/ui/AGENTS.md", "src/desktop/tauri/AGENTS.md", "src/fuyu/AGENTS.md", "src/fuyu/app/AGENTS.md", "src/fuyu/README.md", ".claude/skills/", "docs/README.md", "docs/THIRD_PARTY_NOTICES.md", "docs/architecture/", "docs/design/", "docs/features/", "docs/tasks/README.md"];
const SKIPPED = ["docs/architecture/history/", "docs/architecture/workflow/land-log.md", "docs/architecture/workflow/release-retro-", "docs/architecture/plugins/v3-progress/"];
const ROOTS = ["src/desktop/", "src/fuyu/", "src-tauri/", "scripts/", "tests/", "docs/", ".claude/", ".github/", "packages/plugin-", "packages/create-plugin/", "plugins/v3/official/"];
const GENERATED = /(^|\/)(target|gen|dist|build|node_modules)(\/|$)/;
const CODE = /`([^`\n]+)`/g;
const PATH = /(?<![\w/.~@<*{-])((?:\.claude|\.github|src-tauri|src|scripts|tests|docs|packages|plugins)\/[\w@.+/-]*[\w/])(?![\w@+-]|\.\w|\.?[*<{[…])/g;
const SECTION = /(?:`([^`\s]+\.md)`|\]\(([^)\s#]+\.md)(?:#[^)]*)?\))\s*「([^「」]+(?:「[^「」]*」[^「」]*)?)」/g;

export const inScope = (file) => file.endsWith(".md") && SCOPES.some((scope) => file === scope || (scope.endsWith("/") && file.startsWith(scope))) && !SKIPPED.some((prefix) => file.startsWith(prefix));

export function pathsIn(line) {
  return [...line.matchAll(CODE)].flatMap(([, code]) => [...code.matchAll(PATH)].map((match) => match[1]))
    .filter((found) => ROOTS.some((root) => found.startsWith(root)) && !GENERATED.test(found))
    .map((found) => found.replace(/\/$/, ""));
}

const plain = (text) => text.replace(/[`*]/g, "");

export function sectionsIn(line) {
  return [...line.matchAll(SECTION)].map(([, code, link, section]) => ({ target: code ?? link, section: plain(section) }));
}

export function docProblems({ file, text, exists, read, allowed = [] }) {
  const problems = [];
  let fenced = false;
  text.split(/\r?\n/).forEach((line, index) => {
    if (/^\s*```/.test(line)) fenced = !fenced;
    if (fenced) return;
    for (const found of pathsIn(line)) {
      if (!exists(found) && !allowed.includes(found)) problems.push({ line: index + 1, text: `路径不存在：${found}`, path: found });
    }
    for (const { target, section } of sectionsIn(line)) {
      const doc = [target.replace(/^\//, ""), path.posix.join(path.posix.dirname(file), target)].find((candidate) => exists(candidate));
      if (doc && !plain(read(doc)).includes(section)) problems.push({ line: index + 1, text: `${doc} 里没有「${section}」` });
    }
  });
  return problems;
}

export function staleAllowances(allowlist, textOf, exists) {
  return Object.entries(allowlist).flatMap(([file, entries]) => {
    const text = textOf(file);
    return Object.keys(entries).filter((found) => text === null || !text.includes(found) || exists(found)).map((found) => `${file}: ${found}`);
  });
}

export function finishedPlan(file, text, taskFileExists) {
  const fields = parseFrontMatter(text);
  if (!fields?.task || fields.status === "implemented") return null;
  const group = fields.task[0];
  if (taskFileExists(`docs/tasks/${group}/${fields.task}.md`)) return null;
  return taskFileExists(`docs/tasks/0-archive/${group}/${fields.task}.md`)
    ? `${file}: 任务 ${fields.task} 已归档，方案还写着 ${fields.status ?? "没有状态"}。把 status 改成 implemented，现行要用的内容留下，其余移进 docs/architecture/history/。`
    : `${file}: front matter 里的任务 ${fields.task} 不存在。`;
}

export function repoPaths(files) {
  const known = new Set(files);
  for (const file of files) for (let dir = path.posix.dirname(file); dir !== "."; dir = path.posix.dirname(dir)) known.add(dir);
  return known;
}

const gitIgnored = (found) => spawnSync("git", ["check-ignore", "-q", "--no-index", found]).status === 0;

function main() {
  const listed = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard"], { encoding: "utf8", maxBuffer: 1 << 28 }).split(/\r?\n/).filter((file) => file && existsSync(file));
  const known = repoPaths(listed);
  const exists = (found) => known.has(found) || gitIgnored(found);
  const files = listed.filter(inScope);
  const allowlist = JSON.parse(readFileSync(ALLOWLIST, "utf8")).files;
  const read = (file) => readFileSync(file, "utf8");
  let count = 0;
  for (const file of files) {
    for (const { line, text } of docProblems({ file, text: read(file), exists, read, allowed: Object.keys(allowlist[file] ?? {}) })) {
      console.error(`${file}:${line}: ${text}`);
      count += 1;
    }
  }
  for (const problem of files.map((file) => finishedPlan(file, read(file), exists)).filter(Boolean)) {
    console.error(problem);
    count += 1;
  }
  const stale = staleAllowances(allowlist, (file) => (existsSync(file) ? read(file) : null), exists);
  for (const entry of stale) console.error(`${ALLOWLIST}: 用不上了，删掉 ${entry}`);
  if (count || stale.length) {
    console.error(`[check:doc-paths] ${count} 处引用对不上。代码搬了就改成现在的位置；确实要写还不存在的路径，登记进 ${ALLOWLIST} 并写理由。`);
    process.exit(1);
  }
  console.log(`[check:doc-paths] ${files.length} 份规则、技能和现行文档，路径、节名和任务状态都对得上。`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
