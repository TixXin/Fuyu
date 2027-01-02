import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, statSync, watch, writeFileSync } from "node:fs";
import { basename, join, relative, sep } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { runLogged } from "./build-log.mjs";
import { AGAIN, handOver, scriptsWork, takeOver } from "./keep.mjs";

const LIVE = "src/fuyu/app/shell/settings/live.json";
const BUNDLE = "src/fuyu/app/packaging/bundled.json";
const SCRIPTS = new Set(["dev", "watch", "keep", "installed", "build-log"].map((name) => `scripts/next/${name}.mjs`));
export const PARTLY = 3;
const SKIP = new Set(["target", "tests", "node_modules", ".git", "examples", "benches"]);

export function classify(file, plugins) {
  const path = file.replaceAll("\\", "/");
  const parts = path.split("/");
  if (SCRIPTS.has(path)) return "scripts";
  if (parts.some((part) => SKIP.has(part)) || /(^|\/)\.[^/]+$|(~|\.sw[px]|\.tmp|\.md)$/i.test(path)) return null;
  if (path === LIVE) return "layout";
  if (path.startsWith(LIVE + ".")) return null;
  if (path === BUNDLE) return "all";
  if (path.startsWith("src/fuyu/plugins/")) return plugins.has(parts[3]) ? "plugins" : null;
  if (path.startsWith("src/fuyu/app/")) return "host";
  if (/^(src\/fuyu\/(sdk\/|Cargo\.(toml|lock)$)|rust-toolchain\.toml$|\.cargo\/config\.toml$)/.test(path)) return "all";
  return null;
}

export function realChanges(began = Date.now()) {
  const seen = new Map();
  return (file) => {
    const status = statSync(file, { throwIfNoEntry: false });
    if (status?.isDirectory()) return false;
    const now = status ? status.ctimeMs : null;
    const before = seen.has(file) ? seen.get(file) : began;
    seen.set(file, now);
    if (now === null || before === null) return now !== before;
    return now > before;
  };
}

function observe(root, onFile) {
  const watching = [];
  const isChanged = realChanges();
  const listen = (folder, recursive) => {
    const dir = join(root, folder);
    if (!existsSync(dir)) return;
    const watcher = watch(dir, { recursive }, (_, name) => {
      if (!name) return;
      const file = join(dir, name);
      if (!isChanged(file)) return;
      onFile(relative(root, file).split(sep).join("/"));
    });
    watcher.on("error", (error) => console.error("[dev:next]", error.message));
    watching.push(watcher);
  };
  for (const folder of ["", ".cargo", "scripts/next", "src/fuyu", "src/fuyu/app"]) listen(folder, false);
  for (const folder of ["src/fuyu/sdk", "src/fuyu/plugins"]) listen(folder, true);
  for (const entry of readdirSync(join(root, "src/fuyu/app"), { withFileTypes: true })) {
    if (entry.isDirectory() && !SKIP.has(entry.name)) listen("src/fuyu/app/" + entry.name, true);
  }
  return () => watching.forEach((watcher) => watcher.close());
}

export function combine(previous, next) {
  return !previous || previous === next ? next : "all";
}

export function brokenIn(error, names) {
  if (!error) return new Set();
  const lines = error.split("\n");
  const named = names.filter((name) => lines.some((line) => line.startsWith(`${name}: `)));
  return new Set(named.length ? named : names);
}

function write(dir, name, value) {
  const temp = join(dir, name + ".tmp");
  writeFileSync(temp, value);
  renameSync(temp, join(dir, name));
}

function isSame(one, other) {
  return existsSync(one) && existsSync(other) && statSync(one).size === statSync(other).size && readFileSync(one).equals(readFileSync(other));
}

function launch(program, dir, env) {
  const child = spawn(program, [], { cwd: dir, env, stdio: "inherit" });
  const done = new Promise((resolve) => {
    child.once("error", (error) => {
      console.error("[dev:next]", error.message);
      resolve(1);
    });
    child.once("exit", (code) => resolve(code ?? 1));
  });
  return { child, done };
}

async function until(condition, timeout, label) {
  const end = Date.now() + timeout;
  while (!condition()) {
    if (Date.now() >= end) throw new Error(label);
    await wait(80);
  }
}

export function requireIdle(dev) {
  const lock = join(dev, "watch.pid");
  if (!existsSync(lock)) return;
  const pid = Number(readFileSync(lock, "utf8"));
  if (!Number.isSafeInteger(pid) || pid <= 0) throw new Error("Invalid watch.pid");
  try {
    process.kill(pid, 0);
  } catch (error) {
    if (error.code !== "ESRCH") throw error;
    rmSync(lock, { force: true });
    return;
  }
  throw new Error("已有监听会话 / Already watching");
}

export async function watchDevelopment({ root, dev, program, env, buildEnv, args, plugins, selected, publish, installed, script }) {
  mkdirSync(dev, { recursive: true });
  const lock = join(dev, "watch.pid");
  requireIdle(dev);
  writeFileSync(lock, String(process.pid), { flag: "wx" });
  process.once("exit", () => rmSync(lock, { force: true }));
  const taken = script ? takeOver(dev) : null;
  const dir = taken?.dir ?? mkdtempSync(join(dev, "watch-"));
  const stage = join(dir, "stage");
  const ready = join(dir, "ready");
  const errorFile = join(dir, "restart-error");
  const result = join(dir, "result");
  const at = (file) => join(root, file);
  const developed = () => plugins ? [...new Set([...selected, ...installed().keys()])] : [];
  const bundled = () => {
    try {
      return JSON.parse(readFileSync(at(BUNDLE), "utf8")).plugins;
    } catch {
      return [];
    }
  };
  const watched = () => new Set(plugins ? [...developed(), ...bundled()] : []);
  const mark = (kind, name) => join(dev, kind, "develop", name);
  const isLoaded = (name) => installed().get(name) === join(dev, "develop", name)
    && existsSync(mark("loaded", name)) && existsSync(mark("stamps", name))
    && readFileSync(mark("loaded", name), "utf8") === readFileSync(mark("stamps", name), "utf8");
  let current, builder, pending, timer, previewTimer, scriptTimer;
  let busy = false;
  let isOld = false;
  let closing = false;
  const preview = () => {
    try {
      write(dir, "layout.json", readFileSync(at(LIVE)));
    } catch (error) {
      console.error("[dev:next] 无法读取布局 / Cannot read layout:", error.message);
    }
  };
  const stopWatching = observe(root, (file) => {
    const change = classify(file, watched());
    if (change === "layout") {
      clearTimeout(previewTimer);
      previewTimer = setTimeout(preview, 80);
    } else if (change === "scripts") {
      clearTimeout(scriptTimer);
      scriptTimer = setTimeout(() => {
        isOld = true;
        if (!busy) renew();
      }, 800);
    } else if (change) {
      schedule(change);
    }
  });
  function rest() {
    closing = true;
    stopWatching();
    for (const one of [timer, previewTimer, scriptTimer]) clearTimeout(one);
  }
  function renew() {
    isOld = false;
    if (closing || !script) return;
    if (!scriptsWork(script)) {
      console.error("[dev:next] 监听脚本的新版有错，先用现在这份 / The new watcher does not run, keeping this one");
      return;
    }
    rest();
    if (current) handOver(dev, current.child.pid, dir);
    console.log("[dev:next] 监听脚本更新了，换上新的，岛不用重开 / Watcher updated in place");
    process.exit(AGAIN);
  }
  function finish(code) {
    if (closing) return;
    rest();
    builder?.child.kill();
    current?.child.kill();
    process.exitCode = code;
    process.off("SIGINT", interrupt);
    process.off("SIGTERM", interrupt);
    Promise.allSettled([current?.done, builder?.done]).then(() => {
      rmSync(dir, { recursive: true, force: true, maxRetries: 3 });
    });
  }
  function interrupt() {
    finish(0);
  }
  process.on("SIGINT", interrupt);
  process.on("SIGTERM", interrupt);

  function open() {
    rmSync(ready, { force: true });
    hold(launch(program, dev, { ...env, FUYU_NEXT_WATCH: dir }));
  }

  function hold(started) {
    current = started;
    started.done.then((code) => {
      if (current !== started || closing) return;
      if (!existsSync(ready)) console.error("[dev:next] 启动未接入监听，请检查是否已有开发版运行 / Watch session did not start");
      finish(code);
    });
    console.log("[dev:next] 正在监听源码和设置布局，按 Ctrl+C 退出 / Watching sources and settings");
  }

  async function restart() {
    await until(() => closing || existsSync(ready), 30000, "开发版还没有就绪 / App not ready");
    if (closing) return;
    const previous = current;
    rmSync(errorFile, { force: true });
    write(dir, "restart", "");
    let exited = false;
    previous.done.then(() => { exited = true; });
    current = undefined;
    try {
      await until(() => closing || exited || existsSync(errorFile), 20000, "重启超时，保留原进程 / Restart timed out");
      if (existsSync(errorFile)) throw new Error(readFileSync(errorFile, "utf8"));
    } catch (error) {
      rmSync(join(dir, "restart"), { force: true });
      current = previous;
      throw error;
    } finally {
      if (closing) previous.child.kill();
    }
  }

  async function update(plan) {
    if (!plan.bundled.length && !plan.develop.length) return;
    rmSync(result, { force: true });
    write(dir, "plugins.json", JSON.stringify(plan));
    await until(() => closing || existsSync(result), 180000, "插件加载超时 / Plugin reload timed out");
    if (closing) return;
    const error = readFileSync(result, "utf8");
    const broken = brokenIn(error, [...plan.bundled, ...plan.develop]);
    for (const group of ["develop", "bundled"]) {
      for (const name of plan[group]) if (broken.has(name)) rmSync(join(dev, "stamps", group, name), { force: true });
    }
    for (const name of plan.develop) {
      if (broken.has(name) || !existsSync(mark("stamps", name))) continue;
      mkdirSync(join(dev, "loaded", "develop"), { recursive: true });
      writeFileSync(mark("loaded", name), readFileSync(mark("stamps", name)));
    }
    if (error) throw new Error(error);
    console.log("[dev:next] 插件已更新 / Reloaded", [...plan.bundled, ...plan.develop].join(", "));
  }

  async function rebuild(part) {
    rmSync(stage, { recursive: true, force: true });
    const command = [...args, "--stage", stage, "--part", part];
    for (const name of part === "plugins" ? developed() : []) command.push("--plugin", name);
    let spawned;
    const done = runLogged(process.execPath, command, {
      cwd: root,
      env: buildEnv,
      dev,
      part,
      onSpawn: (child) => { spawned = child; },
    });
    builder = { child: spawned, done };
    const status = await done;
    builder = undefined;
    if (closing) return;
    if (pending) {
      pending = combine(pending, part);
      return;
    }
    if (status !== 0 && status !== PARTLY) throw new Error("编译失败，等待下次保存 / Build failed, waiting for changes");
    const first = !current;
    const made = join(stage, basename(program));
    const isKept = current && isSame(made, program);
    if (isKept) rmSync(made);
    const host = part !== "plugins" && !isKept;
    if (host && current) await restart();
    if (closing) return;
    const plan = publish(stage, first, dev, isLoaded);
    if (host) {
      open();
      await until(() => closing || existsSync(ready), 30000, "开发版未接入监听 / App not ready");
      if (closing) return;
      writeFileSync(join(dev, "watchable"), "1");
    }
    await update(plan);
  }

  function schedule(part) {
    if (closing) return;
    pending = combine(pending, part);
    clearTimeout(timer);
    timer = setTimeout(drain, 350);
  }

  async function drain() {
    if (busy || !pending || closing) return;
    busy = true;
    const part = !current ? "all" : pending;
    pending = undefined;
    try {
      await rebuild(part);
    } catch (error) {
      if (!closing) console.error("[dev:next]", error.message);
      if (!current && !closing && existsSync(program) && existsSync(join(dev, "watchable"))) open();
    } finally {
      busy = false;
      if (part === "all" && current && developed().length) pending = combine(pending, "plugins");
      if (isOld) renew();
      if (pending) schedule(pending);
    }
  }

  if (taken) hold(taken.app);
  preview();
  pending = "all";
  await drain();
}
