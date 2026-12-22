import { performance } from "node:perf_hooks";
import { runAs } from "./access.mjs";
import { runUnmarked } from "./origin.mjs";
import { fiberEntry, ownerOf } from "./owner.mjs";

const APPLY = Object.freeze({ label: "apply", where: null });
const SERVICE_EVENT = /^service:(.+):([^:]+)$/;

function listenerLabel(name) {
  if (typeof name !== "string") return `ctx.on(${name.toString()})`;
  const service = SERVICE_EVENT.exec(name);
  return service ? `${service[1]}.on(${JSON.stringify(service[2])})` : `ctx.on(${JSON.stringify(name)})`;
}

function round(ms) {
  return Math.round(ms * 100) / 100;
}

export class Usage {
  constructor(onFault) {
    this.onFault = onFault;
    this.cpu = new Map();
    this.applyMs = new Map();
    this.starts = new Map();
    this.frames = [];
    this.perf = null;
  }

  slot(id) {
    let slot = this.cpu.get(id);
    if (!slot) this.cpu.set(id, (slot = { cpuMs: 0, calls: 0 }));
    return slot;
  }

  time(id, fn, thisArg, args, site = null) {
    if (!id) return Reflect.apply(fn, thisArg, args);
    this.touched?.(id);
    const frame = { child: 0 };
    this.frames.push(frame);
    const start = performance.now();
    try {
      return runAs(id, () => Reflect.apply(fn, thisArg, args));
    } catch (error) {
      this.onFault?.(id, error);
      throw error;
    } finally {
      const elapsed = performance.now() - start;
      this.frames.pop();
      const own = Math.max(0, elapsed - frame.child);
      const slot = this.slot(id);
      slot.cpuMs += own;
      slot.calls += 1;
      const parent = this.frames.at(-1);
      if (parent) parent.child += elapsed;
      if (this.perf !== null && own >= this.perf.floorMs) this.perf.slow(id, own, site);
    }
  }

  wrap(id, fn, label = null) {
    const usage = this;
    const parent = this.frames.at(-1);
    const start = parent && this.perf ? performance.now() : 0;
    const where = this.perf ? (this.perf.captureWhere ? this.perf.captureWhere(id) : this.perf.where(id)) : null;
    if (parent && this.perf) parent.child += performance.now() - start;
    const site = { label, where };
    return function (...args) {
      return usage.time(id, fn, this, args, site);
    };
  }

  install(ctx) {
    const usage = this;
    const disposers = [
      ctx.on("internal/listener", function (name, listener, options) {
        if (typeof name === "string" && name.startsWith("internal/")) return;
        const id = ownerOf(this.fiber);
        if (!id) return;
        const label = listenerLabel(name);
        return this.events.register(label, name, usage.wrap(id, listener, label), options);
      }),
      ctx.on("internal/plugin", (fiber) => {
        if (!fiber.uid || !fiber.runtime || fiber._runner.timed) return;
        usage.timeApply(fiber);
      }),
    ];
    return () => disposers.forEach((dispose) => dispose());
  }

  timeApply(fiber) {
    const usage = this;
    const runner = fiber._runner;
    const execute = runner.execute;
    runner.timed = true;
    runner.execute = function () {
      const id = ownerOf(fiber);
      const entry = fiberEntry(fiber);
      const top = entry && fiberEntry(fiber.parent.fiber) !== entry;
      if (top) usage.starts.set(id, (usage.starts.get(id) ?? 0) + 1);
      const start = performance.now();
      const done = (ok) => {
        if (!top) return;
        usage.applyMs.set(id, round(performance.now() - start));
        usage.perf?.applied(entry, id, start, ok);
      };
      let result;
      try {
        result = runUnmarked(() => usage.time(id, execute, this, [], APPLY));
      } catch (error) {
        done(false);
        throw error;
      }
      if (result && typeof result.then === "function") result.then(() => done(true), () => done(false));
      else done(true);
      return result;
    };
  }

  counts(ctx, timers, listeners = {}) {
    const result = new Map();
    const of = (id) => {
      let entry = result.get(id);
      if (!entry) result.set(id, (entry = { timers: 0, listeners: 0, services: 0, clients: 0 }));
      return entry;
    };
    for (const [id, count] of Object.entries(timers)) of(id).timers = count;
    for (const [id, count] of Object.entries(listeners)) of(id).listeners += count;
    for (const [name, hooks] of Object.entries(ctx.events._hooks)) {
      if (name.startsWith("internal/")) continue;
      for (const hook of hooks) {
        const id = hook.ctx && ownerOf(hook.ctx.fiber);
        if (id) of(id).listeners += 1;
      }
    }
    for (const entry of ctx.loader.entries()) {
      const services = (entry.innerFiber?.provisions?.size ?? 0) + (entry.outerFiber?.provisions?.size ?? 0);
      if (services) of(entry.options.id).services = services;
    }
    for (const client of ctx.clients.list()) of(client.plugin).clients += 1;
    return result;
  }

  report(ctx, timers, faults, listeners, memory = null) {
    const counts = this.counts(ctx, timers, listeners);
    return (id) => {
      const cpu = this.cpu.get(id);
      const fault = faults(id);
      const heap = memory ? {
        heapBytes: Math.round(memory.bytes.get(id) ?? 0),
        heapDeltaBytes: memory.deltas.has(id) ? Math.round(memory.deltas.get(id)) : null,
      } : null;
      return {
        cpuMs: round(cpu?.cpuMs ?? 0),
        calls: cpu?.calls ?? 0,
        applyMs: this.applyMs.get(id) ?? null,
        starts: this.starts.get(id) ?? 0,
        ...(counts.get(id) ?? { timers: 0, listeners: 0, services: 0, clients: 0 }),
        errors: fault.total,
        ...(heap ?? {}),
      };
    };
  }
}
