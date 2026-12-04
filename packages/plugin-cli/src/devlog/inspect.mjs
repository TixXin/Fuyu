import { readFileSync } from "node:fs";
import { hostInfoFile } from "./read.mjs";

export const INSPECTOR_PORT = 9229;

export function readHostInfo(dataDir) {
  try {
    return JSON.parse(readFileSync(hostInfoFile(dataDir), "utf8"));
  } catch {
    return null;
  }
}

export function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error?.code === "EPERM";
  }
}

export function openInspector(dataDir, { debugProcess = (pid) => process._debugProcess(pid), alive = isAlive } = {}) {
  const file = hostInfoFile(dataDir);
  const info = readHostInfo(dataDir);
  if (!Number.isInteger(info?.pid)) throw new Error(`no plugin host has written ${file} yet: start Fuyu with a development plugin registered, or update Fuyu`);
  if (!alive(info.pid)) throw new Error(`the plugin host in ${file} (process ${info.pid}) is no longer running`);
  debugProcess(info.pid);
  return { pid: info.pid, node: info.node ?? null, port: INSPECTOR_PORT };
}
