import { monitorEventLoopDelay, performance } from "node:perf_hooks";
import { relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { SourceMaps } from "./source-map.mjs";
import { SOURCE } from "./sources.mjs";

export const SLOW_MS = 50;
export const LAG_MS = 100;
export const SLOW_MS_LIMIT = 60_000;
export const LAG_TICK_MS = 1000;
const LAG_RESOLUTION_MS = 10;
const LAG_IGNORED_MS = 60_000;
const EXPLAINS = 0.8;
const WAIT_SHOWN_MS = 10;
const RECENT_LIMIT = 20;
const STACK_DEPTH = 40;
const STARTUP = Symbol("fuyu.perf-startup");
const FRAME = /(file:\/\/[^\s()]+?|[A-Za-z]:\\[^():]+|\/[^\s():]+):(\d+):(\d+)\)?$/;

export function slowMsOf(options) {
  const value = options?.slowMs;
  return Number.isInteger(value) && value > 0 && value <= SLOW_MS_LIMIT ? value : SLOW_MS;
}

function tenth(ms) {
  return Math.round(ms * 10) / 10;
}

function ms(value) {
  return `${tenth(value)} ms`;
}

function filePath(spec) {
  if (!spec.startsWith("file:")) return spec;
  try {
    return fileURLToPath(spec.split("?")[0]);
  } catch {
    return null;
  }
}

function inside(root, path) {
  return typeof path === "string" && path.startsWith(root + sep) ? relative(root, path).split(sep).join("/") : null;
}

export function locate(stack, root) {
  if (typeof stack !== "string" || !root) return null;
  for (const line of stack.split("\n").slice(1)) {
    const found = FRAME.exec(line.trim());
    const file = found && inside(root, filePath(found[1]));
    if (file) return `${file}:${found[2]}:${found[3]}`;
  }
  return null;
}

function suspectText(suspects) {
  return suspects.map((call) => `${call.plugin} ${call.label} ${ms(call.ms)}`).join(", ");
}

export function lagText(lagMs, suspects) {
  if (suspects.length > 0) return `the event loop was blocked for ${ms(lagMs)}; slow at that moment: ${suspectText(suspects)}`;
  return `the event loop was blocked for ${ms(lagMs)} by code outside a timed callback (code after an await, a promise callback, a bare setTimeout, module loading or the host itself); record a CPU profile with fuyu-plugin dev --inspect`;
}

export class DevPerf {
  constructor({ devLog, usage, monitor = monitorEventLoopDelay, tickMs = LAG_TICK_MS, now = () => performance.now() }) {
    this.devLog = devLog;
    this.usage = usage;
    this.monitor = monitor;
    this.tickMs = tickMs;
    this.now = now;
    this.dev = new Map();
    this.floorMs = SLOW_MS;
    this.recent = [];
    this.histogram = null;
    this.timer = null;
    this.maps = new SourceMaps();
  }

  refresh() {
    this.dev = new Map(this.devLog.entries().filter((entry) => entry.options.source === "dev").map((entry) => [entry.options.id, entry]));
    this.floorMs = Math.min(SLOW_MS, ...[...this.dev.values()].map((entry) => slowMsOf(entry.options)));
    return this.dev.size > 0;
  }

  arm() {
    if (!this.refresh()) return this.disarm();
    this.usage.perf = this;
    if (this.histogram) return;
    this.histogram = this.monitor({ resolution: LAG_RESOLUTION_MS });
    this.histogram.enable();
    this.timer = setInterval(() => this.tick(), this.tickMs);
    this.timer.unref?.();
  }

  disarm() {
    if (this.usage.perf === this) this.usage.perf = null;
    this.dev = new Map();
    this.recent = [];
    this.maps.clear();
    if (!this.histogram) return;
    this.histogram.disable();
    clearInterval(this.timer);
    this.histogram = null;
    this.timer = null;
  }

  lagMs() {
    return Math.max(LAG_MS, ...[...this.dev.values()].map((entry) => slowMsOf(entry.options)));
  }

  captureWhere(id) {
    const root = this.dev.get(id)?.options[SOURCE]?.root;
    if (!root) return null;
    const limit = Error.stackTraceLimit;
    Error.stackTraceLimit = STACK_DEPTH;
    const error = new Error();
    Error.stackTraceLimit = limit;
    return () => locate(error.stack, root);
  }

  where(id) {
    return this.captureWhere(id)?.() ?? null;
  }

  note(plugin, label, took) {
    if (!this.histogram || !plugin) return;
    this.recent.push({ plugin, label, ms: tenth(took), end: this.now() });
    if (this.recent.length > RECENT_LIMIT) this.recent.shift();
  }

  slow(id, took, site) {
    const label = site?.label ?? "a callback";
    this.note(id, label, took);
    const entry = this.dev.get(id);
    if (!entry) return;
    const thresholdMs = slowMsOf(entry.options);
    if (took < thresholdMs) return;
    const meta = entry.options[SOURCE];
    const rawWhere = typeof site?.where === "function" ? (site.where = site.where()) : site?.where;
    const where = rawWhere ? this.maps.original(meta?.root, rawWhere) : label === "apply" && meta?.root ? inside(meta.root, meta.host) : null;
    const text = `${label} blocked the plugin host for ${ms(took)}${where ? ` (${where})` : ""}`;
    this.devLog.write(id, { kind: "perf", type: "slow", level: "warn", label, ms: tenth(took), thresholdMs, ...(where ? { where } : {}), text });
  }

  applied(entry, id, start, ok) {
    const startup = entry?.[STARTUP];
    if (!startup) return;
    entry[STARTUP] = undefined;
    if (!ok || !this.dev.has(id)) return;
    const end = this.now();
    const importMs = tenth(startup.importMs ?? 0);
    const waitMs = tenth(Math.max(0, start - startup.start - (startup.importMs ?? 0)));
    const applyMs = tenth(end - start);
    const total = tenth(end - startup.start);
    const parts = [`import ${ms(importMs)}`, ...(waitMs >= WAIT_SHOWN_MS ? [`waiting for services ${ms(waitMs)}`] : []), `apply ${ms(applyMs)}`];
    this.devLog.write(id, { kind: "perf", type: "startup", level: "info", ms: total, importMs, waitMs, applyMs, text: `started in ${ms(total)} (${parts.join(", ")})` });
  }

  importing(entry, load) {
    const dev = entry.options?.source === "dev";
    if (!dev && !this.histogram) return load();
    if (dev) this.arm();
    const start = this.now();
    if (dev) entry[STARTUP] ??= { start };
    return Promise.resolve(load()).finally(() => {
      const took = this.now() - start;
      const startup = entry[STARTUP];
      if (startup && startup.importMs === undefined) startup.importMs = took;
      this.note(entry.options?.id, "import", took);
    });
  }

  tick() {
    if (!this.refresh()) return this.disarm();
    if (!this.histogram) return;
    const lagMs = this.histogram.max / 1e6;
    this.histogram.reset();
    const now = this.now();
    this.recent = this.recent.filter((call) => call.end >= now - 2 * this.tickMs);
    if (lagMs < this.lagMs() || lagMs > LAG_IGNORED_MS) return;
    if (this.devLog.entries().some((entry) => entry._initTask)) return;
    const explained = this.recent.filter((call) => call.ms >= lagMs * EXPLAINS);
    if (explained.some((call) => this.dev.has(call.plugin))) return;
    const suspects = (explained.length > 0 ? explained : this.recent).map(({ plugin, label, ms: took }) => ({ plugin, label, ms: took }));
    for (const id of this.dev.keys()) this.devLog.write(id, { kind: "perf", type: "lag", level: "warn", ms: tenth(lagMs), suspects, text: lagText(lagMs, suspects) });
  }

  install(ctx) {
    const perf = this;
    const off = ctx.on("loader/entry-init", (entry) => {
      const load = entry._import;
      const init = entry._init;
      entry._init = function (...args) {
        this[STARTUP] = undefined;
        return init.apply(this, args);
      };
      entry._import = function () {
        return perf.importing(this, () => load.call(this));
      };
    });
    return () => {
      off();
      this.disarm();
    };
  }
}
