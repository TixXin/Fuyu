import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";
import { INTERFACES } from "@fuyu/plugin-base/protocol";
import { SOURCE_DIR, SOURCE_EXTENSIONS } from "./entries.mjs";

const DEFAULT_SEAMS = Object.freeze(
  Object.entries(INTERFACES)
    .filter(([, item]) => item?.kind === "seam")
    .map(([name]) => name),
);

const IDENT_CHAR = /[A-Za-z0-9_$]/;
const OPEN = new Set(["(", "[", "{"]);
const CLOSE = new Set([")", "]", "}"]);

function collectSourceFiles(dir) {
  const root = join(dir, SOURCE_DIR);
  const walk = (folder) => {
    let entries;
    try {
      entries = readdirSync(folder, { withFileTypes: true });
    } catch {
      return [];
    }
    const found = [];
    for (const entry of entries) {
      if (entry.name === "node_modules") continue;
      const full = join(folder, entry.name);
      if (entry.isDirectory()) found.push(...walk(full));
      else if (SOURCE_EXTENSIONS.some((ext) => entry.name.endsWith(ext))) {
        found.push({
          file: relative(dir, full).replaceAll("\\", "/"),
          text: readFileSync(full, "utf8"),
        });
      }
    }
    return found;
  };
  return walk(root).sort((a, b) => a.file.localeCompare(b.file));
}

function lineAt(text, offset) {
  let line = 1;
  for (let i = 0; i < offset && i < text.length; i += 1) {
    if (text.charCodeAt(i) === 10) line += 1;
  }
  return line;
}

function skipNonCode(text, at) {
  const ch = text[at];
  if (ch === "'" || ch === '"') {
    let i = at + 1;
    while (i < text.length && text[i] !== ch) i += text[i] === "\\" ? 2 : 1;
    return Math.min(text.length, i + 1);
  }
  if (ch === "`") {
    let i = at + 1;
    while (i < text.length && text[i] !== "`") {
      if (text[i] === "\\") {
        i += 2;
        continue;
      }
      if (text[i] === "$" && text[i + 1] === "{") {
        i = skipBalanced(text, i + 2, "}");
        continue;
      }
      i += 1;
    }
    return Math.min(text.length, i + 1);
  }
  if (ch === "/" && text[at + 1] === "/") {
    const nl = text.indexOf("\n", at + 2);
    return nl < 0 ? text.length : nl + 1;
  }
  if (ch === "/" && text[at + 1] === "*") {
    const end = text.indexOf("*/", at + 2);
    return end < 0 ? text.length : end + 2;
  }
  return at;
}

function skipBalanced(text, start, closing) {
  let depth = 1;
  let i = start;
  while (i < text.length && depth > 0) {
    const skipped = skipNonCode(text, i);
    if (skipped !== i) {
      i = skipped;
      continue;
    }
    if (text[i] === closing) {
      depth -= 1;
      i += 1;
      if (depth === 0) return i;
      continue;
    }
    if (OPEN.has(text[i])) depth += 1;
    else if (CLOSE.has(text[i])) depth -= 1;
    i += 1;
  }
  return i;
}

function scrubToSpaces(text) {
  const chars = [...text];
  let i = 0;
  while (i < text.length) {
    const ch = text[i];
    if (ch === "'" || ch === '"' || (ch === "/" && (text[i + 1] === "/" || text[i + 1] === "*"))) {
      const end = skipNonCode(text, i);
      for (let k = i; k < end; k += 1) {
        if (chars[k] !== "\n") chars[k] = " ";
      }
      i = end;
      continue;
    }
    if (ch === "`") {
      chars[i] = " ";
      i += 1;
      while (i < text.length && text[i] !== "`") {
        if (text[i] === "\\") {
          if (chars[i] !== "\n") chars[i] = " ";
          if (i + 1 < text.length && chars[i + 1] !== "\n") chars[i + 1] = " ";
          i += 2;
          continue;
        }
        if (text[i] === "$" && text[i + 1] === "{") {
          chars[i] = " ";
          chars[i + 1] = "{";
          const exprEnd = skipBalanced(text, i + 2, "}");
          const inner = scrubToSpaces(text.slice(i + 2, exprEnd - 1));
          for (let m = 0; m < inner.length; m += 1) chars[i + 2 + m] = inner[m];
          i = exprEnd;
          continue;
        }
        if (chars[i] !== "\n") chars[i] = " ";
        i += 1;
      }
      if (i < text.length) {
        chars[i] = " ";
        i += 1;
      }
      continue;
    }
    i += 1;
  }
  return chars.join("");
}

function splitTopLevel(text, start, end) {
  const parts = [];
  let depth = 0;
  let itemStart = start;
  let i = start;
  while (i < end) {
    const skipped = skipNonCode(text, i);
    if (skipped !== i) {
      i = skipped;
      continue;
    }
    const ch = text[i];
    if (OPEN.has(ch)) depth += 1;
    else if (CLOSE.has(ch)) depth = Math.max(0, depth - 1);
    else if (depth === 0 && ch === ",") {
      parts.push({ start: itemStart, end: i });
      itemStart = i + 1;
    }
    i += 1;
  }
  if (itemStart <= end) parts.push({ start: itemStart, end });
  return parts;
}

function trimRange(text, start, end) {
  let s = start;
  let e = end;
  while (s < e && /\s/.test(text[s])) s += 1;
  while (e > s && /\s/.test(text[e - 1])) e -= 1;
  return { start: s, end: e };
}

function unwrapExpr(text, range) {
  let cur = trimRange(text, range.start, range.end);
  for (;;) {
    let depth = 0;
    let castAt = -1;
    let i = cur.start;
    while (i < cur.end) {
      const skipped = skipNonCode(text, i);
      if (skipped !== i) {
        i = skipped;
        continue;
      }
      const ch = text[i];
      if (OPEN.has(ch)) depth += 1;
      else if (CLOSE.has(ch)) depth = Math.max(0, depth - 1);
      else if (depth === 0 && /^\s+(?:as|satisfies)\b/.test(text.slice(i, Math.min(cur.end, i + 16)))) {
        castAt = i;
        break;
      }
      i += 1;
    }
    if (castAt >= 0) {
      cur = trimRange(text, cur.start, castAt);
      continue;
    }
    if (text[cur.start] === "(" && text[cur.end - 1] === ")" && skipBalanced(text, cur.start + 1, ")") === cur.end) {
      cur = trimRange(text, cur.start + 1, cur.end - 1);
      continue;
    }
    return cur;
  }
}

function readStringLiteral(text, start, end) {
  const quote = text[start];
  if ((quote !== '"' && quote !== "'") || end - start < 2 || text[end - 1] !== quote) return null;
  if (skipNonCode(text, start) !== end) return null;
  let out = "";
  for (let i = start + 1; i < end - 1; i += 1) {
    if (text[i] === "\\" && i + 1 < end - 1) {
      i += 1;
      out += text[i];
    } else {
      out += text[i];
    }
  }
  return out;
}

function resolveConstRange(text, scrubbed, name) {
  const escaped = name.replaceAll("$", "\\$");
  const decl = new RegExp(`\\b(?:const|let|var)\\s+${escaped}\\b[^=;]*=`, "g");
  const match = decl.exec(scrubbed);
  if (!match) return null;
  let i = match.index + match[0].length;
  let depth = 0;
  const start = i;
  while (i < text.length) {
    const skipped = skipNonCode(text, i);
    if (skipped !== i) {
      i = skipped;
      continue;
    }
    const ch = text[i];
    if (OPEN.has(ch)) depth += 1;
    else if (CLOSE.has(ch)) {
      if (depth === 0) break;
      depth -= 1;
    } else if (depth === 0 && (ch === ";" || ch === ",")) {
      break;
    }
    i += 1;
  }
  return unwrapExpr(text, { start, end: i });
}

function extractInjectNames(text, scrubbed, rawRange, depth = 0) {
  if (depth > 4) return [];
  const range = unwrapExpr(text, rawRange);
  if (range.start >= range.end) return [];
  const first = text[range.start];
  const last = text[range.end - 1];
  if (first === "[" && last === "]") {
    const names = [];
    for (const part of splitTopLevel(text, range.start + 1, range.end - 1)) {
      const item = unwrapExpr(text, part);
      const value = readStringLiteral(text, item.start, item.end);
      if (value !== null) names.push({ name: value, offset: item.start });
    }
    return names;
  }
  if (first === "{" && last === "}") {
    const names = [];
    for (const part of splitTopLevel(text, range.start + 1, range.end - 1)) {
      const entry = trimRange(text, part.start, part.end);
      if (entry.start >= entry.end) continue;
      let colon = -1;
      let d = 0;
      let i = entry.start;
      while (i < entry.end) {
        const skipped = skipNonCode(text, i);
        if (skipped !== i) {
          i = skipped;
          continue;
        }
        if (OPEN.has(text[i])) d += 1;
        else if (CLOSE.has(text[i])) d = Math.max(0, d - 1);
        else if (d === 0 && text[i] === ":") {
          colon = i;
          break;
        }
        i += 1;
      }
      if (colon < 0) continue;
      const key = trimRange(text, entry.start, colon);
      const quoted = readStringLiteral(text, key.start, key.end);
      if (quoted !== null) {
        names.push({ name: quoted, offset: key.start });
      } else {
        const ident = text.slice(key.start, key.end);
        if (/^[A-Za-z_$][\w$]*$/.test(ident)) names.push({ name: ident, offset: key.start });
      }
    }
    return names;
  }
  const ident = text.slice(range.start, range.end);
  if (/^[A-Za-z_$][\w$]*$/.test(ident)) {
    const resolved = resolveConstRange(text, scrubbed, ident);
    if (resolved) return extractInjectNames(text, scrubbed, resolved, depth + 1);
  }
  return [];
}

function findInjectAliases(scrubbed) {
  const aliases = new Set(["inject"]);
  const assign = /\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*(?::[^=;]+)?=\s*[^;\n]*?(?:\?\.|\.)\s*inject\b/g;
  for (const match of scrubbed.matchAll(assign)) aliases.add(match[1]);
  return aliases;
}

export function scanSeamInjectCalls(files, { seams = DEFAULT_SEAMS } = {}) {
  const seamSet = new Set(seams);
  if (seamSet.size === 0) return [];
  const hits = [];
  for (const { file, text } of files) {
    const scrubbed = scrubToSpaces(text);
    const aliases = findInjectAliases(scrubbed);
    const patterns = [
      { regex: /(?:\?\.|\.)\s*inject\s*(?:\?\.\s*)?\(/g, argIndex: 0 },
    ];
    for (const alias of aliases) {
      const escaped = alias.replaceAll("$", "\\$");
      patterns.push({
        regex: new RegExp(`(?<![.\\w$])${escaped}\\s*(?:\\?\\.|\\.)\\s*call\\s*\\(`, "g"),
        argIndex: 1,
      });
      if (alias !== "inject") {
        patterns.push({
          regex: new RegExp(`(?<![.\\w$])${escaped}\\s*\\(`, "g"),
          argIndex: 0,
        });
      }
    }
    for (const { regex, argIndex } of patterns) {
      for (const match of scrubbed.matchAll(regex)) {
        const openParen = match.index + match[0].length - 1;
        if (openParen > 0 && IDENT_CHAR.test(scrubbed[match.index - 1] ?? "") && match[0][0] !== "." && match[0][0] !== "?") {
          continue;
        }
        const closeParen = skipBalanced(text, openParen + 1, ")");
        const args = splitTopLevel(text, openParen + 1, Math.max(openParen + 1, closeParen - 1));
        const targetArg = args[argIndex];
        if (!targetArg) continue;
        for (const found of extractInjectNames(text, scrubbed, targetArg)) {
          if (!seamSet.has(found.name)) continue;
          hits.push({
            seam: found.name,
            file,
            line: lineAt(text, match.index),
            offset: found.offset,
          });
        }
      }
    }
  }
  hits.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line || a.offset - b.offset);
  return hits;
}

export function checkSeamInject(dir, pkg, appKey = "fuyu", { seams = DEFAULT_SEAMS } = {}) {
  const app = pkg?.[appKey];
  if (!app || typeof app !== "object" || Array.isArray(app)) return [];
  const inject = app.inject && typeof app.inject === "object" && !Array.isArray(app.inject) ? app.inject : {};
  const declared = new Set(
    [inject.required, inject.optional]
      .flatMap((list) => (Array.isArray(list) ? list : []))
      .filter((item) => typeof item === "string"),
  );
  const files = collectSourceFiles(dir);
  const seen = new Set();
  const warnings = [];
  for (const hit of scanSeamInjectCalls(files, { seams })) {
    if (declared.has(hit.seam) || seen.has(hit.seam)) continue;
    seen.add(hit.seam);
    warnings.push({
      path: `${appKey}.inject`,
      code: "undeclared-seam",
      file: hit.file,
      line: hit.line,
      message: `code calls ctx.inject with "${hit.seam}", which is not in ${appKey}.inject: add "${hit.seam}" to ${appKey}.inject.optional or ${appKey}.inject.required in package.json`,
    });
  }
  return warnings;
}
