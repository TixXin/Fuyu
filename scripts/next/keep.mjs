import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

export const AGAIN = 4;
export const KEPT = "FUYU_NEXT_KEPT";
const NOTE = "handover.json";

export function keepRunning(script, argv, env) {
  let child;
  const run = (kept) => {
    child = spawn(process.execPath, [script, ...argv], { stdio: "inherit", env: { ...env, [KEPT]: kept } });
    child.once("error", (error) => {
      console.error("[dev:next]", error.message);
      process.exit(1);
    });
    child.once("exit", (code) => code === AGAIN ? run("again") : process.exit(code ?? 1));
  };
  process.on("SIGINT", () => {});
  process.on("SIGTERM", () => child.kill("SIGTERM"));
  run("first");
}

export function scriptsWork(script) {
  return spawnSync(process.execPath, [script, "--help"], { stdio: ["ignore", "ignore", "inherit"] }).status === 0;
}

function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

export function handOver(dev, pid, dir) {
  writeFileSync(join(dev, NOTE), JSON.stringify({ pid, dir }));
}

export function takeOver(dev) {
  const note = join(dev, NOTE);
  if (!existsSync(note)) return null;
  const { pid, dir } = JSON.parse(readFileSync(note, "utf8"));
  rmSync(note, { force: true });
  if (!Number.isSafeInteger(pid) || pid <= 0 || dirname(dir) !== dev || !existsSync(join(dir, "ready")) || !isAlive(pid)) return null;
  const done = (async () => {
    while (isAlive(pid)) await wait(200);
    return 0;
  })();
  const kill = () => {
    if (isAlive(pid)) process.kill(pid);
  };
  return { dir, app: { child: { pid, kill }, done } };
}
