import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { alive } from "./queue.mjs";

const BASE = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4"];
export const CHANNELS = 8;
export const PER_CHANNEL = 8;
const ENOUGH_OPEN = 6;
const SOCKET_PATH_LIMIT = 80;

const socketDir = (home) => path.posix.join(home, ".cache", "fuyu-heavy", "ssh");

export function sshOptions({ pid = process.pid, platform = process.platform, home = os.homedir(), makeDir = (dir) => mkdirSync(dir, { recursive: true, mode: 0o700 }), list = readdirSync, read = (file) => readFileSync(file, "utf8"), isAlive = alive, remove = (file) => rmSync(file, { force: true }), avoid = [] } = {}) {
  const dir = socketDir(home);
  if (platform === "win32" || /\s/.test(dir) || dir.length > SOCKET_PATH_LIMIT) return [...BASE];
  let names;
  try {
    makeDir(dir);
    names = list(dir);
  } catch {
    return [...BASE];
  }
  const open = new Set(names.map((name) => /^([0-9])-[^.]+$/.exec(name)?.[1]).filter(Boolean).map(Number));
  const load = new Array(CHANNELS).fill(0);
  for (const name of names) {
    const holder = Number(/^lease-(\d+)$/.exec(name)?.[1]);
    if (!holder) continue;
    const file = path.posix.join(dir, name);
    try {
      if (!isAlive(holder)) {
        remove(file);
        continue;
      }
      const channel = /^[0-9]$/.exec(String(read(file)).trim());
      if (channel && Number(channel[0]) < CHANNELS) load[Number(channel[0])] += 1;
    } catch {}
  }
  const every = Array.from({ length: CHANNELS }, (_, index) => index);
  const usable = every.filter((index) => !avoid.includes(index));
  const choices = usable.length ? usable : every;
  const roomy = choices.filter((index) => open.has(index) && load[index] < PER_CHANNEL);
  const unopened = choices.filter((index) => !open.has(index));
  const lightest = Math.min(...choices.map((index) => load[index]));
  const pool = !avoid.length && open.size < ENOUGH_OPEN && unopened.length ? unopened : roomy.length ? roomy : unopened.length ? unopened : choices.filter((index) => load[index] === lightest);
  const socket = path.posix.join(dir, `${pool[pid % pool.length]}-%n`);
  return [...BASE, "-o", "ControlMaster=auto", "-o", `ControlPath=${socket}`, "-o", "ControlPersist=2h"];
}

export function channelOf(options) {
  const found = options.map((option) => /^ControlPath=.*\/(\d)-%n$/.exec(option)).find(Boolean);
  return found ? Number(found[1]) : null;
}

export function takeLease(options, { pid = process.pid, home = os.homedir() } = {}) {
  const channel = channelOf(options);
  if (channel === null) return () => {};
  const file = path.join(socketDir(home), `lease-${pid}`);
  try {
    writeFileSync(file, String(channel));
  } catch {
    return () => {};
  }
  return () => rmSync(file, { force: true });
}
