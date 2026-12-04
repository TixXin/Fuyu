import { readFileSync } from "node:fs";
import { join } from "node:path";
import { isAlive } from "../devlog/inspect.mjs";
import { DEV_LOG_DIR } from "../devlog/read.mjs";

export const CONSOLE_FILE = "console.json";
export const CONSOLE_PROTOCOL = 1;
export const CONSOLE_WAIT_MS = 130_000;

export class ConsoleError extends Error {
  constructor(code, message, data) {
    super(message);
    this.code = code;
    if (data !== undefined) this.data = data;
  }
}

export function consoleFile(dataDir) {
  return join(dataDir, DEV_LOG_DIR, CONSOLE_FILE);
}

export function readConsole(dataDir, { alive = isAlive } = {}) {
  const file = consoleFile(dataDir);
  let info = null;
  try {
    info = JSON.parse(readFileSync(file, "utf8"));
  } catch {}
  const usable = Number.isInteger(info?.pid) && Number.isInteger(info?.port) && typeof info?.token === "string";
  if (!usable || !alive(info.pid)) {
    throw new ConsoleError("no-host", `no running Fuyu answers in ${file}: start Fuyu and run fuyu-plugin dev in the plugin folder (Fuyu opens the console only while a development plugin is registered; older versions of Fuyu have none)`);
  }
  if (info.protocol !== CONSOLE_PROTOCOL) throw new ConsoleError("old-host", `this Fuyu speaks console protocol ${info.protocol}, and this fuyu-plugin speaks ${CONSOLE_PROTOCOL}: update the older of the two`);
  return info;
}

export async function askHost(dataDir, body, { alive, fetchImpl = globalThis.fetch, timeoutMs = CONSOLE_WAIT_MS } = {}) {
  const info = readConsole(dataDir, { alive });
  let response;
  try {
    response = await fetchImpl(`http://127.0.0.1:${info.port}/v1`, {
      method: "POST",
      headers: { authorization: `Bearer ${info.token}`, "content-type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(timeoutMs),
    });
  } catch (error) {
    throw new ConsoleError("no-host", `the plugin host did not answer on 127.0.0.1:${info.port}: ${error?.message ?? error}`);
  }
  const answer = await response.json().catch(() => null);
  if (response.ok && answer) return answer;
  const error = answer?.error;
  throw new ConsoleError(error?.code ?? "failed", error?.message ?? `the plugin host answered HTTP ${response.status}`, error?.data);
}
