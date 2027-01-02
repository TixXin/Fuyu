import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { runLogged } from "./build-log.mjs";
import { dataFolder, followInstalled } from "./installed.mjs";
import { KEPT, keepRunning } from "./keep.mjs";
import { PARTLY, requireIdle, watchDevelopment } from "./watch.mjs";

const HERE = fileURLToPath(import.meta.url);
const ROOT = resolve(dirname(HERE), "..", "..");
const NEXT = join(ROOT, "src", "fuyu");
const APP_TARGET = join(NEXT, "app", "target", "agents");
const SDK_TARGET = join(NEXT, "target", "agents");
const DEV = join(NEXT, "app", "target", "dev");
const EXE = process.platform === "win32" ? ".exe" : "";
const PAGE = join("page", `fuyu-page${EXE}`);
const PROGRAM = process.platform === "darwin" ? "Fuyu" : `fuyu-next${EXE}`;

const DRAWS_THE_SCREEN = [
  "gpui", "gpui-base", "gpui_platform", "gpui_platform_apple", "gpui_platform_macos", "gpui_platform_windows", "gpui_refineable",
  "gpui_renderer_d3d11", "gpui_renderer_metal", "gpui_scheduler", "gpui_shared_string", "gpui_sum_tree", "gpui_util",
  "etagere", "lyon_geom", "lyon_path", "resvg", "taffy", "tiny-skia", "tiny-skia-path", "usvg",
];

const HELP = `pnpm dev:next [--no-watch] [--plugin <id>] [--no-plugins] [--build-only] [--win] [--page]

  在本机编译并启动新版浮屿的开发版，只重编改过的部分。按 Ctrl+C 退出。
  默认监听源码，设置布局就地刷新，主程序编译成功后自动重启。开一次就行，监听脚本自己更新了也会接着用。
  开发版里开着的官方插件自动用本地源码，保存后就地换上；关着的不编。
  --no-watch     只启动一次，关闭自动刷新
  --plugin <id>  另外开发一个没装或关着的插件（文件夹名，可重复）
  --no-plugins   只编主程序，插件用上次编好的
  --build-only   只编译，不启动
  --page         连同原生页面的小程序一起编，插件的 native_page 才会生效；改了 src/fuyu/page 要重开
  --win          Mac 上用：转到远程 Windows 编译；编出来的是 Windows 版，留在那边，不启动`;

export function filesUnder(dir, skip = new Set(["target", "node_modules", "tests"])) {
  if (!existsSync(dir)) return [];
  if (statSync(dir).isFile()) return [dir];
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => !skip.has(entry.name))
    .flatMap((entry) => (entry.isDirectory() ? filesUnder(join(dir, entry.name), skip) : [join(dir, entry.name)]))
    .sort();
}

export function stampOf(places, base) {
  const hash = createHash("sha256");
  for (const file of places.flatMap((place) => filesUnder(place))) {
    hash.update(relative(base, file).replaceAll("\\", "/")).update("\0").update(readFileSync(file)).update("\0");
  }
  return hash.digest("hex");
}

export function staleOnes(names, { stampFor, builtStamp }) {
  return names.filter((name) => builtStamp(name) !== stampFor(name));
}

export function buildEnvironment(env, incremental = false) {
  return { ...env, CARGO_INCREMENTAL: incremental ? "1" : "0" };
}

function run(command, args, env = process.env, incremental = false) {
  const result = spawnSync(command, args, { cwd: ROOT, stdio: "inherit", env: buildEnvironment(env, incremental) });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} ${args.join(" ")} 没成功（${result.status}）`);
}

export function cargoArgs(manifest, name, target, optimized = []) {
  const faster = optimized.flatMap((library) => ["--config", `profile.dev.package.${library}.opt-level=3`]);
  return ["build", ...faster, "--manifest-path", manifest, "-p", name, "--target-dir", target];
}

function cargo(manifest, name, target) {
  const app = target === APP_TARGET;
  run("cargo", cargoArgs(manifest, name, target, app ? DRAWS_THE_SCREEN : []), process.env, app);
}

function put(from, to) {
  mkdirSync(dirname(to), { recursive: true });
  try {
    copyFileSync(from, to);
  } catch (error) {
    if (error.code === "EBUSY" || error.code === "EPERM" || error.code === "EACCES") throw new Error("开发版还开着，先从托盘退出它再跑这条命令", { cause: error });
    throw error;
  }
}

function validPlugin(name) {
  if (!/^[a-zA-Z0-9_-]+$/.test(name) || !existsSync(join(NEXT, "plugins", name, "Cargo.toml"))) {
    throw new Error(`未知插件 / Unknown plugin: ${name}`);
  }
  return name;
}

function buildPlugins(cli, stage, selected) {
  const names = JSON.parse(readFileSync(join(NEXT, "app", "packaging", "bundled.json"), "utf8")).plugins.map(validPlugin);
  const develop = selected.filter((name) => !names.includes(name));
  const all = [...names, ...develop];
  const shared = stampOf([join(NEXT, "sdk"), join(NEXT, "Cargo.toml"), join(NEXT, "Cargo.lock"), join(ROOT, "rust-toolchain.toml")], ROOT);
  const wanted = new Map(all.map((name) => [name, `${shared}\n${stampOf([join(NEXT, "plugins", name)], ROOT)}`]));
  const group = (name) => names.includes(name) ? "bundled" : "develop";
  const record = (name) => join(DEV, "stamps", group(name), name);
  const stale = staleOnes(all, {
    stampFor: (name) => wanted.get(name),
    builtStamp: (name) => existsSync(record(name)) && existsSync(join(DEV, group(name), name, "plugin.wasm")) ? readFileSync(record(name), "utf8") : null,
  });
  const failed = [];
  for (const [index, name] of stale.entries()) {
    const folder = join(stage, group(name), name);
    const kept = join(DEV, "built", name);
    const keptStamp = `${kept}.stamp`;
    if (existsSync(kept) && existsSync(keptStamp) && readFileSync(keptStamp, "utf8") === wanted.get(name)) {
      cpSync(kept, folder, { recursive: true });
      continue;
    }
    console.log(`[dev:next] 插件 ${index + 1}/${stale.length}：${name}`);
    mkdirSync(dirname(folder), { recursive: true });
    try {
      run(cli, ["plugin", "build", join("src", "fuyu", "plugins", name), "--out", folder, "--target-dir", SDK_TARGET]);
      rmSync(keptStamp, { force: true });
      rmSync(kept, { recursive: true, force: true });
      cpSync(folder, kept, { recursive: true });
      writeFileSync(keptStamp, wanted.get(name));
    } catch (error) {
      if (group(name) === "bundled") throw error;
      rmSync(folder, { recursive: true, force: true });
      failed.push(name);
    }
  }
  const stamps = stale.filter((name) => !failed.includes(name)).map((name) => [group(name), name, wanted.get(name)]);
  writeFileSync(join(stage, "packages.json"), JSON.stringify({ names, develop, stamps }));
  console.log(`[dev:next] 编了 ${stamps.length} 个插件，共 ${all.length} 个`);
  if (failed.length) {
    console.error(`[dev:next] 没编过的插件，先用上一版 / Plugins that did not build: ${failed.join(", ")}`);
    process.exitCode = PARTLY;
  }
}

function build({ plugins, stage, part, selected, page }) {
  mkdirSync(stage, { recursive: true });
  if (part !== "plugins") {
    cargo(join("src", "fuyu", "app", "Cargo.toml"), "app-fuyu", APP_TARGET);
    put(join(APP_TARGET, "debug", `fuyu${EXE}`), join(stage, PROGRAM));
  }
  if (part === "all" || !existsSync(join(DEV, "bin", `fuyu${EXE}`))) {
    cargo(join("src", "fuyu", "Cargo.toml"), "fuyu-command", SDK_TARGET);
    put(join(SDK_TARGET, "debug", `fuyu${EXE}`), join(stage, "bin", `fuyu${EXE}`));
  }
  if (page && (part === "all" || !existsSync(join(DEV, PAGE)))) {
    cargo(join("src", "fuyu", "page", "Cargo.toml"), "fuyu-page", SDK_TARGET);
    put(join(SDK_TARGET, "debug", `fuyu-page${EXE}`), join(stage, PAGE));
  }
  if (plugins && part !== "host") {
    const cli = join("bin", `fuyu${EXE}`);
    buildPlugins(existsSync(join(stage, cli)) ? join(stage, cli) : join(DEV, cli), stage, selected);
  }
}

export function publish(stage, first, dev = DEV, isLoaded = () => !first) {
  const plan = { bundled: [], develop: [] };
  const packages = join(stage, "packages.json");
  const manifest = existsSync(packages) ? JSON.parse(readFileSync(packages, "utf8")) : null;
  const backups = [];
  const replace = (name) => {
    const from = join(stage, name);
    const to = join(dev, name);
    const old = join(stage, "old", name);
    mkdirSync(dirname(to), { recursive: true });
    if (existsSync(to)) {
      mkdirSync(dirname(old), { recursive: true });
      renameSync(to, old);
    }
    backups.push(() => {
      if (existsSync(to)) renameSync(to, from);
      if (existsSync(old)) renameSync(old, to);
    });
    if (existsSync(from)) renameSync(from, to);
  };
  try {
    if (manifest) {
      const bundled = join(dev, "bundled");
      if (existsSync(bundled)) {
        for (const name of readdirSync(bundled)) if (!manifest.names.includes(name)) replace(join("bundled", name));
      }
      for (const [group, name, stamp] of manifest.stamps) {
        const path = join(group, name);
        const before = join(dev, path);
        if (!first || existsSync(before)) plan[group].push(name);
        replace(path);
        const record = join("stamps", group, name);
        mkdirSync(dirname(join(stage, record)), { recursive: true });
        writeFileSync(join(stage, record), stamp);
        replace(record);
      }
      plan.develop = manifest.develop.filter((name) => existsSync(join(dev, "develop", name)) && (plan.develop.includes(name) || !isLoaded(name)));
    }
    for (const file of [join("bin", `fuyu${EXE}`), PAGE, PROGRAM]) {
      if (existsSync(join(stage, file))) replace(file);
    }
  } catch (error) {
    for (const undo of backups.reverse()) undo();
    throw error;
  }
  rmSync(stage, { recursive: true, force: true });
  return plan;
}

function once(options) {
  mkdirSync(DEV, { recursive: true });
  const stage = mkdtempSync(join(DEV, "build-"));
  try {
    build({ ...options, stage, part: "all" });
    const plan = publish(stage, true);
    const changed = join(DEV, "changed");
    rmSync(changed, { recursive: true, force: true });
    for (const name of plan.bundled) cpSync(join(DEV, "bundled", name), join(changed, name), { recursive: true });
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }
}

export function environment(env, own, page) {
  const byAgent = env.CLAUDECODE || env.FUYU_NEXT_HOME || env.FUYU_USER_HOME;
  return { ...env, ...(byAgent || !own ? {} : { FUYU_USER_HOME: own }), ...(page ? { FUYU_NEXT_PAGE: page } : {}) };
}

export function route({ win, buildOnly, env, platform }) {
  if (platform === "win32") return { env: { ...env }, launch: !buildOnly };
  const { FUYU_HEAVY_REMOTE, ...rest } = env;
  return win ? { env: rest, launch: false } : { env: { ...rest, FUYU_HEAVY_REMOTE: "off" }, launch: !buildOnly };
}

function start(page) {
  const changed = join(DEV, "changed");
  const fresh = existsSync(changed) && readdirSync(changed).length > 0;
  const own = process.platform === "win32" ? process.env.USERPROFILE : process.env.HOME;
  const env = { ...environment(process.env, own, page), ...(fresh ? { FUYU_NEXT_PLUGINS: changed } : {}) };
  console.log("[dev:next] 开好了，岛在屏幕顶部中间。按 Ctrl+C 退出。");
  const child = spawn(join(DEV, PROGRAM), [], { cwd: DEV, stdio: "inherit", env });
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => child.kill());
  child.on("error", (error) => {
    console.error(`[dev:next] 没开起来：${error.message}`);
    process.exit(1);
  });
  child.on("exit", (code) => process.exit(code ?? 0));
}

async function main() {
  const { values } = parseArgs({
    options: {
      watch: { type: "boolean" }, stage: { type: "string" }, part: { type: "string" },
      plugin: { type: "string", multiple: true, default: [] }, "no-watch": { type: "boolean" },
      "no-plugins": { type: "boolean" }, "build-only": { type: "boolean" }, win: { type: "boolean" }, page: { type: "boolean" }, inside: { type: "boolean" }, help: { type: "boolean", short: "h" } },
  });
  if (values.help) return console.log(HELP);
  if (values.watch && (values["no-watch"] || values.win || values["build-only"])) throw new Error("--watch 与其他模式冲突 / Conflicting options");
  const selected = [...new Set(values.plugin.map(validPlugin))];
  const plugins = !values["no-plugins"];
  if (selected.length && (!plugins || values["no-watch"] || values.win || values["build-only"])) throw new Error("--plugin 只能用于本机监听模式 / --plugin needs watch mode");
  if (values.inside) {
    if (!values.stage) return once({ plugins, selected, page: values.page });
    const stage = resolve(values.stage);
    if (dirname(dirname(stage)) !== DEV || !["host", "all", "plugins"].includes(values.part)) throw new Error("Invalid development build");
    return build({ plugins, selected, stage, part: values.part, page: values.page });
  }
  if ((values["build-only"] || values["no-watch"]) && !values.win) requireIdle(DEV);
  const args = ["scripts/heavy/heavy.mjs", "--label", "dev-next", "--", "node", "scripts/next/dev.mjs", "--inside"];
  if (values["no-plugins"]) args.push("--no-plugins");
  if (values.page) args.push("--page");
  const page = values.page ? join(DEV, PAGE) : undefined;
  const { env, launch } = route({ win: values.win, buildOnly: values["build-only"], env: process.env, platform: process.platform });
  if (launch && !values["no-watch"]) {
    if (!process.env[KEPT]) return keepRunning(HERE, process.argv.slice(2), process.env);
    const own = process.platform === "win32" ? process.env.USERPROFILE : process.env.HOME;
    return watchDevelopment({
      root: ROOT, dev: DEV, program: join(DEV, PROGRAM),
      env: environment(process.env, own, page), buildEnv: buildEnvironment(env),
      args, plugins, selected, publish, script: HERE,
      installed: followInstalled(dataFolder(process.env, process.platform), join(NEXT, "plugins")),
    });
  }
  try {
    const code = await runLogged(process.execPath, args, { cwd: ROOT, env: buildEnvironment(env), dev: DEV, part: "all" });
    if (code !== 0) throw new Error(`${process.execPath} ${args.join(" ")} 没成功（${code}）`);
  } catch (error) {
    if (!launch || !existsSync(join(DEV, PROGRAM))) throw error;
    console.error(`[dev:next] 这次没编过（可能有会话正改到一半），先开上次编好的那份。${error.message}`);
  }
  if (launch) start(page);
}

if (process.argv[1] && resolve(process.argv[1]) === HERE) {
  try {
    await main();
  } catch (error) {
    console.error(`[dev:next] ${error.message}`);
    process.exit(1);
  }
}
