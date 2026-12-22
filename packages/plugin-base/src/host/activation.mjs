import { cronMatches } from "@fuyu/plugin-manifest";
import { runUnmarked } from "./origin.mjs";
import { SOURCE } from "./sources.mjs";
import { IMPORT_ERROR } from "./status.mjs";

export const ACTIVATE_TIMEOUT_MS = 30_000;
export const DORMANT_REASON = "not started yet: the plugin asks to start only when it is needed";
const RUNNING = 2;
const FAILED = 3;
const POLL_MS = 5;
const MINUTE_MS = 60_000;

function textOf(condition) {
  if (condition.kind === "service") return `service:${condition.service}`;
  if (condition.kind === "command") return `command:${condition.command}`;
  if (condition.kind === "window") return `window:${condition.window}`;
  if (condition.kind === "event") return `event:${condition.service}#${condition.event}`;
  if (condition.kind === "uri") return `uri:${condition.path}`;
  if (condition.kind === "cron") return `cron:${condition.cron}`;
  if (condition.kind === "extends") return `extends:${condition.service}`;
  return `schedule:${condition.minutes}m`;
}

export function uriCovers(condition, path) {
  return condition.path === "*" || path === condition.path || path.startsWith(`${condition.path}/`);
}

export class Activation {
  constructor({ timeoutMs = ACTIVATE_TIMEOUT_MS, now = Date.now, externalState = null } = {}) {
    this.timeoutMs = timeoutMs;
    this.now = now;
    this.externalState = externalState;
    this.ctx = null;
    this.activated = new Map();
    this.timers = new Map();
    this.windows = new Set();
    this.cronTimer = null;
    this.cronMinute = null;
  }

  install(ctx) {
    this.ctx = ctx;
    const disposers = [ctx.on("internal/plugin", (fiber) => this.wake(fiber))];
    return () => {
      disposers.forEach((dispose) => dispose());
      for (const timer of this.timers.values()) clearTimeout(timer);
      this.timers.clear();
      clearTimeout(this.cronTimer);
      this.cronTimer = null;
    };
  }

  conditionsOf(entry) {
    return entry?.options?.[SOURCE]?.activation ?? null;
  }

  entries() {
    return this.ctx?.loader ? [...this.ctx.loader.entries()] : [];
  }

  entryOf(id) {
    return this.entries().find((entry) => entry.options.id === id) ?? null;
  }

  dormant(entry) {
    return Boolean(this.conditionsOf(entry)) && entry.options.disabled !== true && !this.activated.has(entry.options.id);
  }

  verdict(entry) {
    if (!this.dormant(entry)) return null;
    this.schedule(entry);
    return { state: "dormant", blocked: { by: "activation", conditions: this.conditionsOf(entry).map(textOf) }, reason: DORMANT_REASON };
  }

  status(id) {
    const at = this.activated.get(id);
    return at ? { activatedAt: at.at, activatedBy: at.by } : null;
  }

  schedule(entry) {
    if ((this.conditionsOf(entry) ?? []).some((condition) => condition.kind === "cron")) this.armCron();
    const id = entry?.options?.id;
    const minutes = (this.conditionsOf(entry) ?? []).filter((condition) => condition.kind === "schedule").map((condition) => condition.minutes);
    if (!id || this.timers.has(id) || minutes.length === 0) return;
    const timer = setTimeout(() => {
      this.timers.delete(id);
      void this.activate(id, `schedule:${Math.min(...minutes)}m`);
    }, Math.min(...minutes) * 60_000);
    timer.unref?.();
    this.timers.set(id, timer);
  }

  armCron() {
    if (this.cronTimer || !this.ctx) return;
    const now = this.now();
    const timer = setTimeout(() => {
      this.cronTimer = null;
      void this.tickCron(new Date(this.now()));
      if (this.matching((condition) => condition.kind === "cron").length > 0) this.armCron();
    }, MINUTE_MS - (now % MINUTE_MS) + 50);
    timer.unref?.();
    this.cronTimer = timer;
  }

  tickCron(date) {
    const minute = Math.floor(date.getTime() / MINUTE_MS);
    if (minute === this.cronMinute) return Promise.resolve([]);
    this.cronMinute = minute;
    const started = [];
    for (const entry of this.matching((condition) => condition.kind === "cron")) {
      const condition = this.conditionsOf(entry).find((item) => item.kind === "cron" && cronMatches(item.fields, date));
      if (condition) started.push(this.activate(entry.options.id, `cron:${condition.cron}`).then((ok) => [entry.options.id, ok]));
    }
    return Promise.all(started);
  }

  forEvent(service, event, owner = null, deliver = null) {
    const found = this.matching((condition) => condition.kind === "event" && condition.service === service && condition.event === event).filter((entry) => !owner || entry.options.id === owner);
    if (found.length === 0) return null;
    return Promise.all(
      found.map(async (entry) => {
        const id = entry.options.id;
        const ok = await this.activate(id, `event:${service}#${event}`);
        if (ok) deliver?.(id);
        return [id, ok];
      }),
    );
  }

  forUri(plugin, path) {
    const entry = this.entryOf(plugin);
    if (!entry || !this.dormant(entry)) return null;
    const condition = this.conditionsOf(entry).find((item) => item.kind === "uri" && uriCovers(item, path));
    return condition ? this.activate(plugin, `uri:${condition.path}`) : null;
  }

  matching(test) {
    return this.entries().filter((entry) => this.dormant(entry) && this.conditionsOf(entry).some(test));
  }

  forService(name) {
    const found = this.matching((condition) => condition.kind === "service" && condition.service === name);
    return found.length ? Promise.all(found.map((entry) => this.activate(entry.options.id, `service:${name}`))) : null;
  }

  forExtends(name) {
    const found = this.matching((condition) => condition.kind === "extends" && condition.service === name);
    return found.length ? Promise.all(found.map((entry) => this.activate(entry.options.id, `extends:${name}`))) : null;
  }

  forCommand(plugin, command) {
    const entry = this.entryOf(plugin);
    if (!entry || !this.dormant(entry) || !this.conditionsOf(entry).some((condition) => condition.kind === "command" && condition.command === command)) return null;
    return this.activate(plugin, `command:${command}`);
  }

  forWindow(window) {
    if (typeof window !== "string" || !window) return null;
    this.windows.add(window);
    const found = this.matching((condition) => condition.kind === "window" && condition.window === window);
    return found.length ? Promise.all(found.map((entry) => this.activate(entry.options.id, `window:${window}`))) : null;
  }

  forPlugin(plugin) {
    const entry = this.entryOf(plugin);
    return entry && this.dormant(entry) ? this.activate(plugin, "client") : null;
  }

  wake(fiber) {
    if (!this.entries().some((entry) => this.dormant(entry))) return;
    for (const [name, meta] of Object.entries(fiber?.inject ?? {})) {
      if (meta?.required === false || fiber.ctx?.reflect?._getImpl(name, true)) continue;
      void this.forService(name)?.catch((error) => this.ctx?.logger("activation").warn(error));
    }
    for (const window of this.windows) void this.forWindow(window);
  }

  activate(id, by) {
    const entry = this.entryOf(id);
    if (!entry || !this.conditionsOf(entry)) return Promise.resolve(false);
    if (!this.activated.has(id)) {
      this.activated.set(id, { at: this.now(), by });
      clearTimeout(this.timers.get(id));
      this.timers.delete(id);
      setImmediate(() => runUnmarked(() => {
        if (!entry.outerFiber && !entry.innerFiber?.uid) {
          Promise.resolve(entry.update({}, false, true)).catch((error) => this.ctx.logger("activation").error(error));
        }
        this.ctx.emit("plugin-base/gate", id);
      }));
    }
    return this.settled(id);
  }

  settled(id) {
    const deadline = this.now() + this.timeoutMs;
    return new Promise((resolve) => {
      const check = () => {
        const entry = this.entryOf(id);
        if (this.externalState) {
          const ext = this.externalState(id, entry);
          if (ext === "running") return resolve(true);
          if (ext === "failed") return resolve(false);
        }
        const state = entry?.innerFiber?.state ?? entry?.outerFiber?.state;
        if (state === RUNNING) return resolve(true);
        if (!entry || state === FAILED || entry[IMPORT_ERROR] || this.now() >= deadline) return resolve(false);
        setTimeout(check, POLL_MS);
      };
      check();
    });
  }
}
