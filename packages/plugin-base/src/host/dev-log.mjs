import { appendFileSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { currentPlugin } from "./access.mjs";
import { blame } from "./blame.mjs";

export const DEV_LOG_DIR = "dev-logs";
export const DEV_LOG_HOST = "host.json";
export const DEV_LOG_DIAGNOSIS = "diagnosis.json";
export const DEV_LOG_LIMIT = 1024 * 1024;
const CONSOLE = { log: "info", info: "info", debug: "debug", trace: "debug", warn: "warn", error: "error" };
const LEVELS = new Set(["error", "warn", "info", "debug"]);
const WINDOW_SOURCES = new Set(["console", "error", "rejection", "load"]);
const WINDOW_NAME = /^[a-z][a-z0-9-]{0,63}$/;
export const WINDOW_TEXT_LIMIT = 8000;
export const WINDOW_BATCH_LIMIT = 200;
export const RECENT_LINES = 200;
const DIAGNOSIS_RETRY_MS = 200;
export const WITHHELD = "its details in Fuyu's plugin settings say why";
export const CONSOLE_ONLY_KINDS = new Set(["call"]);

export function devLogFile(dataDir, id) {
  return join(dataDir, DEV_LOG_DIR, `${encodeURIComponent(id)}.jsonl`);
}

function text(value) {
  if (value instanceof Error) return value.stack ?? `${value.name}: ${value.message}`;
  return typeof value === "string" ? value : String(value);
}

function formatted(args) {
  return process.getBuiltinModule("node:util").format(...args);
}

const sinks = new Set();
let original = null;

function patchConsole() {
  if (original) return;
  original = {};
  for (const method of Object.keys(CONSOLE)) {
    const call = console[method];
    original[method] = call;
    console[method] = function (...args) {
      const plugin = currentPlugin();
      if (plugin) for (const sink of sinks) sink(plugin, CONSOLE[method], args);
      return call.apply(this, args);
    };
  }
}

function unpatchConsole() {
  if (!original || sinks.size > 0) return;
  Object.assign(console, original);
  original = null;
}

function withoutWords(entry) {
  const kept = { ...entry };
  delete kept.detail;
  for (const field of ["error", "reason"]) if (field in kept) kept[field] = WITHHELD;
  return kept;
}

export function forwardConsole(isDev, send) {
  const sink = (plugin, level, args) => {
    if (isDev(plugin)) send({ plugin, level, text: formatted(args).slice(0, WINDOW_TEXT_LIMIT) });
  };
  sinks.add(sink);
  patchConsole();
  return () => {
    sinks.delete(sink);
    unpatchConsole();
  };
}

export class DevLog {
  constructor({ dir, ctx, limit = DEV_LOG_LIMIT, info = () => ({ pid: process.pid, node: process.versions.node }) }) {
    this.dir = dir;
    this.ctx = ctx;
    this.limit = limit;
    this.info = info;
    this.folder = join(dir, DEV_LOG_DIR);
    this.sizes = new Map();
    this.states = new Map();
    this.seen = new WeakSet();
    this.faults = new Map();
    this.unseen = new Map();
    this.problems = new Map();
    this.hostWritten = false;
    this.diagnosisText = null;
    this.diagnosisRetry = null;
  }

  entries() {
    return this.ctx.loader ? [...this.ctx.loader.entries()] : [];
  }

  devIds() {
    return this.entries()
      .filter((entry) => entry.options.source === "dev")
      .map((entry) => entry.options.id);
  }

  isDev(id) {
    return Boolean(id) && this.devIds().includes(id);
  }

  write(id, record) {
    if (!this.isDev(id)) return false;
    try {
      mkdirSync(this.folder, { recursive: true });
      this.writeHost();
      const file = devLogFile(this.dir, id);
      const at = Date.now();
      const line = `${JSON.stringify({ at, ...record })}\n`;
      let size = this.sizes.get(file);
      if (size === undefined) {
        try {
          size = statSync(file).size;
        } catch {
          size = 0;
        }
      }
      if (size + line.length > this.limit && size > 0) {
        renameSync(file, `${file}.old`);
        size = 0;
      }
      appendFileSync(file, line);
      this.sizes.set(file, size + Buffer.byteLength(line));
      if (record.level === "error") {
        const seen = this.unseen.get(id);
        this.unseen.set(id, { count: (seen?.count ?? 0) + 1, lastAt: at });
      }
      return true;
    } catch {
      return false;
    }
  }

  statusOf(id) {
    if (!this.isDev(id)) return null;
    const unseen = this.unseen.get(id);
    return { devLog: { unseenErrors: unseen?.count ?? 0, lastErrorAt: unseen?.lastAt ?? null } };
  }

  recent(id, lines = RECENT_LINES) {
    if (!this.isDev(id)) return null;
    const file = devLogFile(this.dir, id);
    const records = [`${file}.old`, file].flatMap((path) => {
      if (!existsSync(path)) return [];
      return readFileSync(path, "utf8")
        .split("\n")
        .flatMap((text) => {
          try {
            return text.trim() ? [JSON.parse(text)] : [];
          } catch {
            return [];
          }
        });
    });
    const limit = Number.isInteger(lines) && lines > 0 ? Math.min(lines, 2000) : RECENT_LINES;
    this.unseen.delete(id);
    return { file, records: records.filter((record) => !CONSOLE_ONLY_KINDS.has(record.kind)).slice(-limit) };
  }

  clear(id) {
    if (!this.isDev(id)) return false;
    const file = devLogFile(this.dir, id);
    rmSync(file, { force: true });
    rmSync(`${file}.old`, { force: true });
    this.sizes.delete(file);
    this.unseen.delete(id);
    return true;
  }

  writeHost() {
    if (this.hostWritten) return;
    this.hostWritten = true;
    writeFileSync(join(this.folder, DEV_LOG_HOST), `${JSON.stringify({ ...this.info(), startedAt: Date.now() })}\n`);
  }

  console(plugin, level, args) {
    this.write(plugin, { kind: "log", level, source: "console", text: formatted(args) });
  }

  logger(entry) {
    const plugin = currentPlugin() ?? (this.ctx.loader ? blame(this.ctx, entry.text) : null);
    if (!plugin || (entry.type === "error" && this.faults.get(plugin) === entry.text)) return;
    const level = LEVELS.has(entry.type) ? entry.type : "info";
    this.write(plugin, { kind: "log", level, source: "logger", name: entry.name, text: entry.text });
  }

  remoteConsole(plugin, { level, text }) {
    if (typeof text === "string") this.write(plugin, { kind: "log", level: LEVELS.has(level) ? level : "info", source: "console", text: text.slice(0, WINDOW_TEXT_LIMIT) });
  }

  remoteLogger(plugin, { type, name, text }) {
    if (!plugin || (type === "error" && this.faults.get(plugin) === text)) return;
    this.write(plugin, { kind: "log", level: LEVELS.has(type) ? type : "info", source: "logger", name, text });
  }

  windowRecords(plugin, window, records) {
    if (typeof plugin !== "string" || !Array.isArray(records) || !this.isDev(plugin)) return 0;
    const where = typeof window === "string" && WINDOW_NAME.test(window) ? window : "window";
    let written = 0;
    for (const record of records.slice(0, WINDOW_BATCH_LIMIT)) {
      const source = WINDOW_SOURCES.has(record?.source) ? record.source : "console";
      const level = source === "console" ? (LEVELS.has(record?.level) ? record.level : "info") : "error";
      const text = typeof record?.text === "string" ? record.text.slice(0, WINDOW_TEXT_LIMIT) : "";
      if (this.write(plugin, { kind: source === "console" ? "log" : "error", level, source, window: where, text })) written += 1;
    }
    return written;
  }

  fault(plugin, error) {
    if (error !== null && typeof error === "object") {
      if (this.seen.has(error)) return;
      this.seen.add(error);
    }
    const message = text(error);
    this.faults.set(plugin, message);
    this.write(plugin, { kind: "error", level: "error", text: message });
  }

  statuses(list) {
    for (const item of list) {
      if (item.source !== "dev") continue;
      const status = { state: item.state };
      if (item.error) status.error = item.error;
      if (item.reason) status.reason = item.reason;
      if (item.waitingFor?.length) status.waitingFor = item.waitingFor;
      const key = JSON.stringify(status);
      if (this.states.get(item.id) === key) continue;
      this.states.set(item.id, key);
      this.write(item.id, { kind: "status", level: item.state === "failed" ? "error" : "info", ...status });
    }
  }

  diagnosis(list, extra = {}) {
    clearTimeout(this.diagnosisRetry);
    const dev = new Set(this.devIds());
    const written = list.map((item) => ({ ...item, problems: item.problems.map((entry) => (dev.has(entry.provider ?? item.id) ? entry : withoutWords(entry))) }));
    for (const item of written) {
      if (!dev.has(item.id)) continue;
      const shown = item.problems.filter((entry) => entry.level !== "info");
      const key = JSON.stringify(shown);
      if (this.problems.get(item.id) === key) continue;
      this.problems.set(item.id, key);
      if (shown.length > 0) this.write(item.id, { kind: "diagnosis", level: shown.some((entry) => entry.level === "error") ? "error" : "warn", problems: shown });
    }
    const file = join(this.folder, DEV_LOG_DIAGNOSIS);
    const text = dev.size > 0 ? JSON.stringify(written) : null;
    if (text === this.diagnosisText) return;
    this.diagnosisText = text;
    try {
      if (text === null) return void rmSync(file, { force: true });
      mkdirSync(this.folder, { recursive: true });
      writeFileSync(`${file}.tmp`, `${JSON.stringify({ ...this.info(), ...extra, at: Date.now(), plugins: written }, null, 2)}\n`);
      renameSync(`${file}.tmp`, file);
    } catch {
      this.diagnosisText = null;
      this.diagnosisRetry = setTimeout(() => this.diagnosis(list, extra), DIAGNOSIS_RETRY_MS).unref();
    }
  }

  reloaded(roots) {
    const wanted = new Set(roots);
    for (const entry of this.entries()) {
      const { source, path, id } = entry.options;
      if (source !== "dev" || typeof path !== "string" || !wanted.has(resolve(this.dir, path))) continue;
      this.states.delete(id);
      this.problems.delete(id);
      this.write(id, { kind: "reload", level: "info" });
    }
  }

  install() {
    const sink = (plugin, level, args) => this.console(plugin, level, args);
    sinks.add(sink);
    patchConsole();
    return () => {
      sinks.delete(sink);
      unpatchConsole();
      clearTimeout(this.diagnosisRetry);
      if (this.hostWritten) rmSync(join(this.folder, DEV_LOG_HOST), { force: true });
      if (this.diagnosisText !== null) rmSync(join(this.folder, DEV_LOG_DIAGNOSIS), { force: true });
    };
  }
}
