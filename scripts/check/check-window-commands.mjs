import { existsSync, readFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { TAURI_DIR, workspaceMembers } from "./rust-roots.mjs";

const BUILDERS = new Set(["WebviewWindowBuilder", "WindowBuilder", "WebviewBuilder"]);
const OTHER_THREAD = /(?:\b(?:thread::spawn|spawn_blocking|async_runtime::spawn|tokio::spawn|task::spawn)|\.spawn)\s*\(/g;
const WAITS = /\.\s*(?:join\s*\(\s*\)|recv\s*\(\s*\)|recv_timeout\s*\()|\bblock_on\s*\(/;
const SCOPE = /\bthread::scope\s*\(/;
const NOT_A_CALL = new Set(["if", "while", "match", "for", "return", "loop", "in", "let", "as", "move", "fn", "Some", "Ok", "Err", "None", "Box", "Arc", "Self"]);

const blank = (text) => text.replace(/[^\n]/g, " ");
const blankString = (text) => `"${blank(text.slice(1, -1))}"`;

export function stripRust(source) {
  let out = "";
  let i = 0;
  while (i < source.length) {
    const rest = source.slice(i, i + 40);
    let end = i;
    let hide = blank;
    if (rest.startsWith("//")) {
      end = source.indexOf("\n", i);
      if (end < 0) end = source.length;
    } else if (rest.startsWith("/*")) {
      let depth = 1;
      end = i + 2;
      while (end < source.length && depth > 0) {
        if (source.startsWith("/*", end)) { depth += 1; end += 2; }
        else if (source.startsWith("*/", end)) { depth -= 1; end += 2; }
        else end += 1;
      }
    } else {
      const raw = /^(?:b|c)?r(#*)"/.exec(rest);
      if (raw && !/\w/.test(source[i - 1] ?? "")) {
        const close = source.indexOf(`"${raw[1]}`, i + raw[0].length);
        end = close < 0 ? source.length : close + 1 + raw[1].length;
        hide = blankString;
      } else if (source[i] === '"') {
        end = i + 1;
        while (end < source.length && source[end] !== '"') end += source[end] === "\\" ? 2 : 1;
        end += 1;
        hide = blankString;
      } else {
        const char = /^'(?:\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.)|[^'\\])'/u.exec(rest);
        if (char) end = i + char[0].length;
      }
    }
    if (end > i) {
      out += hide(source.slice(i, end));
      i = end;
    } else {
      out += source[i];
      i += 1;
    }
  }
  return out;
}

function closing(code, open) {
  const pairs = { "(": ")", "{": "}", "[": "]" };
  const stack = [];
  for (let i = open; i < code.length; i += 1) {
    const ch = code[i];
    if (pairs[ch]) stack.push(pairs[ch]);
    else if (ch === stack.at(-1)) {
      stack.pop();
      if (stack.length === 0) return i;
    }
  }
  return code.length - 1;
}

function blankRange(code, from, to) {
  return code.slice(0, from) + blank(code.slice(from, to)) + code.slice(to);
}

function attributesBefore(code, at) {
  const before = code.slice(0, at);
  return /((?:#\[(?:[^[\]]|\[(?:[^[\]]|\[[^\]]*\])*\])*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?$/.exec(before)?.[1] ?? "";
}

function useEntries(tree, prefix = []) {
  const text = tree.trim();
  const brace = text.indexOf("{");
  if (brace >= 0) {
    const head = text.slice(0, brace).split("::").map((part) => part.trim()).filter(Boolean);
    const inner = text.slice(brace + 1, closing(text, brace));
    const parts = [];
    let depth = 0;
    let from = 0;
    for (let i = 0; i <= inner.length; i += 1) {
      if (inner[i] === "{") depth += 1;
      else if (inner[i] === "}") depth -= 1;
      else if ((inner[i] === "," && depth === 0) || i === inner.length) {
        if (inner.slice(from, i).trim()) parts.push(inner.slice(from, i));
        from = i + 1;
      }
    }
    return parts.flatMap((part) => useEntries(part, [...prefix, ...head]));
  }
  const [path, alias] = text.split(/\s+as\s+/);
  const segments = [...prefix, ...path.split("::").map((part) => part.trim()).filter(Boolean)];
  if (segments.at(-1) === "self") segments.pop();
  return [{ name: alias?.trim() ?? segments.at(-1), path: segments }];
}

export function moduleTree(crate, rootFile, read) {
  const modules = [];
  const visit = (path, file, dir) => {
    const source = read(file);
    if (source === null) return;
    scan(path, file, dir, source, stripRust(source), 0);
  };
  const scan = (path, file, dir, source, code, offset) => {
    let own = code;
    const inline = /\bmod\s+(\w+)\s*([;{])/g;
    for (let match = inline.exec(own); match; match = inline.exec(own)) {
      const start = own.lastIndexOf("\n", match.index) + 1;
      const attributes = attributesBefore(own, start + own.slice(start).search(/\S/));
      const isTest = /cfg\s*\(\s*test\s*\)/.test(attributes);
      if (match[2] === "{") {
        const open = match.index + match[0].length - 1;
        const end = closing(own, open);
        if (!isTest) {
          const body = blank(own.slice(0, open + 1)) + own.slice(open + 1, end) + blank(own.slice(end));
          scan([...path, match[1]], file, join(dir, match[1]), source, body, offset);
        }
        own = blankRange(own, match.index, end + 1);
        inline.lastIndex = end + 1;
      } else if (!isTest) {
        const from = start - attributes.length;
        const raw = source.slice(Math.max(0, from), match.index);
        const given = [...raw.matchAll(/path\s*=\s*"([^"]+)"/g)].map((found) => join(dirname(file), found[1]));
        for (const target of [join(dir, `${match[1]}.rs`), join(dir, match[1], "mod.rs"), ...given]) {
          const isMod = target.endsWith(`${sep}mod.rs`) || given.includes(target);
          visit([...path, match[1]], target, isMod ? dirname(target) : join(dirname(target), match[1]));
        }
      }
    }
    modules.push({ crate, path: [crate, ...path], file, code: own });
  };
  visit([], rootFile, dirname(rootFile));
  return modules;
}

function functionsOf(module) {
  const { code } = module;
  const impls = [...code.matchAll(/\b(?:impl|trait)\b[^;{}]*\{/g)].map((match) => {
    const open = match.index + match[0].length - 1;
    const head = match[0].slice(0, -1).replace(/\bwhere\b[\s\S]*/, "");
    const subject = /^trait\b/.test(head) ? head.replace(/^trait/, "").split(":")[0] : (/\bfor\b([\s\S]*)$/.exec(head)?.[1] ?? head.replace(/^impl\s*(?:<(?:[^<>]|<[^<>]*>)*>)?/, ""));
    const trait = /^trait\b/.test(head) ? subject : (/^impl\s*(?:<(?:[^<>]|<[^<>]*>)*>)?\s*([\w:]+)(?:<(?:[^<>]|<[^<>]*>)*>)?\s+for\b/.exec(head)?.[1] ?? "");
    return { from: open, to: closing(code, open), trait: trait.trim().split("::").at(-1), type: /(\w+)\s*(?:<[\s\S]*)?$/.exec(subject.trim().replace(/<[\s\S]*$/, ""))?.[1] ?? "" };
  });
  const found = [];
  for (const match of code.matchAll(/\bfn\s+(\w+)/g)) {
    const params = code.indexOf("(", match.index);
    let at = closing(code, params) + 1;
    while (at < code.length && code[at] !== "{" && code[at] !== ";") at = code[at] === "[" ? closing(code, at) + 1 : at + 1;
    if (code[at] !== "{") continue;
    const line = code.lastIndexOf("\n", match.index) + 1;
    const qualifiers = code.slice(line, match.index);
    const attributes = attributesBefore(code, line + qualifiers.search(/\S|$/));
    if (/cfg\s*\(\s*test\s*\)|#\[\s*test\s*\]/.test(attributes)) continue;
    let body = code.slice(at, closing(code, at) + 1);
    if (!SCOPE.test(body)) {
      for (const spawn of [...body.matchAll(OTHER_THREAD)]) {
        const open = spawn.index + spawn[0].length - 1;
        const end = closing(body, open);
        if (!WAITS.test(body.slice(end))) body = blankRange(body, open + 1, end);
      }
    }
    const owner = impls.find((block) => match.index > block.from && match.index < block.to);
    found.push({
      module,
      name: match[1],
      type: owner?.type ?? null,
      trait: owner?.trait || null,
      line: code.slice(0, match.index).split("\n").length,
      isAsync: /\basync\b/.test(qualifiers),
      isCommand: /#\[\s*(?:tauri\s*::\s*)?command\b/.test(attributes),
      runsApart: /\bcommand\s*\(\s*async\b/.test(attributes),
      body,
    });
  }
  return found;
}

export function windowGraph(modules) {
  const functions = modules.flatMap(functionsOf);
  const byPath = new Map();
  const methods = new Map();
  const add = (map, key, value) => map.set(key, [...(map.get(key) ?? []), value]);
  for (const item of functions) {
    const base = item.module.path.join("::");
    add(byPath, [base, ...(item.type ? [item.type] : []), item.name].join("::"), item);
    if (item.type) add(methods, item.name, item);
  }
  const crates = new Set(modules.map((module) => module.crate));
  const modulePaths = new Set(modules.map((module) => module.path.join("::")));
  const uses = new Map();
  for (const module of modules) {
    const key = module.path.join("::");
    for (const match of module.code.matchAll(/\buse\s+([^;]+);/g)) for (const entry of useEntries(match[1])) add(uses, key, entry);
  }
  const words = new Map(modules.map((module) => [module, new Set(module.code.match(/[A-Za-z_]\w*/g))]));
  const knows = (item, target) => target.module === item.module || words.get(item.module).has(target.type) || (target.trait !== null && words.get(item.module).has(target.trait));
  const absolute = (segments, module, depth = 0) => {
    if (depth > 8) return [];
    const [first, ...rest] = segments;
    if (first === "crate") return [[module[0], ...rest]];
    if (first === "self") return [[...module, ...rest]];
    if (first === "super") {
      let up = module.slice(0, -1);
      let left = rest;
      while (left[0] === "super") { up = up.slice(0, -1); left = left.slice(1); }
      return [[...up, ...left]];
    }
    if (crates.has(first)) return [segments];
    const here = module.join("::");
    const named = (uses.get(here) ?? []).filter((entry) => entry.name === first).flatMap((entry) => (entry.path[0] === first ? (crates.has(first) ? [entry.path] : []) : absolute(entry.path, module, depth + 1)).map((path) => [...path, ...rest]));
    const globs = (uses.get(here) ?? []).filter((entry) => entry.name === "*").flatMap((entry) => absolute(entry.path.slice(0, -1), module, depth + 1).map((path) => [...path, ...segments]));
    return [[...module, ...segments], ...named, ...globs];
  };
  const lookup = (path, depth = 0) => {
    const direct = byPath.get(path.join("::"));
    if (direct || depth > 6) return direct ?? [];
    for (let cut = path.length - 1; cut > 0; cut -= 1) {
      const module = path.slice(0, cut);
      if (!modulePaths.has(module.join("::"))) continue;
      const rest = path.slice(cut);
      return (uses.get(module.join("::")) ?? []).flatMap((entry) => {
        if (entry.name === rest[0] && entry.path.join("::") !== rest[0]) return absolute(entry.path, module, 1).flatMap((found) => lookup([...found, ...rest.slice(1)], depth + 1));
        if (entry.name === "*") return absolute(entry.path.slice(0, -1), module, 1).flatMap((found) => lookup([...found, ...rest], depth + 1));
        return [];
      });
    }
    return [];
  };
  const callees = (item) => {
    const out = new Set();
    for (const match of item.body.matchAll(/(\.\s*)?\b([A-Za-z_]\w*(?:\s*::\s*(?:<[^<>;{}]*>\s*::\s*)?[A-Za-z_]\w*)*)\s*(\(|(?=[,)]))?/g)) {
      const segments = match[2].replace(/<[^<>]*>/g, "").split("::").map((part) => part.trim()).filter(Boolean);
      if (match[1]) {
        if (match[3] === "(") for (const target of methods.get(segments[0]) ?? []) if (knows(item, target)) out.add(target);
        continue;
      }
      if (match[3] === undefined || (segments.length === 1 && NOT_A_CALL.has(segments[0]))) continue;
      if (segments[0] === "Self" && item.type) segments[0] = item.type;
      for (const path of absolute(segments, item.module.path)) for (const target of lookup(path)) out.add(target);
    }
    out.delete(item);
    return [...out];
  };
  const builds = (item) => [...item.body.matchAll(/\b(\w+)\s*::\s*(?:new|from_config|build)\b/g)].some((match) => BUILDERS.has(match[1]));
  return { functions, callees, builds };
}

export const idOf = (item) => [...item.module.path.slice(1), ...(item.type ? [item.type] : []), item.name].join("::");

export function findWindowCommands(modules) {
  const { functions, callees, builds } = windowGraph(modules);
  const edges = new Map();
  const next = (item) => {
    if (!edges.has(item)) edges.set(item, callees(item));
    return edges.get(item);
  };
  const found = [];
  for (const command of functions.filter((item) => item.isCommand && !item.isAsync && !item.runsApart)) {
    const from = new Map([[command, null]]);
    const queue = [command];
    while (queue.length > 0) {
      const item = queue.shift();
      if (builds(item)) {
        const chain = [];
        for (let step = item; step; step = from.get(step)) chain.unshift(step);
        found.push({ command, chain });
      }
      for (const target of next(item)) if (!from.has(target)) { from.set(target, item); queue.push(target); }
    }
  }
  return found;
}

export function loadModules(root) {
  const read = (file) => (existsSync(file) ? readFileSync(file, "utf8").replace(/\r\n/g, "\n") : null);
  const base = join(root, TAURI_DIR);
  const crates = [["fuyu", join(base, "src", "lib.rs")], ...workspaceMembers(root).map((member) => [member.split("/").pop().replace(/-/g, "_"), join(base, member, "src", "lib.rs")])];
  return crates.flatMap(([name, file]) => moduleTree(name, file, read)).map((module) => ({ ...module, file: relative(root, module.file).split(sep).join("/") }));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const modules = loadModules(join(dirname(fileURLToPath(import.meta.url)), "../.."));
  const found = findWindowCommands(modules);
  for (const { command, chain } of found) console.error(`${command.module.file}:${command.line}  ${chain.map(idOf).join(" > ")}`);
  if (found.length > 0) {
    console.error(`[check:window-commands] ${found.length} synchronous command(s) can create a window. On Windows that freezes the whole app: declare the command \`async\`, or create the window on another thread.`);
    process.exit(1);
  }
  console.log(`[check:window-commands] no synchronous command creates a window (${modules.length} Rust modules).`);
}
