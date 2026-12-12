import { pluginId } from "./clients.mjs";
import { SOURCE } from "./sources.mjs";

export const IDLE_CHECK_MS = 60_000;
const RUNNING = 2;

function injected(fiber) {
  return Object.keys(fiber?.inject ?? {});
}

export class IdleUnload {
  constructor({ activation, services, timers, now = Date.now, checkMs = IDLE_CHECK_MS } = {}) {
    this.activation = activation;
    this.services = services;
    this.timers = timers;
    this.now = now;
    this.checkMs = checkMs;
    this.ctx = null;
    this.used = new Map();
    this.busy = new Map();
    this.unloaded = new Map();
    this.timer = null;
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
    if (id) this.used.set(id, this.now());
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
    if ((this.timers?.counts()?.[id] ?? 0) > 0) return "timers";
    for (const { name, provider } of this.provided(id)) {
      if (provider.pending?.size) return "busy";
      for (const [key, subscribers] of this.services.interest) if (key.startsWith(`service:${name}:`) && subscribers.size) return "watched";
      for (const listening of this.services.listening.get(name) ?? []) if (listening.ctx && pluginId(listening.ctx) !== id) return "watched";
      for (const other of this.activation.entries()) {
        if (other === entry || other.options.disabled === true) continue;
        const fiber = other.innerFiber ?? other.outerFiber;
        if (fiber?.state === RUNNING && injected(fiber).includes(name)) return "needed";
      }
    }
    return null;
  }

  due() {
    const now = this.now();
    return this.activation.entries().filter((entry) => {
      const minutes = this.minutesOf(entry);
      const at = this.activation.activated.get(entry.options.id);
      if (!minutes || !at || entry.options.disabled === true) return false;
      if ((entry.innerFiber ?? entry.outerFiber)?.state !== RUNNING) return false;
      const last = Math.max(at.at, this.used.get(entry.options.id) ?? 0);
      return now - last >= minutes * 60_000;
    });
  }

  check() {
    const unloaded = [];
    for (const entry of this.due()) {
      if (this.keeps(entry)) continue;
      this.unload(entry);
      unloaded.push(entry.options.id);
    }
    return unloaded;
  }

  unload(entry) {
    const id = entry.options.id;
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
