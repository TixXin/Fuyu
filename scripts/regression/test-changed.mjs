import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { deflateRawSync, inflateRawSync } from "node:zlib";
import { nextRuns, touchesNext } from "../check/cargo-manifest.mjs";
import { sizeTargets } from "../check/check-file-size.mjs";
import { moduleOf, rustSourceRoots, sourceOwner, TAURI_DIR, workspaceMembers } from "../check/rust-roots.mjs";
import { CHANGE_BASE_ENV, changesSince } from "../heavy/changeBase.mjs";
import { changedPagesJobs } from "../heavy/browsers.mjs";
import { HEAVY_ENV } from "../heavy/queue.mjs";
import { remoteConfig } from "../heavy/remote.mjs";
import { builtinsOffReached, featureOfFile, isBuiltinsOffPage } from "./builtins-off-pages.mjs";
import { closure, isTestHelper, pathLiterals, rel, resolveImport, specifiers, testLiteralInfo, workspacePackages } from "./import-graph.mjs";
import { inspectMobileDeps, writeMobileDepsStamp } from "./mobile-deps.mjs";
import { createRunner, exitCodeOf, summaryLines } from "./plan-run.mjs";
import { PAGES } from "./run-regression.mjs";
import { selectByCoverage } from "./coverageSelect.mjs";
import { SCAN_TESTS, scanTestsFor } from "./scan-tests.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const WINDOWS = process.platform === "win32";

export { closure, pathLiterals, resolveImport, specifiers, workspacePackages };

export function pageEntry(page, root, read = (file) => readFileSync(file, "utf8")) {
  const html = path.join(root, "tests", "regression", page.split("?")[0]);
  const src = read(html).match(/<script[^>]*type="module"[^>]*src="([^"]+)"/)?.[1];
  if (!src) return null;
  return src.startsWith("/") ? path.join(root, src.slice(1)) : path.resolve(path.dirname(html), src);
}

const RUST_PATH = /"((?:\.\.\/)+[^"\\\s]+)"/g;
const RUST_TEST = /(^|\/)(tests\.rs|[^/]+_tests\.rs)$|\/tests\//;

function rustSources(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) return rustSources(full);
    return name.endsWith(".rs") ? [full] : [];
  });
}

export function rustReaders(root, files = rustSourceRoots(root).flatMap((dir) => rustSources(path.join(root, dir))), read = (file) => readFileSync(file, "utf8"), stat = (file) => (existsSync(file) ? statSync(file) : null)) {
  const readers = [];
  for (const file of files) {
    const source = rel(root, file);
    const owner = sourceOwner(source);
    if (!owner) continue;
    const module = moduleOf(owner.inside);
    for (const [, literal] of read(file).matchAll(RUST_PATH)) {
      for (const candidate of [path.resolve(path.dirname(file), literal), path.resolve(root, owner.crate === "." ? TAURI_DIR : `${TAURI_DIR}/${owner.crate}`, literal)]) {
        const target = rel(root, candidate);
        if (target.startsWith("..") || target.startsWith(`${TAURI_DIR}/`) || `${TAURI_DIR}/`.startsWith(`${target}/`)) continue;
        const info = stat(candidate);
        if (!info) continue;
        const dir = info.isDirectory();
        if (!dir || RUST_TEST.test(source)) readers.push({ path: target, dir, module });
      }
    }
  }
  return readers;
}

const INTEGRATION_FILE = /^src\/desktop\/tauri\/crates\/[^/]+\/tests\/[^/]+\.rs$/;

export function rustFilters(changed, readers = []) {
  const modules = new Set();
  for (const file of changed) {
    for (const reader of readers) {
      if (file !== reader.path && !(reader.dir && file.startsWith(`${reader.path}/`))) continue;
      if (reader.module === "lib" || reader.module === "main") return [];
      modules.add(`${reader.module}::`);
    }
  }
  const rust = changed.filter((file) => file.startsWith(`${TAURI_DIR}/`));
  if (!rust.length) return modules.size ? [...modules].sort() : null;
  for (const file of rust) {
    const owner = sourceOwner(file);
    if (INTEGRATION_FILE.test(file) || !owner || !file.endsWith(".rs")) return [];
    const name = moduleOf(owner.inside);
    if (name === "lib" || name === "main") return [];
    modules.add(`${name}::`);
  }
  return [...modules].sort();
}

export function rustIntegrationTests(changed, filters, root, read = (file) => readFileSync(file, "utf8"), list = (dir) => (existsSync(dir) ? readdirSync(dir) : [])) {
  if (filters === null) return [];
  const picked = new Set();
  for (const member of workspaceMembers(root)) {
    const dir = `${TAURI_DIR}/${member}`;
    const names = list(path.join(root, dir, "tests")).filter((name) => name.endsWith(".rs"));
    if (!names.length) continue;
    const mine = changed.filter((file) => file.startsWith(`${dir}/`) && !file.startsWith(`${dir}/tests/`));
    const nested = changed.some((file) => file.startsWith(`${dir}/tests/`) && file.slice(dir.length + 7).includes("/"));
    const wholeCrate = nested || mine.some((file) => {
      const owner = sourceOwner(file);
      return !owner || !file.endsWith(".rs") || ["lib", "main"].includes(moduleOf(owner.inside));
    });
    const modules = mine.flatMap((file) => (sourceOwner(file) ? [moduleOf(sourceOwner(file).inside)] : []));
    for (const name of names) {
      const file = `${dir}/tests/${name}`;
      const mentions = () => modules.some((module) => new RegExp(`\\b${module}\\b`).test(read(path.join(root, file))));
      if (changed.includes(file) || wholeCrate || mentions()) picked.add(name.replace(/\.rs$/, ""));
    }
  }
  return [...picked].sort();
}

export function select({ changed, pages, unitTests, root, read = (file) => readFileSync(file, "utf8"), exists = existsSync, readers = [], workspace = workspacePackages(root, read, exists), scanTests = SCAN_TESTS }) {
  const cache = new Map();
  const existsCache = new Map();
  const ownerCache = new Map();
  const has = (file) => {
    if (!existsCache.has(file)) existsCache.set(file, exists(file));
    return existsCache.get(file);
  };
  const touched = new Set(changed);
  const scanHit = new Set(scanTestsFor(changed, scanTests));
  const hits = (deps) => [...deps].some((file) => touched.has(file));
  const readOwner = (owner) => {
    if (!ownerCache.has(owner)) {
      let text = "";
      try {
        text = read(owner);
      } catch {
        ownerCache.set(owner, null);
        return null;
      }
      ownerCache.set(owner, { text, ...testLiteralInfo(owner, text, root, has) });
    }
    return ownerCache.get(owner);
  };
  const selectedPages = pages.filter((page) => {
    const entry = pageEntry(page, root, read);
    if (!entry) return false;
    if (touched.has(rel(root, path.join(root, "tests", "regression", page.split("?")[0])))) return true;
    const deps = closure(entry, root, read, has, cache, workspace);
    if (!isBuiltinsOffPage(page)) return hits(deps);
    return builtinsOffReached(page, changed.filter((file) => deps.has(file) || featureOfFile(file)));
  });
  const selectedTests = unitTests.filter((test) => {
    const testRel = rel(root, test);
    if (touched.has(testRel) || scanHit.has(testRel)) return true;
    const deps = closure(test, root, read, has, cache, workspace);
    if (hits(deps)) return true;
    const owners = [test, ...[...deps].filter((file) => isTestHelper(file) && file !== testRel).map((file) => path.join(root, file))];
    for (const owner of owners) {
      const info = readOwner(owner);
      if (!info) continue;
      if (changed.some((file) => info.text.includes(file) || info.dirs.has(path.posix.dirname(file)))) return true;
      for (const target of info.targets) {
        if (hits(closure(target, root, read, has, cache, workspace))) return true;
      }
    }
    return false;
  });
  return { pages: selectedPages, tests: selectedTests.map((test) => rel(root, test)), rust: rustFilters(changed, readers) };
}

function testFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) return name === "node_modules" ? [] : testFiles(full);
    return name.endsWith(".test.mjs") ? [full] : [];
  });
}

export function changedFiles(since, root = ROOT) {
  const run = (args) => {
    const { status, stdout, stderr } = spawnSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
    if (status !== 0) throw new Error(`git ${args[0]} 没跑成：${stderr?.trim().split("\n")[0]}`);
    return stdout.split("\n").filter(Boolean);
  };
  const { files = [], problem } = since === null ? {} : changesSince(since || "（没写提交）", { cwd: root });
  if (files === null) throw new Error(`--since ${problem}`);
  const changed = [...new Set([...files, ...run(["diff", "--name-only", "HEAD"]), ...run(["ls-files", "--others", "--exclude-standard"])])];
  if (problem && !changed.length) throw new Error(`--since ${problem}，也没有没提交的改动`);
  return changed;
}

function pickChanged(explicit, since, env) {
  if (explicit.length) return explicit;
  if (env[HEAVY_ENV] === "1" && env[CHANGE_BASE_ENV]) throw new Error("这里是远程机器的副本，没提交的改动已经打成了提交，挑不出来。在发起的那台直接跑 pnpm test:changed，不要套 pnpm heavy");
  return changedFiles(since);
}

export const lintable = (changed, exists = existsSync) => changed.filter((file) => /\.(ts|tsx|mjs|js)$/.test(file) && !file.startsWith("src/desktop/tauri/") && exists(path.join(ROOT, file)));

const MAX_ARGS_LENGTH = 6000;

export function argBatches(args, limit = MAX_ARGS_LENGTH) {
  const batches = [];
  let length = Infinity;
  for (const arg of args) {
    length += arg.length + 1;
    if (length > limit) {
      batches.push([]);
      length = arg.length + 1;
    }
    batches.at(-1).push(arg);
  }
  return batches;
}

const ESLINT_CONFIGS = ["eslint.config.js", "eslint.config.mjs", "eslint.config.cjs", "eslint.config.ts", "eslint.config.mts"];

export function lintGroups(files, exists = existsSync, root = ROOT) {
  const groups = new Map();
  for (const raw of files) {
    const file = raw.replaceAll("\\", "/");
    let dir = path.posix.dirname(file);
    while (dir !== "." && !ESLINT_CONFIGS.some((name) => exists(path.join(root, dir, name)))) dir = path.posix.dirname(dir);
    const key = dir === "." ? "" : dir;
    groups.set(key, [...(groups.get(key) ?? []), key ? path.posix.relative(key, file) : file]);
  }
  return groups;
}

const MOBILE_TSCONFIG = "src/mobile/tsconfig.json";

const TS_PROJECTS = [
  { project: "src/desktop/ui", hit: (file) => /^src\/desktop\/ui\/.+\.(tsx?|json)$/.test(file) },
  { project: "tests/tsconfig.json", hit: (file) => /^tests\/regression\/.+\.tsx?$/.test(file) || file === "tests/tsconfig.json" },
  { project: "packages/tsconfig.json", hit: (file) => /^packages\/.+\.(d|check)\.mts$/.test(file) || file === "packages/tsconfig.json" },
  { project: MOBILE_TSCONFIG, hit: (file) => /^src\/mobile\/(app|src)\/.+\.(tsx?|json)$/.test(file) || /^src\/mobile\/(app\.config\.ts|tsconfig\.json)$/.test(file) || /^packages\/(mobile-client|jellyfish-pixel)\/.+\.(tsx?|mts|mjs)$/.test(file) },
];

export function tscProjects(changed, regressionReached = false) {
  const projects = TS_PROJECTS.filter(({ hit }) => changed.some(hit)).map(({ project }) => project);
  if (regressionReached && projects.includes("src/desktop/ui") && !projects.includes("tests/tsconfig.json")) projects.splice(1, 0, "tests/tsconfig.json");
  return projects;
}

export function tscCommand(project) {
  if (project === MOBILE_TSCONFIG) return { args: ["--dir", "src/mobile", "typecheck"], label: "pnpm --dir src/mobile typecheck" };
  return { args: ["exec", "tsc", "-p", project, "--noEmit"], label: `tsc -p ${project}` };
}

const DOC_CHECKS = ["scripts/tasks/tasks.mjs check", "scripts/check/check-doc-links.mjs", "scripts/check/check-doc-index.mjs", "scripts/check/check-doc-paths.mjs"];
const DIST_SMOKE_PATTERN = /^(?:src\/desktop\/ui\/features\/plugin-kernel\/|src\/desktop\/ui\/features\/[^/]+\/plugin\/|src\/desktop\/ui\/features\/builtins\.json$|src\/desktop\/ui\/windows\/[^/]+\/slots\/|src\/desktop\/ui\/windows\/[^/]+\/[^/]*(?:Window|App|Overlay|Runners)\.tsx$|src\/desktop\/ui\/windows\/desktop-widgets\/desktopBuiltins\.ts$|src\/desktop\/ui\/windows\/side-dock\/(?:sideDockBuiltins|sideDockActionSlot)\.ts$|src\/desktop\/ui\/windows\/onboarding\/pluginOnboarding\.ts$|src\/desktop\/ui\/windows\/tray-menu\/pluginTray\.ts$|src\/desktop\/ui\/(?:main\.tsx|windowServicesLoader\.ts|windowServicesMap\.ts)$|packages\/plugin-base\/|scripts\/vite\/|(?:.*\/)?vite\.config\.[^/]+$|scripts\/regression\/(?:dist-window-smoke|distWindowSmokeEnv)\.mjs$)/;

export const needsDistSmoke = (changed) => changed.some((file) => DIST_SMOKE_PATTERN.test(file.replaceAll("\\", "/")));
export const docChecks = (changed, exists = existsSync) => (changed.some((file) => file.endsWith(".md") || file.startsWith("docs/") || !exists(path.join(ROOT, file))) ? DOC_CHECKS : []);

export function buildPlan({ changed, linted, tests, pages, rust, importPages = [], rustTests = [], distSmoke = needsDistSmoke(changed), next = [] }) {
  return { ...(touchesNext(changed) ? { crates: true } : {}), ...(next.length ? { next } : {}), rustTests, docs: docChecks(changed), size: sizeTargets(changed), lint: [...lintGroups(linted)], tsc: tscProjects(changed, importPages.length > 0), tests, pages: pages.map(pageWord), rust, clippy: rust !== null, ...(distSmoke ? { distSmoke: true } : {}) };
}

const pageWord = (page) => (isBuiltinsOffPage(page) ? page : page.split("?")[0]);

export const encodePlan = (plan) => deflateRawSync(JSON.stringify(plan)).toString("base64url");
export const decodePlan = (text) => JSON.parse(inflateRawSync(Buffer.from(text, "base64url")).toString("utf8"));
export const planIsEmpty = (plan) => !plan.lint.length && !plan.tests.length && !plan.pages.length && !plan.rust && !plan.rustTests?.length && !plan.size?.length && !plan.docs?.length && !plan.tsc?.length && !plan.clippy && !plan.distSmoke && !plan.crates && !plan.next?.length;

export const CLIPPY_ARGS = ["cargo", "clippy", "--manifest-path", "src/desktop/tauri/Cargo.toml", "--all-targets", "--", "-D", "warnings"];

export function runPlan({ docs = [], size = [], lint, tsc = [], tests, pages, rust, clippy = false, rustTests = [], distSmoke = false, crates = false, next = [] }, spawn = spawnSync, { root = ROOT } = {}) {
  const { run, fail, steps } = createRunner(spawn);
  const inherit = { cwd: root, stdio: "inherit" };
  const shell = { ...inherit, shell: WINDOWS };
  const heavy = (label, args) => run(label, "pnpm", ["heavy", "--label", "test:changed", "--", ...args], shell);
  for (const check of docs) run(check, process.execPath, check.split(" "), inherit);
  if (size.length) run("行数上限", process.execPath, ["scripts/check/check-file-size.mjs", ...size], inherit);
  if (crates) run("新版的引用方向和清单", process.execPath, ["scripts/check/check-rust-crates.mjs"], inherit);
  for (const [dir, files] of lint) {
    const batches = argBatches(files);
    batches.forEach((batch, index) => run(`ESLint ${dir || "."}${batches.length > 1 ? ` ${index + 1}/${batches.length}` : ""}`, "pnpm", ["exec", "eslint", "--no-warn-ignored", ...batch], { cwd: path.join(root, dir), shell: WINDOWS, stdio: "inherit" }));
  }
  for (const project of tsc) {
    const command = tscCommand(project);
    if (project === MOBILE_TSCONFIG) {
      const mobile = inspectMobileDeps(root);
      if (mobile.needed) {
        console.log("[test:changed] installing src/mobile dependencies");
        if (run("安装 src/mobile 依赖", "pnpm", ["--dir", "src/mobile", "install", "--frozen-lockfile", "--prefer-offline", "--reporter=silent"], shell)) {
          fail(command.label, "依赖没装上，没跑");
          continue;
        }
        writeMobileDepsStamp(root, mobile.expectedHash);
      }
    }
    console.log(`[test:changed] ${command.label}`);
    run(command.label, "pnpm", command.args, shell);
  }
  if (tests.length) run("单元测试", process.execPath, ["--test", "--test-timeout=120000", ...tests], inherit);
  if (pages.length) run("回归页", "pnpm", ["test:regression", "--jobs", String(changedPagesJobs(pages.length)), ...pages], shell);
  if (distSmoke) run("生产构建窗口冒烟", process.execPath, ["scripts/regression/dist-window-smoke.mjs"], inherit);
  if (rust) heavy("Rust 单元测试", ["cargo", "test", "--manifest-path", "src/desktop/tauri/Cargo.toml", "--lib", "--", ...rust]);
  if (rustTests.length) heavy("Rust 集成测试", ["cargo", "test", "--manifest-path", "src/desktop/tauri/Cargo.toml", ...rustTests.flatMap((name) => ["--test", name])]);
  if (clippy) heavy("Rust clippy", CLIPPY_ARGS);
  for (const { manifest, picks } of next) {
    heavy(`新版测试 ${manifest}`, ["cargo", "test", "--manifest-path", manifest, ...picks]);
    heavy(`新版 clippy ${manifest}`, ["cargo", "clippy", "--manifest-path", manifest, ...picks, "--all-targets", "--", "-D", "warnings"]);
  }
  return steps;
}

function runRemotely(plan, config) {
  console.log(config?.mode === "hybrid"
    ? "[test:changed] 交由 heavy 智能调度（Mac 空闲且为轻量 JS 时走本机能效核，否则转远程池）。"
    : "[test:changed] 本机只挑要跑的，整条转到远程机器跑；远程忙时那边自己排队。");
  return spawnSync("pnpm", ["heavy", "--label", "test:changed", "--", "node", "scripts/regression/test-changed.mjs", "--plan", encodePlan(plan)], { cwd: ROOT, shell: WINDOWS, stdio: "inherit" }).status ?? 1;
}

function report(steps) {
  const code = exitCodeOf(steps);
  for (const line of summaryLines(steps)) console.log(line);
  console.log(code ? "\n[test:changed] 有没过的，见上面。" : "\n✓ [test:changed] 改到的部分都过了（全量等推 PR 时 pnpm mq:verify）。");
  return code;
}

function main(args, env = process.env) {
  const planAt = args.indexOf("--plan");
  if (planAt >= 0) return report(runPlan(decodePlan(args[planAt + 1])));
  const at = args.indexOf("--since");
  const since = at >= 0 ? args[at + 1] ?? "" : null;
  const dryRun = args.includes("--dry-run");
  const explicit = args.filter((arg, index) => !arg.startsWith("--") && args[index - 1] !== "--since");
  let changed;
  try {
    changed = pickChanged(explicit, since, env);
  } catch (error) {
    console.error(`[test:changed] ${error.message}`);
    return 1;
  }
  if (!changed.length) {
    console.log("[test:changed] 没有改动（没提交的和 --since 之后的都没有）。");
    return 0;
  }
  const unitTests = [path.join(ROOT, "tests", "unit"), path.join(ROOT, "tests", "scripts"), ...readdirSync(path.join(ROOT, "packages")).map((name) => path.join(ROOT, "packages", name, "test"))].flatMap(testFiles);
  const picked = select({ changed, pages: PAGES, unitTests, root: ROOT, readers: rustReaders(ROOT) });
  const byCoverage = args.includes("--by-imports")
    ? { pages: null, note: "--by-imports，按 import 关系挑页" }
    : selectByCoverage({ root: ROOT, changed, pages: PAGES, importPages: (pages, files) => select({ changed: files, pages, unitTests: [], root: ROOT }).pages, entryOf: (page) => pageEntry(page, ROOT) });
  const { tests, rust } = picked;
  const pages = byCoverage.pages ?? picked.pages;
  console.log(`[test:changed] ${byCoverage.note}${byCoverage.pages ? `：${pages.length} 页，按 import 关系是 ${picked.pages.length} 页` : ""}`);
  console.log(`[test:changed] ${changed.length} 个改动的文件 → 回归页 ${pages.length} 页、单元测试 ${tests.length} 个文件${rust ? `、Rust ${rust.length ? rust.join(" ") : "整个 lib"}` : ""}`);
  for (const page of pages) console.log(`  页  ${page}`);
  for (const test of tests) console.log(`  测  ${test}`);
  const linted = lintable(changed);
  if (linted.length) console.log(`[test:changed] ESLint 查改动的 ${linted.length} 个脚本文件`);
  const rustTests = rustIntegrationTests(changed, rust, ROOT);
  if (rustTests.length) console.log(`[test:changed] Rust 集成测试 ${rustTests.join(" ")}`);
  const next = nextRuns(changed, ROOT);
  for (const { manifest, picks } of next) console.log(`[test:changed] 新版 ${manifest} ${picks.join(" ")}`);
  const plan = buildPlan({ changed, linted, tests, pages, rust, importPages: picked.pages, rustTests, next });
  if (plan.size.length) console.log(`[test:changed] 行数上限查改动的 ${plan.size.length} 个文件`);
  if (plan.docs.length) console.log("[test:changed] 任务文件、文档链接、索引、路径和节名");
  for (const project of plan.tsc) console.log(`[test:changed] 类型检查 ${tscCommand(project).label}`);
  if (plan.distSmoke) console.log("[test:changed] 生产构建窗口冒烟 scripts/regression/dist-window-smoke.mjs");
  if (plan.clippy) console.log(`[test:changed] Rust 另跑 ${CLIPPY_ARGS.join(" ")}`);
  if (dryRun) return 0;
  if (planIsEmpty(plan)) return report([]);
  const remote = env[HEAVY_ENV] !== "1" ? remoteConfig(env, undefined, { tests: true }) : null;
  if (remote) return runRemotely(plan, remote);
  return report(runPlan(plan));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.slice(2));
}
