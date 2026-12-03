import { SOURCE } from "./sources.mjs";
import { IMPORT_ERROR } from "./status.mjs";

export const ACTIVATE_TIMEOUT_MS = 30_000;
export const DORMANT_REASON = "not started yet: the plugin asks to start only when it is needed";
const RUNNING = 2;
const FAILED = 3;
const POLL_MS = 5;

function textOf(condition) {
  if (condition.kind === "service") return `service:${condition.service}`;
  if (condition.kind === "command") return `command:${condition.command}`;
  if (condition.kind === "window") return `window:${condition.window}`;
  return `schedule:${condition.minutes}m`;
}

export class Activation {
  constructor({ timeoutMs = ACTIVATE_TIMEOUT_MS, now = Date.now } = {}) {
    this.timeoutMs = timeoutMs;
    this.now = now;
    this.ctx = null;
    this.activated = new Map();
    this.timers = new Map();
    this.windows = new Set();
  }

  install(ctx) {
    this.ctx = ctx;
    const disposers = [ctx.on("internal/plugin", (fiber) => this.wake(fiber))];
    return () => {
      disposers.forEach((dispose) => dispose());
      for (const timer of this.timers.values()) clearTimeout(timer);
      this.timers.clear();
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
    return Boolean(this.conditionsOf(entry)) && !this.activated.has(entry.options.id);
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

  matching(test) {
    return this.entries().filter((entry) => this.dormant(entry) && this.conditionsOf(entry).some(test));
  }

  forService(name) {
    const found = this.matching((condition) => condition.kind === "service" && condition.service === name);
    return found.length ? Promise.all(found.map((entry) => this.activate(entry.options.id, `service:${name}`))) : null;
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
      setImmediate(() => {
        if (!entry.outerFiber && !entry.innerFiber?.uid) {
          Promise.resolve(entry.update({}, false, true)).catch((error) => this.ctx.logger("activation").error(error));
        }
        this.ctx.emit("plugin-base/gate", id);
      });
    }
    return this.settled(id);
  }

  settled(id) {
    const deadline = this.now() + this.timeoutMs;
    return new Promise((resolve) => {
      const check = () => {
        const entry = this.entryOf(id);
        const state = entry?.innerFiber?.state ?? entry?.outerFiber?.state;
        if (state === RUNNING) return resolve(true);
        if (!entry || state === FAILED || entry[IMPORT_ERROR] || this.now() >= deadline) return resolve(false);
        const timer = setTimeout(check, POLL_MS);
        timer.unref?.();
      };
      check();
    });
  }
}
