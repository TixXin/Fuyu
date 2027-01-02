import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { nextPackages, packageField, readManifest, readPackages } from "./cargo-manifest.mjs";
import { APP_DIR, NEXT_DIR, RUST_WORKSPACES } from "./rust-roots.mjs";

const SYSTEM_RANK = { base: 0, data: 1, net: 1, machine: 1, desktop: 2, input: 3, integration: 3, image: 3, sound: 3, capture: 4, relay: 1 };
const GPUI_ALLOWED = ["app/kit", "app/render", "app/shell/ui", "app/shell/settings", "app/fuyu"];
const UI_WITHOUT_LITERALS = ["app/render", "app/shell/ui", "app/shell/settings"];
const PLUGIN_NAMES_ALLOWED = ["app/packaging/", "app/migrate/", "app/tests/"];
const OUTSIDE_ALLOWED = "docs/releases/";
const UNSAFE = /\bunsafe\s*(?:\{|(?:fn|impl|extern|trait)\b)/;
const UNSAFE_ALLOWED = /\/(?:win|mac|tests)(?:\.rs$|\/)/;
const UNSAFE_LEFT = ["app/fuyu/src/goodbye.rs", "app/system/input/src/wheel.rs", "app/system/net/src/sockets.rs"];
const ON_CLICK = /\.on_click\s*\(/g;
const ON_CLICK_SKIPPED = /\/tests(?:\.rs$|\/)|^app\/(?:kit\/|shell\/settings\/src\/fresh\/market\/goods\.rs$)/;
export const ON_CLICK_ALLOWED = {
  "app/shell/ui/src/banner.rs": 5,
  "app/shell/ui/src/banner/receipt.rs": 1,
  "app/shell/ui/src/bar/press.rs": 1,
  "app/shell/ui/src/island/lines/press.rs": 1,
  "app/shell/ui/src/island/look.rs": 1,
  "app/shell/ui/src/island/more/rows.rs": 1,
  "app/shell/ui/src/island/stuck.rs": 1,
  "app/shell/ui/src/island/tags.rs": 1,
  "app/shell/ui/src/panel.rs": 1,
  "app/shell/ui/src/tray/retry.rs": 1,
  "app/shell/ui/src/wing/handle.rs": 1,
};
const NODE_KIT = `${NEXT_DIR}/sdk/node/scripts/generate.mjs`;
const REQUIRED_METADATA = ["id", "title", "summary", "icon", "categories"];
const PAGE_PROGRAM = { manifest: `${NEXT_DIR}/page/Cargo.toml`, talk: `${NEXT_DIR}/page/src/talk.rs`, contract: `${NEXT_DIR}/sdk/api/src/page.rs` };
export const NSH_OF_PROTOCOL = { 1: "0.12.0" };
export const WASM_LIMIT = 1024 * 1024;
export const SMALL_WASM_LIMIT = 600 * 1024;
export const BIG_PLUGINS = ["actions", "agent-antigravity", "agent-claude", "agent-codex", "agent-copilot", "agent-cost", "agent-cursor", "agent-droid", "agent-grok", "agent-kimi", "agent-notices", "agent-opencode", "agent-qoder", "agent-usage", "agents", "ai-services", "backup", "calculator", "calendar", "clipboard-history", "countdown", "file-search", "file-shelf", "launcher", "local-api", "lyrics", "mail", "messages", "mobile-bridge", "music", "notes", "pins", "screenshot", "search", "snippets", "stock", "sync", "terminals", "todos", "translation"];

const inNext = (dir) => dir.slice(NEXT_DIR.length + 1);
const sideOf = (rel) => ({ sdk: "sdk", plugins: "plugin", app: "app" })[rel.split("/")[0]] ?? null;

export function expectedName(rel) {
  const parts = rel.split("/");
  if (parts[0] === "plugins") return parts.slice(1).join("-");
  if (rel === "sdk/cli") return "fuyu-command";
  return [parts[0] === "sdk" ? "fuyu" : "app", ...parts.slice(1)].join("-");
}

const systemGroup = (rel) => /^(?:app|sdk)\/system\/([^/]+)$/.exec(rel)?.[1] ?? null;
const isUpper = (rel) => /^app\/(shell\/[^/]+|market|migrate|sandbox|system\/all)$/.test(rel);
const mayUseSystem = (rel) => ["app/shell/native", "app/market", "app/migrate", "app/system/all", "app/fuyu"].includes(rel);

export function edgeProblem(from, to) {
  const [side, target] = [sideOf(from), sideOf(to)];
  if (side !== "app") return target === "sdk" ? null : `${side === "sdk" ? "开发包" : "插件"}只能引用 sdk`;
  if (target === "plugin") return "主程序和插件互相看不见";
  if (to === "app/fuyu") return "入口谁都不引用";
  if (from === "app/fuyu") return null;
  if (from === "app/kit") return "kit 只认识 GPUI";
  if (from === "app/kernel") return target === "sdk" ? null : "内核只引用 sdk";
  if (from === "app/system/relay" && to === "sdk/relay") return null;
  const group = systemGroup(from);
  if (group && group !== "all") {
    const other = systemGroup(to);
    if (other === null || other === "all") return "系统能力只引用 sdk/system 和排在它下面的组";
    return other === group || SYSTEM_RANK[other] < SYSTEM_RANK[group] ? null : `${group} 组不能引用 ${other} 组`;
  }
  if (target === "sdk") return null;
  if (from === "app/render") return to === "app/kit" ? null : "render 在 app 里只引用 kit";
  if (!isUpper(from)) return "这个包没有登记在引用规则里";
  if (to === "app/kernel") return null;
  if (systemGroup(to)) return mayUseSystem(from) ? null : "只有 shell/native、market、migrate 能直接用系统能力";
  if (from.startsWith("app/shell/") && (to.startsWith("app/shell/") || to === "app/render" || to === "app/kit")) return null;
  return "不许这样引用";
}

export function packageProblems(packages, oldNames = []) {
  const problems = [];
  const seen = new Map();
  for (const found of packages) {
    const rel = inNext(found.dir);
    const where = `${found.dir}/Cargo.toml`;
    const side = sideOf(rel);
    if (!side) {
      problems.push(`${where}: 包只能放在 app、sdk、plugins 下`);
      continue;
    }
    if (found.name !== expectedName(rel)) problems.push(`${where}: 包名照路径起，应该叫 ${expectedName(rel)}`);
    if (seen.has(found.name)) problems.push(`${where}: 包名 ${found.name} 和 ${seen.get(found.name)} 重了`);
    seen.set(found.name, found.dir);
    if (oldNames.includes(found.name)) problems.push(`${where}: 旧版已经有叫 ${found.name} 的包`);
    for (const dep of found.deps) {
      if (dep.name === "gpui" || /^gpui[-_]/.test(dep.name)) {
        if (!GPUI_ALLOWED.includes(rel)) problems.push(`${where}: 只有 ${GPUI_ALLOWED.join("、")} 能用 GPUI`);
      }
      if (!dep.path) continue;
      if (!dep.path.startsWith(`${NEXT_DIR}/`)) problems.push(`${where}: 新版不许引用 ${dep.path}`);
      else {
        const why = edgeProblem(rel, inNext(dep.path));
        if (why) problems.push(`${where}: 不能引用 ${dep.path}，${why}`);
      }
    }
    if (side === "sdk") {
      if (packageField(found, "license") !== "MIT") problems.push(`${where}: sdk 的包要是 MIT`);
      if (packageField(found, "publish") !== false && !packageField(found, "description")) problems.push(`${where}: 要发到 crates.io 的包得写 description`);
    }
    if (side === "plugin" && found.manifest.lints?.workspace !== true) problems.push(`${where}: 插件要写 [lints] workspace = true`);
  }
  return problems;
}

function lockVersions(lock) {
  const packages = lock?.package ?? [];
  const only = new Map();
  for (const { name, version } of packages) only.set(name, only.has(name) ? null : version);
  return (owner) => {
    const found = packages.find((entry) => entry.name === owner);
    if (!found) return null;
    return new Map((found.dependencies ?? []).map((written) => {
      const [name, version] = written.split(" ");
      return [name, version ?? only.get(name)];
    }));
  };
}

export function lockProblems(sdkNames, upper, app) {
  const [first, second] = [lockVersions(upper), lockVersions(app)];
  const problems = [];
  if ((upper?.package ?? []).some((entry) => /^gpui($|[-_])/.test(entry.name))) problems.push(`${NEXT_DIR}/Cargo.lock: 这份锁文件里不许出现 gpui`);
  for (const owner of sdkNames) {
    const [here, there] = [first(owner), second(owner)];
    if (!here || !there) continue;
    for (const [name, version] of here) {
      if (there.has(name) && there.get(name) !== version) problems.push(`${owner} 用的 ${name} 在两份锁文件里版本不一样：${version} 和 ${there.get(name)}`);
    }
  }
  return problems;
}

const NEWER_THAN_THE_OLDEST_MAC = [{ call: /\.CGDirectDisplayID\(\)|sel!\(CGDirectDisplayID\)|msg_send!\[[^\]]*\bCGDirectDisplayID\]/, since: "26", instead: "deviceDescription 里的 NSScreenNumber" }];
const INCLUDED = /(?:include_str|include_bytes|include)!\s*\(\s*"([^"]+)"|#\[path\s*=\s*"([^"]+)"|env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*"([^"]+)"/g;

export function sourceProblems(file, text, { packageDir, plugins }) {
  const rel = inNext(file);
  const problems = [];
  for (const [, included, moduled, fromManifest] of text.matchAll(INCLUDED)) {
    const written = included ?? moduled ?? fromManifest;
    const target = posix.join(fromManifest ? packageDir : posix.dirname(file), written);
    if (!target.startsWith(`${NEXT_DIR}/`) && !target.startsWith(OUTSIDE_ALLOWED)) problems.push(`${file}: 新版不许引用 ${target}`);
  }
  if (/["']src\/desktop\//.test(text)) problems.push(`${file}: 新版不许引用旧版目录`);
  if (rel.startsWith("app/") && !PLUGIN_NAMES_ALLOWED.some((prefix) => rel.startsWith(prefix))) {
    for (const plugin of plugins) if (text.includes(`"@fuyu/${plugin}"`)) problems.push(`${file}: 主程序里不许出现插件名 @fuyu/${plugin}`);
  }
  if (rel.startsWith("plugins/") && /\bunsafe\b/.test(text)) problems.push(`${file}: 插件不许写 unsafe`);
  if (rel.startsWith("app/") && !UNSAFE_ALLOWED.test(file) && UNSAFE.test(text) !== UNSAFE_LEFT.includes(rel)) {
    problems.push(UNSAFE_LEFT.includes(rel) ? `${file}: 已经没有 unsafe，把它从 UNSAFE_LEFT 里删掉` : `${file}: unsafe 只许写在 win.rs、mac.rs 或同名文件夹里`);
  }
  for (const { call, since, instead } of NEWER_THAN_THE_OLDEST_MAC) {
    if (call.test(text)) problems.push(`${file}: 这个接口 macOS ${since} 才有，在 macOS 15 上一调用就崩，改用 ${instead}`);
  }
  if (UI_WITHOUT_LITERALS.some((dir) => rel.startsWith(`${dir}/`))) {
    if (/\b(?:rgb|rgba|hsla)\s*\(\s*(?:0x|\d)|"#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?"/.test(text)) problems.push(`${file}: 颜色值只写在 kit 里`);
    if (/from_millis\s*\(\s*\d/.test(text)) problems.push(`${file}: 毫秒数只写在 kit 里`);
  }
  if (rel.startsWith("app/") && !ON_CLICK_SKIPPED.test(rel)) {
    const prod = text.split(/^\s*#\[cfg\(test\)\]\s+mod\b/m)[0];
    const found = (prod.match(ON_CLICK) ?? []).length;
    const allowed = ON_CLICK_ALLOWED[rel] ?? 0;
    if (found > allowed) {
      problems.push(`${file}: 不要直接写 .on_click(，读屏点按在滚出可见区或被遮挡时会点错地方；能换现成 kit 组件的换，自己画的改用 app_kit::Reached::on_activate，确需保留（只给鼠标或另写 on_a11y_action）的登记进 ON_CLICK_ALLOWED`);
    } else if (found < allowed) {
      problems.push(`${file}: .on_click( 已减到 ${found} 处，把 ON_CLICK_ALLOWED 里的 ${allowed} 改小或删掉`);
    }
  }
  return problems;
}

const flatKeys = (table, prefix = "") =>
  Object.entries(table ?? {}).flatMap(([key, value]) => (value && typeof value === "object" && !Array.isArray(value) ? flatKeys(value, `${prefix}${key}.`) : [`${prefix}${key}`]));

export function pluginProblems(root, found) {
  const id = inNext(found.dir).slice("plugins/".length);
  const metadata = found.manifest.package.metadata?.fuyu;
  const where = `${found.dir}/Cargo.toml`;
  if (!metadata) return [`${where}: 缺 [package.metadata.fuyu]`];
  const problems = REQUIRED_METADATA.filter((key) => metadata[key] === undefined).map((key) => `${where}: 清单缺 ${key}`);
  if (metadata.id !== undefined && metadata.id !== `@fuyu/${id}`) problems.push(`${where}: 文件夹名就是插件 id，应该写 @fuyu/${id}`);
  if (metadata.icon && !existsSync(join(root, found.dir, metadata.icon))) problems.push(`${where}: 图标 ${metadata.icon} 不存在`);
  const [zh, en] = ["zh", "en"].map((language) => readManifest(root, `${found.dir}/text/${language}.toml`));
  if (!zh || !en) return [...problems, `${found.dir}: text/zh.toml 和 text/en.toml 都要有`];
  const [chinese, english] = [flatKeys(zh), flatKeys(en)];
  const missing = [...chinese.filter((key) => !english.includes(key)).map((key) => `en 缺 ${key}`), ...english.filter((key) => !chinese.includes(key)).map((key) => `zh 缺 ${key}`)];
  return [...problems, ...missing.map((entry) => `${found.dir}/text: ${entry}`)];
}

function rustFiles(root, dir) {
  if (!existsSync(join(root, dir))) return [];
  return readdirSync(join(root, dir), { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) return entry.name === "target" ? [] : rustFiles(root, path);
    return entry.name.endsWith(".rs") ? [path] : [];
  });
}

export function nodeKitProblems(root) {
  if (!existsSync(join(root, NODE_KIT))) return [];
  const { status, stderr } = spawnSync(process.execPath, [join(root, NODE_KIT), "--check"], { encoding: "utf8" });
  if (status === 0) return [];
  const why = /^Error: (.+)$/m.exec(stderr ?? "")?.[1] ?? "没跑成";
  return [`${NODE_KIT}: ${why}。契约改了，Node 开发包要跟着重新生成：node ${NODE_KIT}`];
}

export function pageNshProblem({ manifest, talk, contract }) {
  const tables = [manifest, ...Object.values(manifest.target ?? {})].flatMap((part) => Object.entries(part.dependencies ?? {}));
  const locked = [...new Set(tables.filter(([name]) => name.startsWith("nsh-")).map(([, wanted]) => wanted.version ?? wanted))];
  const told = /const PAGE_NSH: &str = "([^"]+)"/.exec(contract)?.[1];
  const protocol = /PROTOCOL: u32 = (\d+);/.exec(talk)?.[1];
  if (locked.length !== 1 || locked[0] !== `=${told}`) return `${PAGE_PROGRAM.manifest}: 锁的 NSH 是 ${locked.join("、")}，${PAGE_PROGRAM.contract} 的 PAGE_NSH 是 ${told}，两处要一样`;
  if (NSH_OF_PROTOCOL[protocol] !== told) return `${PAGE_PROGRAM.talk}: 换了 NSH 要给 PROTOCOL 加一，再在 NSH_OF_PROTOCOL 里添一行：不加的话，旧小程序会拿去开新页面`;
  return null;
}

export function checkCrates(root) {
  const [desktop, next, app] = RUST_WORKSPACES;
  const top = readManifest(root, next.manifest);
  if (!top) return { checked: 0, problems: [] };
  const packages = nextPackages(root);
  const plugins = packages.filter((found) => sideOf(inNext(found.dir)) === "plugin");
  const problems = packageProblems(packages, readPackages(root, desktop).map((found) => found.name));
  if (!["deny", "forbid"].includes(top.workspace?.lints?.rust?.unsafe_code)) problems.push(`${next.manifest}: [workspace.lints.rust] 要写 unsafe_code = "deny"`);
  const sdkNames = packages.filter((found) => sideOf(inNext(found.dir)) === "sdk").map((found) => found.name);
  problems.push(...lockProblems(sdkNames, readManifest(root, next.lock), readManifest(root, app.lock)));
  const pluginIds = plugins.map((found) => inNext(found.dir).slice("plugins/".length));
  for (const file of rustFiles(root, NEXT_DIR)) {
    const owner = packages.filter((found) => file.startsWith(`${found.dir}/`)).sort((a, b) => b.dir.length - a.dir.length)[0];
    const packageDir = owner?.dir ?? (file.startsWith(`${APP_DIR}/`) ? APP_DIR : NEXT_DIR);
    problems.push(...sourceProblems(file, readFileSync(join(root, file), "utf8"), { packageDir, plugins: pluginIds }));
  }
  for (const found of plugins) problems.push(...pluginProblems(root, found));
  problems.push(...nodeKitProblems(root));
  const page = readManifest(root, PAGE_PROGRAM.manifest);
  const nsh = page && pageNshProblem({ manifest: page, talk: readFileSync(join(root, PAGE_PROGRAM.talk), "utf8"), contract: readFileSync(join(root, PAGE_PROGRAM.contract), "utf8") });
  if (nsh) problems.push(nsh);
  return { checked: packages.length, problems };
}

const packaged = (dir) => (existsSync(dir) ? readdirSync(dir).filter((name) => existsSync(join(dir, name, "plugin.wasm"))) : []);

export function wasmProblems(dir, big = BIG_PLUGINS) {
  const plugins = packaged(dir);
  if (!plugins.length) return [`${dir}: 一个 .wasm 也没量到，先用 fuyu plugin build 打包`];
  return plugins.flatMap((name) => {
    const { size } = statSync(join(dir, name, "plugin.wasm"));
    const isBig = big.includes(name);
    const limit = isBig ? WASM_LIMIT : SMALL_WASM_LIMIT;
    if (size <= limit) return [];
    const hint = !isBig && size <= WASM_LIMIT ? "；确实是大插件的，先问过再登记进 BIG_PLUGINS" : "";
    return [`${name}: ${size} 字节，超过 ${limit}${hint}`];
  });
}

function main(args) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const at = args.indexOf("--wasm");
  const { checked, problems } = at >= 0 ? { checked: 0, problems: wasmProblems(args[at + 1]) } : checkCrates(root);
  for (const problem of problems) console.error(problem);
  if (problems.length) {
    console.error(`[check:rust-crates] ${problems.length} 处不合规矩，规则见 src/fuyu/AGENTS.md。`);
    process.exitCode = 1;
  } else if (at < 0) console.log(`[check:rust-crates] ${checked} 个包，引用方向、起名、许可和清单都对。`);
  else console.log("[check:rust-crates] .wasm 都没超上限。");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
