import { pluginId } from "./clients.mjs";
import { SOURCE } from "./sources.mjs";

export const IDLE_CHECK_MS = 60_000;
const RUNNING = 2;

function injected(entry) {
  const fiber = entry.innerFiber ?? entry.outerFiber;
  if (fiber?.inject) return Object.keys(fiber.inject);
  const inj = entry.options?.[SOURCE]?.inject;
  return inj && typeof inj === "object" ? [...(inj.required ?? []), ...(inj.optional ?? [])] : [];
}

export class IdleUnload {
  constructor({ activation, services, timers, commands = null, lifecycle = null, externalRunning = null, remoteCapture = null, now = Date.now, checkMs = IDLE_CHECK_MS } = {}) {
    this.activation = activation;
    this.services = services;
    this.timers = timers;
    this.commands = commands;
    this.lifecycle = lifecycle;
    this.externalRunning = externalRunning;
    this.remoteCapture = remoteCapture;
    this.now = now;
    this.checkMs = checkMs;
    this.ctx = null;
    this.used = new Map();
    this.activity = new Map();
    this.busy = new Map();
    this.unloaded = new Map();
    this.suspending = new Map();
    this.timer = null;
  }

  isRunning(entry) {
    if ((entry.innerFiber ?? entry.outerFiber)?.state === RUNNING) return true;
    return Boolean(this.externalRunning?.(entry.options.id, entry));
  }

  install(ctx) {
    this.ctx = ctx;
    this.timer = setInterval(() => this.check(), this.checkMs);
    this.timer.unref?.();
    return () => {
      clearInterval(this.timer);
      this.timer = null;
    };
  }

  minutesOf(entry) {
    return entry?.options?.[SOURCE]?.idleUnload ?? null;
  }

  touch(id) {
    if (!id) return;
    this.used.set(id, this.now());
    this.activity.set(id, (this.activity.get(id) ?? 0) + 1);
  }

  serviceUsed(name) {
    this.touch(this.providerOf(name));
  }

  providerOf(name) {
    const plugin = this.services.providers.get(name)?.plugin;
    return typeof plugin === "string" && plugin !== "host" ? plugin : null;
  }

  using(id) {
    if (!id) return () => {};
    this.touch(id);
    this.busy.set(id, (this.busy.get(id) ?? 0) + 1);
    let done = false;
    return () => {
      if (done) return;
      done = true;
      const left = (this.busy.get(id) ?? 1) - 1;
      if (left > 0) this.busy.set(id, left);
      else this.busy.delete(id);
      this.touch(id);
    };
  }

  status(id) {
    const at = this.unloaded.get(id);
    return at && !this.activation.status(id) ? { unloadedAt: at } : null;
  }

  provided(id) {
    return [...this.services.providers.entries()].filter(([, provider]) => provider.plugin === id).map(([name, provider]) => ({ name, provider }));
  }

  keeps(entry) {
    const id = entry.options.id;
    if (this.busy.has(id)) return "busy";
    if (this.commands?.views?.hasOpen?.(id)) return "view";
    if ((this.timers?.counts()?.[id] ?? 0) > 0) return "timers";
    for (const { name, provider } of this.provided(id)) {
      if (provider.pending?.size) return "busy";
      for (const [key, subscribers] of this.services.interest) if (key.startsWith(`service:${name}:`) && subscribers.size) return "watched";
      for (const listening of this.services.listening.get(name) ?? []) if (listening.ctx && pluginId(listening.ctx) !== id) return "watched";
      for (const other of this.activation.entries()) {
        if (other === entry || other.options.disabled === true) continue;
        if (this.isRunning(other) && injected(other).includes(name)) return "needed";
      }
    }
    return null;
  }

  due() {
    const now = this.now();
    return this.activation.entries().filter((entry) => {
      const id = entry.options.id;
      const minutes = this.minutesOf(entry);
      const at = this.activation.activated.get(id);
      if (!minutes || !at || entry.options.disabled === true || this.suspending.has(id)) return false;
      if (!this.isRunning(entry)) return false;
      const last = Math.max(at.at, this.used.get(id) ?? 0);
      return now - last >= minutes * 60_000;
    });
  }

  check() {
    const unloaded = [];
    for (const entry of this.due()) {
      if (this.keeps(entry)) continue;
      if (this.unload(entry)) unloaded.push(entry.options.id);
    }
    return unloaded;
  }

  async settle() {
    while (this.suspending.size > 0) {
      await Promise.all([...this.suspending.values()]);
    }
  }

  unload(entry) {
    const id = entry.options.id;
    if (this.suspending.has(id)) return false;
    const isRemote = Boolean(this.externalRunning?.(id, entry));
    if (!isRemote && !this.lifecycle?.hasSuspendHandler(id)) {
      this.finishUnload(entry, null);
      return true;
    }
    const at = this.now();
    const seq = this.activity.get(id) ?? 0;
    const idleMinutes = this.minutesOf(entry);
    const context = { reason: "idle", idleMinutes, at };
    const task = (async () => {
      const snapshot = isRemote
        ? await (this.remoteCapture?.(id, context)?.catch(() => null) ?? null)
        : await this.lifecycle.capture(id, context);
      if (entry.options.disabled === true || !this.isRunning(entry)) return;
      if ((this.activity.get(id) ?? 0) !== seq || this.keeps(entry)) return;
      this.finishUnload(entry, snapshot);
    })().finally(() => {
      if (this.suspending.get(id) === task) this.suspending.delete(id);
    });
    this.suspending.set(id, task);
    return true;
  }

  finishUnload(entry, snapshot) {
    const id = entry.options.id;
    if (snapshot) this.lifecycle?.storeSnapshot(id, snapshot);
    else this.lifecycle?.clearSnapshot(id);
    this.activation.activated.delete(id);
    this.used.delete(id);
    this.unloaded.set(id, this.now());
    try {
      Promise.resolve(entry.dispose()).catch((error) => this.ctx?.logger("idle-unload").error(error));
    } catch (error) {
      this.ctx?.logger("idle-unload").error(error);
    }
    this.ctx?.emit("plugin-base/gate", id);
  }
}
