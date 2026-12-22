import { runUnmarked } from "./origin.mjs";
import { ownerOf } from "./owner.mjs";

const SMART_MULTIPLIER = 3;
const SAVER_ACTIVE_MULTIPLIER = 2;

export const UNTHROTTLED_PLUGINS = new Set([
  "agent-status",
  "messages",
  "qq-notifications",
  "wechat-reminders",
  "mail",
  "app-notices",
  "timer",
  "todos",
  "device-events",
  "plugin-kernel",
  "updater",
  "alarm",
  "@fuyu/alarm",
  "countdown",
  "@fuyu/countdown",
  "pomodoro",
  "@fuyu/pomodoro",
  "todo-digest",
  "@fuyu/todo-digest",
  "todo-ring",
  "@fuyu/todo-ring",
]);

function owner(ctx) {
  return ownerOf(ctx.fiber) ?? ctx.fiber.name;
}

function normalizePolicy(policy) {
  const mode = policy?.mode === "smart" || policy?.mode === "saver" ? policy.mode : "normal";
  const active = policy?.active !== undefined ? Boolean(policy.active) : true;
  return { mode, active };
}

export function resolvePluginInterval(pluginId, baseMs, policy) {
  const base = Number(baseMs);
  if (!Number.isFinite(base) || base <= 0) return baseMs;
  if (UNTHROTTLED_PLUGINS.has(pluginId)) return base;
  const { mode, active } = normalizePolicy(policy);
  if (mode === "normal") return base;
  if (mode === "smart") return active ? base : Math.round(base * SMART_MULTIPLIER);
  return active ? Math.round(base * SAVER_ACTIVE_MULTIPLIER) : null;
}

export class Timers {
  constructor(usage = null, clock = globalThis) {
    this.live = new Map();
    this.intervals = new Set();
    this.policy = { mode: "normal", active: true };
    this.usage = usage;
    this.clock = clock;
  }

  now() {
    return typeof this.clock.now === "function" ? this.clock.now() : Date.now();
  }

  timed(owner, callback, label) {
    return this.usage ? this.usage.wrap(owner, callback, label) : callback;
  }

  install(ctx) {
    const timers = this;
    const disposers = ["setTimeout", "setInterval", "sleep"].map((name) =>
      ctx.reflect.accessor(name, {
        get() {
          return (...args) => timers[name](this, ...args);
        },
      }),
    );
    return () => disposers.forEach((dispose) => dispose());
  }

  track(owner, delta) {
    const count = (this.live.get(owner) ?? 0) + delta;
    if (count > 0) this.live.set(owner, count);
    else this.live.delete(owner);
  }

  stopEntry(entry) {
    if (entry.handle !== null) {
      this.clock.clearInterval(entry.handle);
      entry.handle = null;
    }
  }

  syncEntry(entry, allowWakeRun) {
    const prev = entry.intervalMs;
    const next = resolvePluginInterval(entry.id, entry.baseMs, this.policy);
    if (prev === next && (next === null || entry.handle !== null)) return;
    this.stopEntry(entry);
    entry.intervalMs = next;
    if (next === null) return;
    const spedUp = prev === null || next < prev;
    if (allowWakeRun && spedUp && this.now() - entry.lastRunAt >= next) {
      entry.invoke();
    }
    if (entry.alive && entry.intervalMs === next) {
      entry.handle = this.clock.setInterval(entry.invoke, next);
      entry.handle?.unref?.();
    }
  }

  setPowerPolicy(policy) {
    const next = normalizePolicy(policy);
    if (next.mode === this.policy.mode && next.active === this.policy.active) return this.policy;
    this.policy = next;
    for (const entry of [...this.intervals]) {
      if (entry.alive) this.syncEntry(entry, true);
    }
    return this.policy;
  }

  setTimeout(ctx, callback, ms = 0, ...args) {
    const id = owner(ctx);
    const run = this.timed(id, callback, "ctx.setTimeout()");
    let timerHandle = null;
    const dispose = ctx.effect(() => {
      let done = false;
      const handle = this.clock.setTimeout(() => {
        done = true;
        timerHandle = null;
        this.track(id, -1);
        void dispose();
        runUnmarked(() => run(...args));
      }, ms);
      handle?.unref?.();
      timerHandle = handle;
      this.track(id, 1);
      return () => {
        if (done) return;
        done = true;
        timerHandle = null;
        this.clock.clearTimeout(handle);
        this.track(id, -1);
      };
    }, "ctx.setTimeout()");
    dispose.unref = () => {
      timerHandle?.unref?.();
      return dispose;
    };
    dispose.ref = () => {
      timerHandle?.ref?.();
      return dispose;
    };
    return dispose;
  }

  setInterval(ctx, callback, ms, ...args) {
    const id = owner(ctx);
    const run = this.timed(id, callback, "ctx.setInterval()");
    return ctx.effect(() => {
      const entry = {
        id,
        baseMs: ms,
        intervalMs: null,
        handle: null,
        lastRunAt: this.now(),
        alive: true,
        invoke: () => {
          entry.lastRunAt = this.now();
          runUnmarked(() => run(...args));
        },
      };
      this.intervals.add(entry);
      this.track(id, 1);
      this.syncEntry(entry, false);
      return () => {
        entry.alive = false;
        this.intervals.delete(entry);
        this.stopEntry(entry);
        this.track(id, -1);
      };
    }, "ctx.setInterval()");
  }

  sleep(ctx, ms) {
    return new Promise((resolve, reject) => {
      let settled = false;
      const stop = ctx.effect(() => () => {
        if (settled) return;
        settled = true;
        reject(Object.assign(new Error("the plugin stopped while it was sleeping"), { code: "inactive" }));
      }, "ctx.sleep()");
      const timer = this.setTimeout(ctx, () => {
        settled = true;
        void stop();
        resolve();
      }, ms);
      timer.ref?.();
    });
  }

  counts() {
    return Object.fromEntries(this.live);
  }
}
