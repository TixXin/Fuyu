import { Worker } from "node:worker_threads";
import { defineService } from "../services.mjs";
import { serviceError } from "./services.mjs";

export const WORKER_CHILD_URL = new URL("./worker-child.mjs", import.meta.url);

export function verifyRpcOwnership(method, params, allowedPlugins) {
  if (typeof method !== "string" || !method.startsWith("pluginKernel.")) return false;
  const plugin =
    typeof params?.plugin === "string"
      ? params.plugin
      : typeof params?.spec?.pluginId === "string"
        ? params.spec.pluginId
        : typeof params?.pluginId === "string"
          ? params.pluginId
          : null;
  return Boolean(plugin && allowedPlugins.has(plugin));
}

export function mountRemoteProvider({ providers, serviceHub, entry, plugin, defSpec, replacing, invokeRemote, onInterest }) {
  const def = defineService(defSpec.name, { methods: defSpec.methods ?? {}, events: defSpec.events ?? {} });
  const existing = providers.get(def.name);
  if (existing?.plugin === plugin) {
    providers.delete(def.name);
    void existing.handle.dispose();
  }
  if (!entry) return null;
  const impl = Object.fromEntries(
    Object.keys(def.methods).map((m) => [
      m,
      (params, caller) => invokeRemote(def.name, m, params, { plugin: caller?.plugin ?? null, window: caller?.window ?? null }, caller?.progress ?? null),
    ]),
  );
  const handle = serviceHub.provideProxy({ entry, plugin, replacing: Boolean(replacing), definition: def, impl });
  if (onInterest) handle.onInterest((events) => onInterest(def.name, events));
  const record = { plugin, handle };
  providers.set(def.name, record);
  return record;
}

export function unmountRemoteProviders(providers, plugin, serviceName = null) {
  for (const [name, rec] of [...providers.entries()]) {
    if (rec.plugin === plugin && (!serviceName || name === serviceName)) {
      providers.delete(name);
      void rec.handle.dispose();
    }
  }
}

export async function createWorkerSlot({ id, workerData, resourceLimits, timeoutMs, onNotify, onCall, onCrash }) {
  const sharedBuffer = new SharedArrayBuffer(64);
  const sharedView = new Int32Array(sharedBuffer);
  const worker = new Worker(WORKER_CHILD_URL, {
    workerData: { ...workerData, sharedBuffer },
    resourceLimits,
  });
  const pending = new Map();
  let nextCall = 0;
  let readyResolve;
  let readyReject;
  const readyPromise = new Promise((res, rej) => {
    readyResolve = res;
    readyReject = rej;
  });

  const slot = {
    id,
    worker,
    sharedView,
    assigned: new Set(),
    assignedKey: "",
    pending,
    lastBeat: 0,
    lastAdvanceAt: Date.now(),
    lastCheckWall: Date.now(),
    lastError: null,
    terminated: false,
    call(method, params, onProgress = null) {
      if (slot.terminated) return Promise.reject(serviceError("peer-gone", "the plugin worker terminated"));
      const callId = ++nextCall;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pending.delete(callId);
          reject(serviceError("timeout", `worker did not answer ${method} within ${timeoutMs} ms`, { method }));
        }, timeoutMs);
        timer.unref?.();
        pending.set(callId, {
          resolve: (v) => (clearTimeout(timer), resolve(v)),
          reject: (e) => (clearTimeout(timer), reject(e)),
          onProgress,
        });
        worker.postMessage({ type: "call", id: callId, method, params });
      });
    },
    notify(method, params) {
      if (!slot.terminated) worker.postMessage({ type: "notify", method, params });
    },
    reply(callId, result, error = null) {
      if (slot.terminated) return;
      worker.postMessage(
        error
          ? {
              type: "result",
              id: callId,
              error: {
                code: error?.code ?? "failed",
                message: String(error?.message ?? error),
                ...(error?.data === undefined ? {} : { data: error.data }),
              },
            }
          : { type: "result", id: callId, result: result === undefined ? null : result },
      );
    },
    progress(callId, chunk) {
      if (!slot.terminated) worker.postMessage({ type: "progress", id: callId, data: chunk ?? null });
    },
  };

  worker.on("message", (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "notify" && msg.method === "worker.ready") {
      slot.lastBeat = Atomics.load(sharedView, 0);
      slot.lastAdvanceAt = Date.now();
      readyResolve(slot);
      return;
    }
    if (msg.type === "result") {
      const call = pending.get(msg.id);
      if (!call) return;
      pending.delete(msg.id);
      if (msg.error) call.reject(Object.assign(new Error(msg.error.message ?? "failed"), { code: msg.error.code ?? "failed", data: msg.error.data }));
      else call.resolve(msg.result);
      return;
    }
    if (msg.type === "progress") {
      pending.get(msg.id)?.onProgress?.(msg.data);
      return;
    }
    if (msg.type === "notify") {
      onNotify(slot, msg.method, msg.params);
      return;
    }
    if (msg.type === "call") void onCall(slot, msg);
  });

  worker.on("error", (err) => {
    slot.lastError = err;
    readyReject(err);
  });

  worker.on("exit", (code) => {
    if (slot.terminated) return;
    const err = slot.lastError;
    const isOom = err?.code === "ERR_WORKER_OUT_OF_MEMORY" || /out of memory|JS heap out of memory/i.test(String(err?.message ?? ""));
    onCrash(slot, isOom ? "oom" : "crash", err?.message ?? `worker exited with code ${code}`);
  });

  await readyPromise;
  return slot;
}
