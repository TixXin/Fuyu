import { spawnSync } from "node:child_process";
import { MODULES, OTHER, PLUGINS } from "./names.mjs";

const TREE = "src/fuyu/";
const README = "docs/investigations/rust-rewrite/README.md";
const FEATURES = "docs/architecture/rust-rewrite/features.md";
const ISLAND = "src/fuyu/app/shell/core/CHECKLIST.md";
const TEST = /#\[(?:gpui::|tokio::)?test\b/g;
const SUBJECT = /^[a-z]+\(next(?:\/([^)]+))?\)/;

export function gitIn(root) {
  return (args, input) => {
    const result = spawnSync("git", args, { cwd: root, input, maxBuffer: 1 << 29, windowsHide: true });
    if (result.error || result.status !== 0) throw new Error(`git ${args[0]} 失败：${result.error?.message ?? result.stderr.toString().trim()}`);
    return result.stdout;
  };
}

export function moduleOfPath(file) {
  const inside = file.startsWith(TREE) ? file.slice(TREE.length) : file;
  let best = { key: OTHER.key, length: 0 };
  for (const { key, paths } of MODULES) {
    for (const prefix of paths) {
      if (inside.startsWith(`${prefix}/`) && prefix.length > best.length) best = { key, length: prefix.length };
    }
  }
  return best.key;
}

export function moduleOfSubject(subject) {
  const match = SUBJECT.exec(subject);
  if (!match) return null;
  const scope = match[1] ?? "";
  if (Object.hasOwn(PLUGINS, scope)) return "plugins";
  return MODULES.find(({ scopes }) => scopes.includes(scope))?.key ?? OTHER.key;
}

export function parseBatch(buffer) {
  const blobs = [];
  let at = 0;
  while (at < buffer.length) {
    const end = buffer.indexOf(10, at);
    const size = Number(buffer.toString("latin1", at, end).split(" ")[2]);
    if (!Number.isInteger(size)) throw new Error("git cat-file 的输出读不懂");
    blobs.push(buffer.toString("utf8", end + 1, end + 1 + size));
    at = end + 1 + size + 1;
  }
  return blobs;
}

export function parseM0(markdown) {
  const rows = [...markdown.matchAll(/^\|\s*(\d+)\s*\|[^|]*\|[^|]*\|(.*)\|\s*$/gm)];
  const items = rows.map(([, id, cell]) => {
    const text = cell.trim().replace(/^\[/, "");
    if (/^(代码写好|在做|没开始|还没)/.test(text) || !text) return { id: Number(id), state: "running" };
    return { id: Number(id), state: /^(过|Windows[^，；：]*过)/.test(text) ? "passed" : "concluded" };
  });
  if (items.length !== 12) throw new Error(`M0 状态表应有 12 行，读到 ${items.length} 行`);
  return items;
}

export function parsePlan(markdown) {
  const total = Number(/插件 (\d+) 个/.exec(markdown)?.[1]);
  const batches = Object.fromEntries([...markdown.matchAll(/^\|\s*([1-4]) [^|]*\|\s*(\d+)\s*\|/gm)].map(([, batch, count]) => [batch, Number(count)]));
  if (!total || Object.keys(batches).length !== 4) throw new Error("功能拆分表里读不出插件总数或四批的个数");
  return { total, batches };
}

export function parseIsland(markdown) {
  const number = (pattern) => Number(pattern.exec(markdown)?.[1] ?? NaN);
  const island = {
    total: number(/一共 \*\*(\d+)\*\* 条旧用例/),
    moved: number(/^- 搬了 \*\*(\d+)\*\*/m),
    later: number(/^- M1 不搬 \*\*(\d+)\*\*/m),
    missing: number(/^- 漏了 \*\*(\d+)\*\*/m),
  };
  return island.moved + island.later + island.missing === island.total ? island : null;
}

export function parseChecks(files) {
  const checks = {};
  for (const { file, text } of files) {
    const plugin = /^src\/fuyu\/plugins\/([^/]+)\//.exec(file)?.[1];
    const key = plugin ? `plugin:${plugin}` : moduleOfPath(file);
    const boxes = [...text.matchAll(/^\s*- \[([ x])\]/gim)].map(([, mark]) => mark.toLowerCase() === "x");
    if (!boxes.length) continue;
    const sum = (checks[key] ??= { done: 0, total: 0 });
    sum.done += boxes.filter(Boolean).length;
    sum.total += boxes.length;
  }
  return checks;
}

export function parseLog(text) {
  return text.split("\n").filter(Boolean).flatMap((line) => {
    const [time, subject] = line.split("\x1f");
    const module = moduleOfSubject(subject);
    return module ? [{ time: Number(time) * 1000, module }] : [];
  });
}

export function readFacts(git, commit) {
  const show = (file) => git(["show", `${commit}:${file}`]).toString("utf8");
  const tree = git(["ls-tree", "-r", "-z", commit, TREE]).toString("utf8").split("\0").filter(Boolean).map((row) => {
    const [info, file] = row.split("\t");
    return { sha: info.split(" ")[2], file };
  });
  const rust = tree.filter(({ file }) => file.endsWith(".rs"));
  const blobs = parseBatch(git(["cat-file", "--batch"], `${rust.map(({ sha }) => sha).join("\n")}\n`));
  const lines = {};
  let tests = 0;
  blobs.forEach((text, index) => {
    const key = moduleOfPath(rust[index].file);
    lines[key] = (lines[key] ?? 0) + text.split("\n").length - 1;
    tests += text.match(TEST)?.length ?? 0;
  });
  const plugins = [...new Set(tree.flatMap(({ file }) => /^src\/fuyu\/plugins\/([^/]+)\//.exec(file)?.[1] ?? []))];
  return {
    commit,
    lines,
    lineTotal: Object.values(lines).reduce((sum, count) => sum + count, 0),
    tests,
    plugins,
    commits: parseLog(git(["log", "--format=%ct%x1f%s", commit]).toString("utf8")),
    checks: parseChecks(tree.filter(({ file }) => file.endsWith("/CHECKLIST.md")).map(({ file }) => ({ file, text: show(file) }))),
    m0: parseM0(show(README)),
    plan: parsePlan(show(FEATURES)),
    island: tree.some(({ file }) => file === ISLAND) ? parseIsland(show(ISLAND)) : null,
  };
}

export function readNewCommits(git, from, to) {
  return parseLog(git(["log", "--format=%ct%x1f%s", `${from}..${to}`]).toString("utf8"));
}
