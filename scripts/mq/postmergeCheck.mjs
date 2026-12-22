import { execFileSync, spawnSync } from "node:child_process";
import path from "node:path";
import { countLines, INLINE_TEST_LIMIT, inlineTestLines, lineLimitFor, SCAN_ROOTS } from "../check/check-file-size.mjs";
import { COMCTL32_V6_ONLY } from "../release/comctl32-check.mjs";
import { checkI18n, checkPlugins, checkSettingsWhitelist } from "./postmergeRuntimeChecks.mjs";
import { checkAppStyles } from "./postmergeStyles.mjs";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";

const DOC_IGNORED_PREFIXES = ["docs/tasks/0-archive/", "docs/releases/", "vendor/"];
const LINK_RE = /!?\[[^\]]*\]\(([^)]+)\)/g;
const COMCTL32_RE = new RegExp(`\\b(${COMCTL32_V6_ONLY.join("|")})\\b`, "g");

function readBlob(cwd, rev, file) {
  const result = spawnSync("git", ["show", `${rev}:${file}`], { cwd, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
  return result.status === 0 ? result.stdout : null;
}

function readBlobs(cwd, rev, files) {
  const out = new Map();
  if (!files.length) return out;
  const input = `${files.map((file) => `${rev}:${file}`).join("\n")}\n`;
  const result = spawnSync("git", ["cat-file", "--batch"], { cwd, input, maxBuffer: 128 * 1024 * 1024 });
  if (result.status !== 0 || !result.stdout) return out;
  const buf = result.stdout;
  let offset = 0;
  for (const file of files) {
    const nl = buf.indexOf(0x0a, offset);
    if (nl < 0) break;
    const header = buf.subarray(offset, nl).toString("utf8");
    offset = nl + 1;
    if (header.endsWith(" missing")) {
      out.set(file, null);
      continue;
    }
    const size = Number(header.split(" ")[2]);
    if (!Number.isFinite(size)) break;
    out.set(file, buf.subarray(offset, offset + size).toString("utf8"));
    offset += size + 1;
  }
  return out;
}

function listTreeFiles(cwd, rev) {
  const out = execFileSync("git", ["ls-tree", "-r", "--name-only", "-z", rev], { cwd, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  const files = new Set(out.split("\0").filter(Boolean));
  const dirs = new Set();
  for (const file of files) {
    let dir = path.posix.dirname(file);
    while (dir && dir !== "." && !dirs.has(dir)) {
      dirs.add(dir);
      dir = path.posix.dirname(dir);
    }
  }
  return { files, dirs };
}

function diffEntries(cwd, base, head) {
  const out = execFileSync("git", ["diff", "--name-status", "--no-renames", "-z", `${base}...${head}`], { cwd, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
  const parts = out.split("\0");
  const changed = [];
  const deleted = [];
  for (let i = 0; i + 1 < parts.length; i += 2) {
    const status = parts[i];
    const file = parts[i + 1];
    if (!status || !file) continue;
    if (status === "D") deleted.push(file);
    else changed.push(file);
  }
  return { changed, deleted };
}

function createCommitResolver(cwd, base, head) {
  const cache = new Map();
  return (file) => {
    if (cache.has(file)) return cache.get(file);
    let out = tryGit(["log", "-n", "1", "--no-merges", "--format=%h %s", `${base}..${head}`, "--", file], cwd).out.trim();
    if (!out) out = tryGit(["log", "-n", "1", "--format=%h %s", `${base}..${head}`, "--", file], cwd).out.trim();
    const resolved = out || "(未找到对应提交)";
    cache.set(file, resolved);
    return resolved;
  };
}

function checkSize(ctx) {
  const candidates = ctx.changed.filter((file) => SCAN_ROOTS.some((root) => file.startsWith(`${root}/`)) && lineLimitFor(file) !== null);
  const allowlistTouched = ctx.changed.includes("scripts/check/file-size-allowlist.json");
  if (!candidates.length && !allowlistTouched) return false;
  let allowlist = { lines: {}, inlineTests: {} };
  const raw = readBlob(ctx.cwd, ctx.head, "scripts/check/file-size-allowlist.json");
  if (raw) {
    try {
      allowlist = JSON.parse(raw);
    } catch (error) {
      ctx.fail("size", "scripts/check/file-size-allowlist.json", `白名单 JSON 解析失败：${error.message}`);
      return true;
    }
  }
  const lineAllow = allowlist.lines ?? {};
  const testAllow = allowlist.inlineTests ?? {};
  const checkMetric = (file, label, value, limit, allowed) => {
    if (allowed === undefined) {
      if (value > limit) ctx.fail("size", file, `${label} ${value} 超过上限 ${limit}`);
    } else if (value > allowed) {
      ctx.fail("size", file, `${label} ${value} 超过白名单记录 ${allowed}，存量超限文件不得变长`);
    } else if (value <= limit) {
      ctx.fail("size", file, `${label} ${value} 已不超过上限 ${limit}，请从 scripts/check/file-size-allowlist.json 删除该条目`);
    }
  };
  const sources = readBlobs(ctx.cwd, ctx.head, candidates);
  for (const file of candidates) {
    const source = sources.get(file) ?? null;
    if (source === null) continue;
    const isRust = file.endsWith(".rs");
    const testLines = isRust ? inlineTestLines(source) : 0;
    const limit = lineLimitFor(file);
    checkMetric(file, isRust ? "生产代码行数" : "行数", countLines(source) - testLines, limit, lineAllow[file]);
    if (isRust) checkMetric(file, "内联测试模块行数", testLines, INLINE_TEST_LIMIT, testAllow[file]);
  }
  if (allowlistTouched) {
    for (const [section, entries] of [["lines", lineAllow], ["inlineTests", testAllow]]) {
      for (const file of Object.keys(entries)) {
        if (!ctx.tree.files.has(file)) {
          ctx.fail("size", "scripts/check/file-size-allowlist.json", `白名单 ${section} 中的 ${file} 不存在，请删除该条目`);
        }
      }
    }
  }
  return true;
}

function stripMarkdownCode(markdown) {
  const lines = markdown.split(/\r?\n/);
  let inFence = false;
  return lines.map((line) => {
    if (/^\s*```/.test(line)) {
      inFence = !inFence;
      return "";
    }
    return inFence ? "" : line.replace(/`[^`]*`/g, "");
  });
}

function extractLinkTarget(raw) {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (trimmed.startsWith("<")) {
    const end = trimmed.indexOf(">");
    return end > 1 ? trimmed.slice(1, end).trim() : "";
  }
  const space = trimmed.search(/\s/);
  return space === -1 ? trimmed : trimmed.slice(0, space);
}

function resolveDocTarget(file, rawTarget) {
  const target = extractLinkTarget(rawTarget);
  if (!target || target.startsWith("#") || /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(target) || target.startsWith("//")) return null;
  const withoutQuery = target.split("#")[0].split("?")[0];
  if (!withoutQuery) return null;
  let decoded = withoutQuery;
  try {
    decoded = decodeURIComponent(withoutQuery);
  } catch {
    decoded = withoutQuery;
  }
  const rel = decoded.startsWith("/") ? decoded.slice(1) : path.posix.normalize(path.posix.join(path.posix.dirname(file), decoded));
  const clean = rel.replace(/\/+$/, "");
  if (!clean || clean === "." || clean.startsWith("..")) return null;
  return { target, resolved: clean };
}

function checkDocLinks(ctx) {
  const isCheckableDoc = (file) => file.endsWith(".md") && !DOC_IGNORED_PREFIXES.some((prefix) => file.startsWith(prefix));
  const changedDocs = new Set(ctx.changed.filter(isCheckableDoc));
  const deletedSet = new Set(ctx.deleted);
  if (!changedDocs.size && !deletedSet.size) return false;
  const targetsToScan = deletedSet.size ? [...ctx.tree.files].filter(isCheckableDoc) : [...changedDocs];
  const existsInTree = (rel) => ctx.tree.files.has(rel) || ctx.tree.dirs.has(rel);
  const sources = readBlobs(ctx.cwd, ctx.head, targetsToScan);
  for (const file of targetsToScan) {
    const isChangedDoc = changedDocs.has(file);
    const source = sources.get(file) ?? null;
    if (source === null) continue;
    const lines = stripMarkdownCode(source);
    for (let i = 0; i < lines.length; i += 1) {
      for (const match of lines[i].matchAll(LINK_RE)) {
        const parsed = resolveDocTarget(file, match[1]);
        if (!parsed || existsInTree(parsed.resolved)) continue;
        if (!isChangedDoc && !deletedSet.has(parsed.resolved)) continue;
        const blameFile = deletedSet.has(parsed.resolved) ? parsed.resolved : file;
        ctx.fail("doc-links", file, `${file}:${i + 1} 断链 ${parsed.target}（解析为 ${parsed.resolved}）`, blameFile);
      }
    }
  }
  return true;
}

function stripRustCommentsAndStrings(source) {
  let out = "";
  let inBlock = 0;
  let inLine = false;
  let inString = false;
  for (let i = 0; i < source.length; i += 1) {
    const ch = source[i];
    const next = source[i + 1];
    if (inLine) {
      if (ch === "\n") {
        inLine = false;
        out += "\n";
      } else {
        out += " ";
      }
      continue;
    }
    if (inBlock > 0) {
      if (ch === "/" && next === "*") {
        inBlock += 1;
        out += "  ";
        i += 1;
      } else if (ch === "*" && next === "/") {
        inBlock -= 1;
        out += "  ";
        i += 1;
      } else {
        out += ch === "\n" ? "\n" : " ";
      }
      continue;
    }
    if (inString) {
      if (ch === "\\" && next !== undefined) {
        out += "  ";
        i += 1;
      } else if (ch === "\"") {
        inString = false;
        out += "\"";
      } else {
        out += ch === "\n" ? "\n" : " ";
      }
      continue;
    }
    if (ch === "'" && next === "\\" && source[i + 3] === "'") {
      out += "    ";
      i += 3;
    } else if (ch === "'" && next !== undefined && next !== "\n" && source[i + 2] === "'") {
      out += "   ";
      i += 2;
    } else if (ch === "/" && next === "/") {
      inLine = true;
      out += "  ";
      i += 1;
    } else if (ch === "/" && next === "*") {
      inBlock = 1;
      out += "  ";
      i += 1;
    } else if (ch === "\"") {
      inString = true;
      out += "\"";
    } else {
      out += ch;
    }
  }
  return out;
}

function checkComctl32(ctx) {
  const rsFiles = ctx.changed.filter((f) => f.startsWith("src/desktop/tauri/") && f.endsWith(".rs"));
  if (!rsFiles.length) return false;
  const sources = readBlobs(ctx.cwd, ctx.head, rsFiles);
  for (const file of rsFiles) {
    const source = sources.get(file) ?? null;
    if (source === null) continue;
    const lines = stripRustCommentsAndStrings(source).split(/\r?\n/);
    for (let i = 0; i < lines.length; i += 1) {
      COMCTL32_RE.lastIndex = 0;
      const hits = [...new Set([...lines[i].matchAll(COMCTL32_RE)].map((m) => m[1]))];
      if (!hits.length) continue;
      ctx.fail("comctl32", file, `${file}:${i + 1} 引入了仅 comctl32 v6 导出的符号（${hits.join(", ")}），在无 v6 清单或旧环境会导致启动崩溃（#1623）`);
    }
  }
  return true;
}

export function runPostmergeCheck({ cwd = process.cwd(), base = `origin/${INTEGRATION_BRANCH}`, head = "HEAD" } = {}) {
  const baseCheck = tryGit(["rev-parse", "--verify", "--quiet", `${base}^{commit}`], cwd);
  if (!baseCheck.ok || !baseCheck.out) {
    return { ok: false, base, head, changedCount: 0, ran: [], problems: [{ check: "git", file: base, commit: "-", message: `找不到基准提交 ${base}，请传入 <基准> 或先执行 git fetch origin main` }] };
  }
  const headCheck = tryGit(["rev-parse", "--verify", "--quiet", `${head}^{commit}`], cwd);
  if (!headCheck.ok || !headCheck.out) {
    return { ok: false, base, head, changedCount: 0, ran: [], problems: [{ check: "git", file: head, commit: "-", message: `找不到目标提交 ${head}` }] };
  }
  const { changed, deleted } = diffEntries(cwd, base, head);
  const tree = listTreeFiles(cwd, head);
  const resolveCommit = createCommitResolver(cwd, base, head);
  const problems = [];
  const ctx = {
    cwd,
    base,
    head,
    changed,
    deleted,
    tree,
    readBlob,
    readBlobs,
    fail(check, file, message, blameFile = file) {
      problems.push({ check, file, message, commit: resolveCommit(blameFile) });
    },
  };
  const checks = [
    ["size", checkSize],
    ["doc-links", checkDocLinks],
    ["plugins", checkPlugins],
    ["i18n", checkI18n],
    ["settings-whitelist", checkSettingsWhitelist],
    ["comctl32", checkComctl32],
    ["app-styles", checkAppStyles],
  ];
  const ran = [];
  for (const [name, fn] of checks) {
    if (fn(ctx)) ran.push(name);
  }
  return { ok: problems.length === 0, base, head, changedCount: changed.length + deleted.length, ran, problems };
}

export function formatPostmergeReport(result, { forLand = false } = {}) {
  const range = `${result.base}..${result.head}`;
  if (result.ok) {
    const scope = result.ran.length ? `已跑 ${result.ran.join("、")}` : "无触发项";
    return `[postmerge-check] ${range}（改动 ${result.changedCount} 个文件，${scope}）：全部通过。`;
  }
  const lines = [`[postmerge-check] ${range} 发现 ${result.problems.length} 个问题：`];
  for (const item of result.problems) {
    lines.push(`  - [${item.check}] ${item.file}（提交：${item.commit}）`);
    lines.push(`    ${item.message}`);
  }
  if (forLand) {
    lines.push("[land] 合入前整合检查未通过，已停止推送。修好后重试，或加 --skip-postmerge 跳过本次检查。");
  }
  return lines.join("\n");
}

export function postmergeCheckCommand(args = []) {
  const unknown = args.find((arg) => arg.startsWith("-"));
  if (unknown) {
    console.error(`[postmerge-check] 不认识参数 ${unknown}。用法：pnpm mq:postmerge-check [<基准>] [<目标>]`);
    return 1;
  }
  const [base = `origin/${INTEGRATION_BRANCH}`, head = "HEAD"] = args;
  const result = runPostmergeCheck({ base, head });
  const text = formatPostmergeReport(result);
  if (result.ok) console.log(text);
  else console.error(text);
  return result.ok ? 0 : 1;
}
