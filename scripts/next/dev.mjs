import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const HERE = fileURLToPath(import.meta.url);
const ROOT = resolve(dirname(HERE), "..", "..");
const NEXT = join(ROOT, "src", "fuyu");
const APP_TARGET = join(NEXT, "app", "target", "agents");
const SDK_TARGET = join(NEXT, "target", "agents");
const DEV = join(NEXT, "app", "target", "dev");
const EXE = process.platform === "win32" ? ".exe" : "";
const BUILD_ENV = { CARGO_PROFILE_DEV_DEBUG: "0", CARGO_PROFILE_TEST_DEBUG: "0", CARGO_INCREMENTAL: "0" };

const HELP = `pnpm dev:next [--no-plugins] [--build-only] [--win]

  在本机编译并启动新版浮屿的开发版，只重编改过的部分。按 Ctrl+C 退出。
  --no-plugins   只编主程序，插件用上次编好的
  --build-only   只编译，不启动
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

function run(command, args, env = process.env) {
  const result = spawnSync(command, args, { cwd: ROOT, stdio: "inherit", env: { ...env, ...BUILD_ENV } });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} ${args.join(" ")} 没成功（${result.status}）`);
}

function cargo(manifest, name, target) {
  run("cargo", ["build", "--manifest-path", manifest, "-p", name, "--target-dir", target]);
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

function buildPlugins(cli) {
  const names = JSON.parse(readFileSync(join(NEXT, "app", "packaging", "bundled.json"), "utf8")).plugins;
  const bundled = join(DEV, "bundled");
  const stamps = join(DEV, "stamps");
  const changed = join(DEV, "changed");
  mkdirSync(stamps, { recursive: true });
  rmSync(changed, { recursive: true, force: true });
  mkdirSync(changed, { recursive: true });
  if (existsSync(bundled)) {
    for (const name of readdirSync(bundled)) if (!names.includes(name)) rmSync(join(bundled, name), { recursive: true, force: true });
  }
  const shared = stampOf([join(NEXT, "sdk"), join(NEXT, "Cargo.toml"), join(NEXT, "Cargo.lock"), join(ROOT, "rust-toolchain.toml")], ROOT);
  const wanted = new Map(names.map((name) => [name, `${shared}\n${stampOf([join(NEXT, "plugins", name)], ROOT)}`]));
  const record = (name) => join(stamps, name);
  const stale = staleOnes(names, {
    stampFor: (name) => wanted.get(name),
    builtStamp: (name) => (existsSync(record(name)) && existsSync(join(bundled, name, "plugin.wasm")) ? readFileSync(record(name), "utf8") : null),
  });
  for (const [index, name] of stale.entries()) {
    const folder = join(bundled, name);
    const before = existsSync(join(folder, "plugin.wasm")) ? stampOf([folder], folder) : null;
    console.log(`[dev:next] 插件 ${index + 1}/${stale.length}：${name}`);
    run(cli, ["plugin", "build", join("src", "fuyu", "plugins", name), "--out", folder, "--target-dir", SDK_TARGET]);
    if (before && before !== stampOf([folder], folder)) cpSync(folder, join(changed, name), { recursive: true });
    writeFileSync(record(name), wanted.get(name));
  }
  console.log(stale.length ? `[dev:next] 编了 ${stale.length} 个插件，共 ${names.length} 个` : `[dev:next] ${names.length} 个插件都没变`);
}

function build({ plugins }) {
  cargo(join("src", "fuyu", "app", "Cargo.toml"), "app-fuyu", APP_TARGET);
  cargo(join("src", "fuyu", "Cargo.toml"), "fuyu-command", SDK_TARGET);
  const cli = join(SDK_TARGET, "debug", `fuyu${EXE}`);
  put(join(APP_TARGET, "debug", `fuyu${EXE}`), join(DEV, `fuyu-next${EXE}`));
  put(cli, join(DEV, "bin", `fuyu${EXE}`));
  if (plugins) buildPlugins(cli);
}

export function environment(env, own) {
  const byAgent = env.CLAUDECODE || env.FUYU_NEXT_HOME || env.FUYU_USER_HOME;
  return byAgent || !own ? { ...env } : { ...env, FUYU_USER_HOME: own };
}

export function route({ win, buildOnly, env, platform }) {
  if (platform === "win32") return { env: { ...env }, launch: !buildOnly };
  const { FUYU_HEAVY_REMOTE, ...rest } = env;
  return win ? { env: rest, launch: false } : { env: { ...rest, FUYU_HEAVY_REMOTE: "off" }, launch: !buildOnly };
}

function start() {
  const changed = join(DEV, "changed");
  const fresh = existsSync(changed) && readdirSync(changed).length > 0;
  const own = process.platform === "win32" ? process.env.USERPROFILE : process.env.HOME;
  const env = { ...environment(process.env, own), ...(fresh ? { FUYU_NEXT_PLUGINS: changed } : {}) };
  console.log("[dev:next] 开好了，岛在屏幕顶部中间。按 Ctrl+C 退出。");
  const child = spawn(join(DEV, `fuyu-next${EXE}`), [], { cwd: DEV, stdio: "inherit", env });
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => child.kill());
  child.on("error", (error) => {
    console.error(`[dev:next] 没开起来：${error.message}`);
    process.exit(1);
  });
  child.on("exit", (code) => process.exit(code ?? 0));
}

function main() {
  const { values } = parseArgs({
    options: { "no-plugins": { type: "boolean" }, "build-only": { type: "boolean" }, win: { type: "boolean" }, inside: { type: "boolean" }, help: { type: "boolean", short: "h" } },
  });
  if (values.help) return console.log(HELP);
  if (values.inside) return build({ plugins: !values["no-plugins"] });
  const args = ["scripts/heavy/heavy.mjs", "--label", "dev-next", "--", "node", "scripts/next/dev.mjs", "--inside"];
  if (values["no-plugins"]) args.push("--no-plugins");
  const { env, launch } = route({ win: values.win, buildOnly: values["build-only"], env: process.env, platform: process.platform });
  try {
    run(process.execPath, args, env);
  } catch (error) {
    if (!launch || !existsSync(join(DEV, `fuyu-next${EXE}`))) throw error;
    console.error(`[dev:next] 这次没编过（可能有会话正改到一半），先开上次编好的那份。${error.message}`);
  }
  if (launch) start();
}

if (process.argv[1] && resolve(process.argv[1]) === HERE) {
  try {
    main();
  } catch (error) {
    console.error(`[dev:next] ${error.message}`);
    process.exit(1);
  }
}
