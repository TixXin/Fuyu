import { runAs } from "./access.mjs";
import { pluginId } from "./clients.mjs";
import { entryOf, fiberEntry } from "./owner.mjs";
import { INTERNAL } from "./status.mjs";

export const SUSPEND_TIMEOUT_MS = 2_000;
export const MAX_SNAPSHOT_BYTES = 64 * 1024;
const RUNNING = 2;
const FAILED = 3;
const TIMEOUT = Symbol("timeout");

function withTimeout(task, ms) {
  let timer = null;
  const timeout = new Promise((resolve) => {
    timer = setTimeout(() => resolve(TIMEOUT), ms);
    timer.unref?.();
  });
  return Promise.race([Promise.resolve().then(task), timeout]).finally(() => {
    if (timer) clearTimeout(timer);
  });
}

function serializeSnapshot(value, maxBytes) {
  if (value === undefined) return { ok: true, empty: true };
  let json;
  try {
    json = JSON.stringify(value);
  } catch (error) {
    return { ok: false, reason: `snapshot is not JSON-serializable: ${error?.message ?? error}` };
  }
  if (typeof json !== "string") {
    return { ok: false, reason: `snapshot is not JSON-serializable (${typeof value})` };
  }
  const bytes = Buffer.byteLength(json, "utf8");
  if (bytes > maxBytes) {
    return { ok: false, reason: `snapshot is ${bytes} bytes, over the ${maxBytes}-byte limit`, bytes, limit: maxBytes };
  }
  return { ok: true, empty: false, json, bytes };
}

function wrapEffect(effect, after) {
  return (async function* () {
    if (typeof effect === "function") yield effect;
    else if (effect && typeof effect === "object") {
      if ("then" in effect) {
        const resolved = await effect;
        if (typeof resolved === "function") yield resolved;
      } else if (Symbol.iterator in effect) {
        for (const dispose of effect) if (dispose !== undefined) yield dispose;
      } else if (Symbol.asyncIterator in effect) {
        for await (const dispose of effect) if (dispose !== undefined) yield dispose;
      }
    }
    await after();
  })();
}

export class PluginLifecycle {
  constructor({ suspendTimeoutMs = SUSPEND_TIMEOUT_MS, maxSnapshotBytes = MAX_SNAPSHOT_BYTES, now = Date.now } = {}) {
    this.suspendTimeoutMs = typeof suspendTimeoutMs === "number" && suspendTimeoutMs > 0 ? suspendTimeoutMs : SUSPEND_TIMEOUT_MS;
    this.maxSnapshotBytes = typeof maxSnapshotBytes === "number" && maxSnapshotBytes > 0 ? maxSnapshotBytes : MAX_SNAPSHOT_BYTES;
    this.now = now;
    this.ctx = null;
    this.suspendHandlers = new Map();
    this.resumeHandlers = new Map();
    this.snapshots = new Map();
    this.pendingResumes = new Map();
  }

  install(ctx) {
    this.ctx = ctx;
    const lifecycle = this;
    const unaccess = ctx.reflect.accessor("lifecycle", {
      get() {
        const caller = this;
        return Object.freeze({
          onSuspend: (handler) => lifecycle.registerSuspend(caller, handler),
          onResume: (handler) => lifecycle.registerResume(caller, handler),
        });
      },
    });
    const offPlugin = ctx.on("internal/plugin", (fiber) => {
      if (!fiber.uid || !fiber.runtime || fiber._runner.lifecycleWrapped) return;
      const entry = fiberEntry(fiber);
      const top = entry && fiberEntry(fiber.parent.fiber) !== entry;
      if (!top || INTERNAL.has(entry.options?.name)) return;
      const id = entry.options?.id;
      if (typeof id !== "string" || !id) return;
      const runner = fiber._runner;
      const execute = runner.execute;
      runner.lifecycleWrapped = true;
      runner.execute = function () {
        const effect = execute.call(this);
        if (
          !lifecycle.hasPendingResumes(id) &&
          !(lifecycle.snapshots.has(id) && effect && typeof effect === "object" && ("then" in effect || Symbol.asyncIterator in effect))
        ) {
          return effect;
        }
        return wrapEffect(effect, () => lifecycle.awaitResumes(id));
      };
    });
    const offStatus = ctx.on("internal/status", (fiber) => {
      const entry = fiberEntry(fiber);
      if (!entry) return;
      const id = entry.options?.id;
      if (!id || !this.snapshots.has(id)) return;
      if (entry.options.disabled === true || fiber.state === RUNNING || fiber.state === FAILED) {
        this.snapshots.delete(id);
      }
    });
    return () => {
      offPlugin();
      offStatus();
      void unaccess();
      this.suspendHandlers.clear();
      this.resumeHandlers.clear();
      this.snapshots.clear();
      this.pendingResumes.clear();
    };
  }

  idOf(caller) {
    return entryOf(caller)?.options?.id ?? pluginId(caller);
  }

  registerSuspend(caller, handler) {
    if (typeof handler !== "function") throw new TypeError("ctx.lifecycle.onSuspend needs a function");
    const id = this.idOf(caller);
    return caller.effect(() => {
      if (this.suspendHandlers.has(id)) throw new Error(`ctx.lifecycle.onSuspend is already registered for ${id}`);
      this.suspendHandlers.set(id, handler);
      return () => {
        if (this.suspendHandlers.get(id) === handler) this.suspendHandlers.delete(id);
      };
    }, "ctx.lifecycle.onSuspend");
  }

  registerResume(caller, handler) {
    if (typeof handler !== "function") throw new TypeError("ctx.lifecycle.onResume needs a function");
    const id = this.idOf(caller);
    const disposer = caller.effect(() => {
      let set = this.resumeHandlers.get(id);
      if (!set) this.resumeHandlers.set(id, (set = new Set()));
      set.add(handler);
      return () => {
        set.delete(handler);
        if (set.size === 0 && this.resumeHandlers.get(id) === set) this.resumeHandlers.delete(id);
      };
    }, "ctx.lifecycle.onResume");
    const record = this.snapshots.get(id);
    const fiberUid = entryOf(caller)?.innerFiber?.uid ?? caller.fiber?.uid ?? null;
    if (record && (record.fiberUid === null || record.fiberUid === fiberUid)) {
      record.fiberUid = fiberUid;
      this.deliverResume(id, handler, record);
    }
    return disposer;
  }

  deliverResume(id, handler, record) {
    let state;
    try {
      state = JSON.parse(record.json);
    } catch (error) {
      this.ctx?.logger("lifecycle").warn(`failed to parse resume snapshot for ${id}: ${error?.message ?? error}`);
      return;
    }
    const info = { state, suspendedAt: record.suspendedAt, resumedAt: this.now(), reason: record.reason };
    let result;
    try {
      result = runAs(id, () => handler(state, info));
    } catch (error) {
      this.ctx?.logger("lifecycle").warn(`plugin ${id} onResume failed: ${error?.message ?? error}`);
      return;
    }
    if (result && typeof result.then === "function") {
      const task = withTimeout(() => result, this.suspendTimeoutMs)
        .then((outcome) => {
          if (outcome === TIMEOUT) {
            this.ctx?.logger("lifecycle").warn(`plugin ${id} onResume timed out after ${this.suspendTimeoutMs}ms`);
          }
        })
        .catch((error) => {
          this.ctx?.logger("lifecycle").warn(`plugin ${id} onResume failed: ${error?.message ?? error}`);
        })
        .finally(() => {
          const set = this.pendingResumes.get(id);
          set?.delete(task);
          if (set && set.size === 0) this.pendingResumes.delete(id);
        });
      let set = this.pendingResumes.get(id);
      if (!set) this.pendingResumes.set(id, (set = new Set()));
      set.add(task);
    }
  }

  hasPendingResumes(id) {
    return (this.pendingResumes.get(id)?.size ?? 0) > 0;
  }

  async awaitResumes(id) {
    while (this.hasPendingResumes(id)) {
      await Promise.all([...this.pendingResumes.get(id)]);
    }
  }

  hasSuspendHandler(id) {
    return this.suspendHandlers.has(id);
  }

  async capture(id, context) {
    const handler = this.suspendHandlers.get(id);
    if (!handler) return null;
    let outcome;
    try {
      outcome = await withTimeout(() => runAs(id, () => handler(context)), this.suspendTimeoutMs);
    } catch (error) {
      this.ctx?.logger("idle-unload").warn(`plugin ${id} onSuspend failed: ${error?.message ?? error}`);
      return null;
    }
    if (outcome === TIMEOUT) {
      this.ctx?.logger("idle-unload").warn(`plugin ${id} onSuspend timed out after ${this.suspendTimeoutMs}ms`);
      return null;
    }
    const serialized = serializeSnapshot(outcome, this.maxSnapshotBytes);
    if (!serialized.ok) {
      this.ctx?.logger("idle-unload").warn(`plugin ${id} onSuspend discarded: ${serialized.reason}`);
      return null;
    }
    if (serialized.empty) return null;
    return {
      json: serialized.json,
      bytes: serialized.bytes,
      suspendedAt: context.at,
      reason: context.reason,
      fiberUid: null,
    };
  }

  storeSnapshot(id, snapshot) {
    if (snapshot) this.snapshots.set(id, snapshot);
    else this.snapshots.delete(id);
  }

  clearSnapshot(id) {
    this.snapshots.delete(id);
  }

  snapshotOf(id) {
    const record = this.snapshots.get(id);
    return record ? { bytes: record.bytes, suspendedAt: record.suspendedAt, reason: record.reason } : null;
  }

  takeRawSnapshot(id) {
    const record = this.snapshots.get(id);
    if (!record) return null;
    this.snapshots.delete(id);
    return { ...record, fiberUid: null };
  }
}
