import { appendFileSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync } from "node:fs";
import { join } from "node:path";
import { readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";

export const SETTINGS_FILE = "error-reports.json";
export const LOG_FILE = "error-reports.jsonl";
export const LOG_LIMIT = 256 * 1024;
export const REPEAT_MS = 60 * 60 * 1000;
export const HOURLY_LIMIT = 30;
export const SEND_TIMEOUT_MS = 5000;

const CODE = /^[A-Z][A-Z0-9_]{2,39}$/;
const NAME = /^[A-Z][A-Za-z]{1,30}Error$/;
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function errorCodeOf(error) {
  if (typeof error?.code === "string" && CODE.test(error.code)) return error.code;
  if (typeof error?.name === "string" && NAME.test(error.name)) return error.name;
  return "Error";
}

export function normalizeEndpoint(value) {
  if (typeof value !== "string") return "";
  try {
    const url = new URL(value.trim());
    return url.protocol === "https:" && !url.username && !url.password ? url.href : "";
  } catch {
    return "";
  }
}

export function normalizeSettings(raw) {
  return { enabled: isObject(raw) && raw.enabled === true, endpoint: isObject(raw) ? normalizeEndpoint(raw.endpoint) : "" };
}

function parseSettings(raw) {
  if (!isObject(raw)) throw new Error("it is not a settings file");
  return normalizeSettings(raw);
}

function readLines(file) {
  if (!existsSync(file)) return [];
  return readFileSync(file, "utf8").split("\n").filter((line) => line.trim());
}

export function createErrorReports({ dataDir, hostVersion, platform, versionOf = () => null, fetchImpl = globalThis.fetch, now = Date.now }) {
  const settingsFile = join(dataDir, SETTINGS_FILE);
  const logFile = join(dataDir, LOG_FILE);
  const recent = new Map();
  let sentAt = [];

  const settings = () => readDataFile(settingsFile, parseSettings, { now }).value ?? normalizeSettings(null);

  const lines = () => [...readLines(`${logFile}.old`), ...readLines(logFile)];

  const status = () => {
    const entries = lines();
    let lastAt = null;
    try {
      lastAt = JSON.parse(entries.at(-1) ?? "null")?.at ?? null;
    } catch {
      lastAt = null;
    }
    return { ...settings(), count: entries.length, lastAt };
  };

  const append = (entry) => {
    mkdirSync(dataDir, { recursive: true });
    const line = `${JSON.stringify(entry)}\n`;
    let size = 0;
    try {
      size = statSync(logFile).size;
    } catch {
      size = 0;
    }
    if (size + line.length > LOG_LIMIT && size > 0) renameSync(logFile, `${logFile}.old`);
    appendFileSync(logFile, line);
  };

  const send = (endpoint, entry) => {
    const stamp = now();
    sentAt = sentAt.filter((at) => stamp - at < REPEAT_MS);
    if (sentAt.length >= HOURLY_LIMIT || typeof fetchImpl !== "function") return;
    sentAt.push(stamp);
    try {
      void Promise.resolve(fetchImpl(endpoint, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(entry),
        signal: AbortSignal.timeout(SEND_TIMEOUT_MS),
        redirect: "error",
      })).catch(() => undefined);
    } catch {
      return;
    }
  };

  return {
    status,
    configure(params) {
      const current = settings();
      const next = {
        enabled: typeof params?.enabled === "boolean" ? params.enabled : current.enabled,
        endpoint: typeof params?.endpoint === "string" ? normalizeEndpoint(params.endpoint) : current.endpoint,
      };
      if (typeof params?.endpoint === "string" && params.endpoint.trim() !== "" && next.endpoint === "") throw new TypeError("the report address must be an https address without a password");
      writeDataFile(settingsFile, `${JSON.stringify(next, null, 2)}\n`, parseSettings, { now });
      return status();
    },
    record(plugin, error) {
      const { enabled, endpoint } = settings();
      if (!enabled || typeof plugin !== "string") return false;
      const version = versionOf(plugin);
      if (typeof version !== "string" || !version) return false;
      const code = errorCodeOf(error);
      const key = `${plugin}|${version}|${code}`;
      const stamp = now();
      if (stamp - (recent.get(key) ?? -Infinity) < REPEAT_MS) return false;
      recent.set(key, stamp);
      const entry = { at: new Date(stamp).toISOString(), plugin, version, host: hostVersion, os: platform, code };
      try {
        append(entry);
      } catch {
        return false;
      }
      if (endpoint) send(endpoint, entry);
      return true;
    },
    export() {
      const entries = lines();
      return { text: entries.length ? `${entries.join("\n")}\n` : "", count: entries.length };
    },
    clear() {
      rmSync(logFile, { force: true });
      rmSync(`${logFile}.old`, { force: true });
      return status();
    },
  };
}
