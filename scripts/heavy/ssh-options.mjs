import { mkdirSync, readdirSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const BASE = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4"];
const CHANNELS = 6;
const ENOUGH_OPEN = 4;
const SOCKET_PATH_LIMIT = 80;

export function sshOptions({ pid = process.pid, platform = process.platform, home = os.homedir(), makeDir = (dir) => mkdirSync(dir, { recursive: true, mode: 0o700 }), list = readdirSync } = {}) {
  const dir = path.posix.join(home, ".cache", "fuyu-heavy", "ssh");
  if (platform === "win32" || /\s/.test(dir) || dir.length > SOCKET_PATH_LIMIT) return [...BASE];
  let open;
  try {
    makeDir(dir);
    open = [...new Set(list(dir).map((name) => /^([0-9])-[^.]+$/.exec(name)?.[1]).filter(Boolean))].sort();
  } catch {
    return [...BASE];
  }
  const channel = open.length >= ENOUGH_OPEN ? open[pid % open.length] : pid % CHANNELS;
  const socket = path.posix.join(dir, `${channel}-%n`);
  return [...BASE, "-o", "ControlMaster=auto", "-o", `ControlPath=${socket}`, "-o", "ControlPersist=2h"];
}
