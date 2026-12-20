import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { LEGACY_BUILTIN_RUST_CALLERS } from "../../packages/plugin-base/src/host/rust.mjs";

export const SCAN_ROOTS = ["src", "plugins", "packages"];
export const ALLOWLIST_PATH = "scripts/check/ctx-rust-allowlist.json";
export const BUILTINS_PATH = "src/desktop/ui/features/builtins.json";

const CODE_EXTENSIONS = new Set([".mjs", ".js", ".cjs", ".ts", ".tsx", ".mts", ".cts"]);
const ALWAYS_SKIPPED_DIRS = new Set(["node_modules", "target"]);
const EXEMPT_FILES = new Set(["packages/plugin-base/src/host/rust.mjs"]);
const FEATURE_HOST_RE = /^src\/desktop\/ui\/features\/([^/]+)\/host\/.+$/;

function shouldSkipDirectory(name, relPath) {
  if (ALWAYS_SKIPPED_DIRS.has(name)) return true;
  if (relPath === "src/desktop/tauri/gen") return true;
  if (/^packages\/[^/]+\/(?:test|tests|examples|dist)$/.test(relPath)) return true;
  if (/^plugins\/.+\/(?:test|tests|dist)$/.test(relPath)) return true;
  if (/^src\/[^/]+\/(?:dist|build)$/.test(relPath)) return true;
  return false;
}

function stripCommentsAndStrings(source) {
  let out = "";
  let i = 0;
  const templateBraceStack = [];
  while (i < source.length) {
    const ch = source[i];
    const next = source[i + 1];
    if (ch === "/" && next === "/") {
      out += "  ";
      i += 2;
      while (i < source.length && source[i] !== "\n") {
        out += " ";
        i += 1;
      }
      continue;
    }
    if (ch === "/" && next === "*") {
      out += "  ";
      i += 2;
      while (i < source.length && !(source[i] === "*" && source[i + 1] === "/")) {
        out += source[i] === "\n" ? "\n" : " ";
        i += 1;
      }
      if (i < source.length) {
        out += "  ";
        i += 2;
      }
      continue;
    }
    if (ch === "'" || ch === '"') {
      const quote = ch;
      let raw = "";
      let j = i + 1;
      while (j < source.length && source[j] !== quote) {
        if (source[j] === "\\") {
          raw += source.slice(j, j + 2);
          j += 2;
          continue;
        }
        raw += source[j];
        j += 1;
      }
      const end = j < source.length ? j + 1 : j;
      if (raw === "rust") {
        out += `${quote}rust${quote}`;
      } else {
        for (let k = i; k < end; k += 1) out += source[k] === "\n" ? "\n" : " ";
      }
      i = end;
      continue;
    }
    if (ch === "`") {
      out += " ";
      i += 1;
      while (i < source.length) {
        if (source[i] === "\\") {
          out += "  ";
          i += 2;
          continue;
        }
        if (source[i] === "`") {
          out += " ";
          i += 1;
          break;
        }
        if (source[i] === "$" && source[i + 1] === "{") {
          out += "  ";
          i += 2;
          templateBraceStack.push(0);
          break;
        }
        out += source[i] === "\n" ? "\n" : " ";
        i += 1;
      }
      continue;
    }
    if (templateBraceStack.length > 0) {
      if (ch === "{") {
        templateBraceStack[templateBraceStack.length - 1] += 1;
      } else if (ch === "}") {
        const depth = templateBraceStack[templateBraceStack.length - 1];
        if (depth === 0) {
          templateBraceStack.pop();
          out += " ";
          i += 1;
          while (i < source.length) {
            if (source[i] === "\\") {
              out += "  ";
              i += 2;
              continue;
            }
            if (source[i] === "`") {
              out += " ";
              i += 1;
              break;
            }
            if (source[i] === "$" && source[i + 1] === "{") {
              out += "  ";
              i += 2;
              templateBraceStack.push(0);
              break;
            }
            out += source[i] === "\n" ? "\n" : " ";
            i += 1;
          }
          continue;
        }
        templateBraceStack[templateBraceStack.length - 1] -= 1;
      }
    }
    out += ch;
    i += 1;
  }
  return out;
}

export function countCtxRustCalls(source) {
  const cleaned = stripCommentsAndStrings(source);
  const memberMatches = cleaned.match(/(?:\?\.|\.)\s*rust\b(?!\s*:)/g) ?? [];
  const bracketMatches = cleaned.match(/\[\s*["']rust["']\s*\]/g) ?? [];
  const reflectMatches = cleaned.match(/\bReflect\s*\.\s*get\s*\([^()\n]*,\s*["']rust["']\s*(?:,|\))/g) ?? [];
  const destructureMatches =
    cleaned.match(
      /(?:\b(?:const|let|var)\s*\{(?:[^{}\n]*[,\s])?\s*rust\s*(?=[:,}=])[^{}\n]*\}\s*=|\(\s*\{(?:[^{}\n]*[,\s])?\s*rust\s*(?=[:,}=])[^{}\n]*\}\s*\)\s*(?:=>|\{))/g,
    ) ?? [];
  return memberMatches.length + bracketMatches.length + reflectMatches.length + destructureMatches.length;
}

function shouldCheckFile(relPath) {
  if (EXEMPT_FILES.has(relPath)) return false;
  if (relPath.endsWith(".d.ts") || relPath.endsWith(".d.mts")) return false;
  const dot = relPath.lastIndexOf(".");
  if (dot < 0) return false;
  return CODE_EXTENSIONS.has(relPath.slice(dot));
}

export function collectCtxRustCounts(root, scanRoots = SCAN_ROOTS) {
  const counts = new Map();
  const visit = (dir) => {
    let entries;
    try {
      entries = readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      const fullPath = join(dir, entry.name);
      const relPath = relative(root, fullPath).split(sep).join("/");
      if (entry.isDirectory()) {
        if (!shouldSkipDirectory(entry.name, relPath)) visit(fullPath);
      } else if (entry.isFile()) {
        if (!shouldCheckFile(relPath)) continue;
        const count = countCtxRustCalls(readFileSync(fullPath, "utf8"));
        if (count > 0) counts.set(relPath, count);
      }
    }
  };
  for (const scanRoot of scanRoots) visit(join(root, scanRoot));
  return new Map([...counts.entries()].sort(([a], [b]) => a.localeCompare(b)));
}

export function checkCtxRust(root, { allowlistPath = ALLOWLIST_PATH, runtimeCallers = LEGACY_BUILTIN_RUST_CALLERS } = {}) {
  const errors = [];
  const builtinsFull = join(root, BUILTINS_PATH);
  if (!existsSync(builtinsFull)) {
    return [`${BUILTINS_PATH}: 文件不存在`];
  }
  const allowlistFull = join(root, allowlistPath);
  if (!existsSync(allowlistFull)) {
    return [`${allowlistPath}: 文件不存在`];
  }
  const builtins = JSON.parse(readFileSync(builtinsFull, "utf8"));
  const allowlist = JSON.parse(readFileSync(allowlistFull, "utf8"));
  const legacyFiles = allowlist?.legacyFiles && typeof allowlist.legacyFiles === "object" ? allowlist.legacyFiles : {};
  const legacyBuiltinPlugins = Array.isArray(allowlist?.legacyBuiltinPlugins) ? allowlist.legacyBuiltinPlugins : [];

  const rootToPlugin = new Map();
  for (const item of builtins?.plugins ?? []) {
    if (item && typeof item.root === "string") {
      rootToPlugin.set(item.root, { id: item.id, kind: item.kind });
    }
  }

  const counts = collectCtxRustCounts(root);
  const nonEssentialCounts = new Map();
  for (const [relPath, count] of counts.entries()) {
    const match = FEATURE_HOST_RE.exec(relPath);
    const owner = match ? rootToPlugin.get(match[1]) : null;
    if (owner?.kind === "essential") continue;
    nonEssentialCounts.set(relPath, count);
    const allowed = legacyFiles[relPath];
    if (allowed === undefined) {
      errors.push(`${relPath}: 检测到 ${count} 处 ctx.rust 调用；ctx.rust 仅限 kind="essential" 内核模块使用，禁止新增调用方`);
    } else if (count > allowed) {
      errors.push(`${relPath}: ctx.rust 调用数从 ${allowed} 增至 ${count}，过渡白名单只减不增，禁止新增调用`);
    } else if (count < allowed) {
      errors.push(`${relPath}: ctx.rust 调用数已从 ${allowed} 降至 ${count}，过渡白名单只减不增，请同步缩减 ${allowlistPath}`);
    }
  }

  const derivedPlugins = new Set();
  for (const [relPath, allowed] of Object.entries(legacyFiles)) {
    if (!Number.isInteger(allowed) || allowed <= 0) {
      errors.push(`${relPath}: ${allowlistPath} 记录值 ${String(allowed)} 无效，必须为正整数`);
      continue;
    }
    const match = FEATURE_HOST_RE.exec(relPath);
    const owner = match ? rootToPlugin.get(match[1]) : null;
    if (!owner) {
      errors.push(`${relPath}: 过渡白名单只允许存量内置功能 host 文件`);
    } else if (owner.kind === "essential") {
      errors.push(`${relPath}: 已属于 essential 内核模块 (${owner.id})，请从 ${allowlistPath} 删除该条目`);
    } else {
      derivedPlugins.add(owner.id);
    }
    if (!nonEssentialCounts.has(relPath)) {
      errors.push(`${relPath}: 当前已无非内核 ctx.rust 调用（白名单记录为 ${allowed}），请从 ${allowlistPath} 删除该条目`);
    }
  }

  const sortedDerived = [...derivedPlugins].sort();
  const sortedAllowPlugins = [...legacyBuiltinPlugins].sort();
  if (
    JSON.stringify(legacyBuiltinPlugins) !== JSON.stringify(sortedAllowPlugins) ||
    JSON.stringify(sortedAllowPlugins) !== JSON.stringify(sortedDerived)
  ) {
    errors.push(
      `${allowlistPath}: legacyBuiltinPlugins (${JSON.stringify(legacyBuiltinPlugins)}) 必须按字母序与 legacyFiles 所属插件集合 (${JSON.stringify(sortedDerived)}) 一致`,
    );
  }

  if (Array.isArray(runtimeCallers)) {
    const sortedRuntime = [...runtimeCallers].sort();
    if (JSON.stringify(sortedRuntime) !== JSON.stringify(sortedAllowPlugins)) {
      errors.push(
        `LEGACY_BUILTIN_RUST_CALLERS (${JSON.stringify(sortedRuntime)}) 与 ${allowlistPath} 的 legacyBuiltinPlugins (${JSON.stringify(sortedAllowPlugins)}) 不一致`,
      );
    }
  }

  return errors;
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const errors = checkCtxRust(root);
  for (const error of errors) console.error(`错误 ${error}`);
  if (errors.length > 0) {
    console.error(`ctx.rust 边界检查未通过（${errors.length} 项错误）。`);
    process.exitCode = 1;
    return;
  }
  console.log("ctx.rust 边界检查通过。");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
