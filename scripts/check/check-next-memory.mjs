import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { APP_DIR, NEXT_DIR } from "./rust-roots.mjs";

export const SCAN_ROOTS = [APP_DIR, `${NEXT_DIR}/sdk`];
export const ALLOWLIST_PATH = "scripts/check/next-memory-allowlist.json";
const SKIPPED_DIRECTORIES = new Set(["target", "tests", "examples", "benches", "fixtures", "templates", "node_modules"]);
const TEST_FILE = /(?:^|\/|_)tests\.rs$/;
const GROWING = /\b(?:HashMap|HashSet|BTreeMap|BTreeSet|IndexMap|DashMap|Vec|VecDeque|BinaryHeap|Slab|RenderImage)\b/;

export const RULES = {
  "runtime-threads": "没写 .worker_threads(…)，会按核数开线程",
  unbounded: "无界通道，收的一边慢了会一直堆，改成有界的，或写明为什么不会堆",
  "global-growth": "整个进程只有一份的容器，没人清就一直涨，要有上限或淘汰",
};

const blank = (text) => text.replace(/[^\n]/g, " ");

export function codeOnly(source) {
  const pattern = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|\bb?r(#*)"[\s\S]*?"\1|\bb?"(?:\\[\s\S]|[^"\\])*"|"(?:\\[\s\S]|[^"\\])*"|b?'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'/g;
  return source.replace(pattern, blank);
}

function closing(code, open) {
  const pairs = { "{": "}", "(": ")", "[": "]" };
  const close = pairs[code[open]];
  let depth = 0;
  for (let at = open; at < code.length; at += 1) {
    if (code[at] === code[open]) depth += 1;
    else if (code[at] === close && (depth -= 1) === 0) return at;
  }
  return code.length - 1;
}

function itemEnd(code, start) {
  const isItem = /^\s*(?:pub|fn|impl|struct|enum|union|mod|const|static|use|type|trait|unsafe|async|extern|macro_rules)\b/.test(code.slice(start, start + 200));
  let at = start;
  while (at < code.length) {
    if (code[at] === ";" || (code[at] === "," && !isItem)) return at;
    if (code[at] === "}") return at - 1;
    if (code[at] === "{") return closing(code, at);
    if (code[at] === "(" || code[at] === "[") at = closing(code, at);
    at += 1;
  }
  return code.length - 1;
}

const isTestOnly = (condition) => {
  const written = condition.replace(/\s+/g, "");
  return written === "test" || (written.startsWith("all(") && /[(,]test[,)]/.test(written.replace(/(?:not|any)\([^()]*\)/g, "")));
};

export function productionCode(source) {
  let code = codeOnly(source);
  const testModules = [];
  for (let from = 0; ; ) {
    const found = /#(!?)\[cfg\(/g;
    found.lastIndex = from;
    const match = found.exec(code);
    if (!match) break;
    const open = found.lastIndex - 1;
    const shut = closing(code, open);
    from = shut;
    if (!isTestOnly(code.slice(open + 1, shut))) continue;
    if (match[1]) return { code: "", testModules };
    let start = code.indexOf("]", shut) + 1;
    let moved = null;
    for (let attribute; (attribute = /^\s*#\[/.exec(code.slice(start))); ) {
      const end = closing(code, start + attribute[0].length - 1);
      moved ??= /#\[path\s*=\s*"([^"]+)"/.exec(source.slice(start, end))?.[1] ?? null;
      start = end + 1;
    }
    const declared = /^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/.exec(code.slice(start));
    if (declared) testModules.push({ name: declared[1], path: moved });
    const end = itemEnd(code, start);
    code = code.slice(0, match.index) + blank(code.slice(match.index, end + 1)) + code.slice(end + 1);
    from = match.index;
  }
  return { code, testModules };
}

function testModuleFiles(file, { name, path }) {
  const base = posix.basename(file);
  const folder = posix.dirname(file);
  if (path) return [posix.join(folder, path)];
  const inside = ["mod.rs", "lib.rs", "main.rs"].includes(base) ? folder : posix.join(folder, base.slice(0, -3));
  return [posix.join(inside, `${name}.rs`), `${posix.join(inside, name)}/`];
}

const lineAt = (code, index) => code.slice(0, index).split("\n").length;

function statementFrom(code, index) {
  let at = index;
  while (at < code.length && !";})]".includes(code[at])) at = "({[".includes(code[at]) ? closing(code, at) + 1 : at + 1;
  return code.slice(index, at);
}

export function findIn(code) {
  const found = [];
  const add = (rule, index) => found.push({ rule, line: lineAt(code, index) });
  for (const { index } of code.matchAll(/\bRuntime::new\s*\(\s*\)/g)) add("runtime-threads", index);
  for (const { index } of code.matchAll(/\bnew_multi_thread\s*\(\s*\)/g)) {
    if (!/\.\s*worker_threads\s*\(/.test(statementFrom(code, index))) add("runtime-threads", index);
  }
  for (const { index } of code.matchAll(/(?<!\bfn\s+)\bunbounded(?:_channel)?\s*(?:::\s*<[^;]{0,200}?>)?\s*\(\s*\)/g)) add("unbounded", index);
  for (const match of code.matchAll(/(?<!['\w])static\s+(?:mut\s+)?\w+\s*:([^;=]*)[;=]/g)) {
    if (GROWING.test(match[1])) add("global-growth", match.index);
  }
  return found.sort((a, b) => a.line - b.line);
}

export function findAll(files) {
  const read = files.filter(({ path }) => !TEST_FILE.test(path)).map(({ path, source }) => ({ path, ...productionCode(source) }));
  const testOnly = read.flatMap(({ path, testModules }) => testModules.flatMap((found) => testModuleFiles(path, found)));
  const isTest = (path) => testOnly.some((place) => (place.endsWith("/") ? path.startsWith(place) : path === place || path.startsWith(`${place.slice(0, -3)}/`)));
  return read.filter(({ path }) => !isTest(path)).flatMap(({ path, code }) => findIn(code).map((found) => ({ file: path, ...found })));
}

export function judge(found, allowlist) {
  const problems = [];
  const keyOf = ({ file, rule }) => `${file} ${rule}`;
  const allowed = new Map();
  for (const entry of allowlist) {
    if (!entry.file || !Object.hasOwn(RULES, entry.rule) || !entry.reason?.trim()) problems.push(`${ALLOWLIST_PATH}: 每条都要有 file、rule、reason，这条不对：${JSON.stringify(entry)}`);
    else if (allowed.has(keyOf(entry))) problems.push(`${ALLOWLIST_PATH}: ${keyOf(entry)} 写重了`);
    allowed.set(keyOf(entry), entry);
  }
  const groups = Map.groupBy(found, keyOf);
  for (const [key, places] of groups) {
    const limit = allowed.get(key)?.count ?? (allowed.has(key) ? 1 : 0);
    if (places.length > limit) problems.push(...places.map(({ file, line, rule }) => `${file}:${line}: ${RULES[rule]}${limit ? `（白名单只许 ${limit} 处，现在 ${places.length} 处）` : ""}`));
    else if (places.length < limit) problems.push(`${ALLOWLIST_PATH}: ${key} 只剩 ${places.length} 处，把 count 改小`);
  }
  for (const key of allowed.keys()) if (!groups.has(key)) problems.push(`${ALLOWLIST_PATH}: ${key} 已经没有了，删掉这一条`);
  return problems;
}

function rustFiles(root, dir) {
  if (!existsSync(join(root, dir))) return [];
  return readdirSync(join(root, dir), { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) return SKIPPED_DIRECTORIES.has(entry.name) ? [] : rustFiles(root, path);
    return entry.name.endsWith(".rs") ? [path] : [];
  });
}

function main(args) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const files = SCAN_ROOTS.flatMap((dir) => rustFiles(root, dir)).map((path) => ({ path, source: readFileSync(join(root, path), "utf8") }));
  const found = findAll(files);
  if (args.includes("--list")) {
    for (const { file, line, rule } of found) console.log(`${rule}  ${file}:${line}`);
    return;
  }
  const problems = judge(found, JSON.parse(readFileSync(join(root, ALLOWLIST_PATH), "utf8")));
  for (const problem of problems) console.error(problem);
  if (problems.length) {
    console.error(`[check:next-memory] ${problems.length} 处要看；确实不会涨的，登记进 ${ALLOWLIST_PATH} 并写清理由。`);
    process.exitCode = 1;
  } else console.log(`[check:next-memory] 看了 ${files.length} 个文件，没有新的会让内存失控的写法。`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
