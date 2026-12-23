import { serviceError } from "./services.mjs";
import { sanitizeWorkerLog } from "./worker-faults.mjs";
import {
  emitRemoteService,
  publishSubHostWindowEvent,
  verifyRpcOwnership,
} from "./worker-slot.mjs";

export function dispatchWorkerNotify(pool, slot, method, params) {
  if (slot.terminated) return;
  if (method === "worker.state") {
    if (typeof params?.load?.cpuRatio === "number") slot.cpuRatio = params.load.cpuRatio;
    for (const st of Array.isArray(params?.plugins) ? params.plugins : []) {
      if (!slot.assigned.has(st?.id) || (slot.replacing?.get(st.id) ?? 0) > (params.round ?? 0)) continue;
      slot.replacing?.delete(st.id);
      const prev = pool.statuses.get(st.id)?.state;
      pool.statuses.set(st.id, { ...st, tier: "worker" });
      if (prev === "running" && st.state !== "running") {
        pool.serviceHub?.root?.emit?.("plugin-base/remote-plugin-gone", st.id);
      }
    }
    for (const plugin of slot.assigned) pool.timersByPlugin.delete(plugin);
    for (const [plugin, count] of Object.entries(params?.timers ?? {})) {
      if (slot.assigned.has(plugin) && count > 0) pool.timersByPlugin.set(plugin, count);
    }
    pool.changed();
  } else if (method === "worker.log") {
    const cleanLog = sanitizeWorkerLog(slot, params, pool.entryOfId);
    if (cleanLog) pool.logs?.push(cleanLog);
    if (cleanLog?.plugin) pool.devLog?.remoteLogger(cleanLog.plugin, cleanLog);
  } else if (method === "worker.console" && slot.assigned.has(params?.plugin)) {
    pool.devLog?.remoteConsole(params.plugin, params);
  } else if (method === "worker.fault" && slot.assigned.has(params?.plugin)) {
    pool.devLog?.fault(params.plugin, params.message ?? "worker fault");
    pool.gate?.fault(params.plugin, new Error(params.message ?? "worker fault"));
  } else if (method === "clients.publish" && slot.assigned.has(params?.plugin)) {
    pool.onClientMessage?.(params);
  } else if (method === "window.publish") {
    publishSubHostWindowEvent({
      extensions: pool.extensions,
      allowedPlugins: slot.assigned,
      params,
      settleIsland: (res) =>
        void slot.call("window.call", { method: "island.result", params: res, window: "island", plugin: null }).catch(() => null),
    });
  } else if (method === "worker.emitService" && slot.assigned.has(params?.plugin)) {
    emitRemoteService(pool.remoteProviders, params.plugin, params);
  }
}

export async function dispatchWorkerCall(pool, slot, msg, workerWindow) {
  try {
    const { method, params } = msg;
    if (method === "net.fetch") {
      if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", "unassigned plugin network request");
      if (!pool.netGateway) throw serviceError("network-gateway-unavailable", "network gateway is not available");
      return slot.reply(msg.id, await pool.netGateway.serializeExecute(params));
    }
    if (method === "service.call") {
      if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", `worker cannot call service as ${params?.plugin}`);
      pool.serviceHub?.allowed?.({ plugin: params.plugin }, params.service);
      const res = await pool.serviceHub.invoke(params.service, params.method, params.params, { plugin: params.plugin }, {
        timeoutMs: params.timeoutMs,
        onProgress: (chunk) => slot.progress(msg.id, chunk),
      });
      return slot.reply(msg.id, res);
    }
    if (method === "service.on" || method === "service.off") {
      if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", `worker cannot subscribe as ${params?.plugin}`);
      return slot.reply(msg.id, pool.serviceHub.windowCall(method, params, workerWindow, params.plugin));
    }
    if (method === "worker.provide") {
      if (!slot.assigned.has(params?.plugin)) throw serviceError("forbidden", "unassigned plugin cannot provide service");
      pool.registerRemoteProvider(slot, params.plugin, params.definition, Boolean(params.replacing));
      return slot.reply(msg.id, true);
    }
    if (method === "worker.unprovide") {
      if (slot.assigned.has(params?.plugin)) pool.unregisterRemoteProvider(params.plugin, params.service);
      return slot.reply(msg.id, true);
    }
    if (method === "rpc.call") {
      if (!pool.rpc || !verifyRpcOwnership(params?.method, params?.params, slot.assigned, pool.entryOfId)) {
        throw serviceError("forbidden", `worker cannot call Rust ${params?.method}`);
      }
      if (slot.leaving && params.method === "pluginKernel.windowControl") return slot.reply(msg.id, null);
      const answer = await pool.rpc.call(params.method, params.params);
      const opened = params.method === "pluginKernel.windowOpen" ? params.params.spec.pluginId : null;
      if (opened && !pool.isManaged(opened)) pool.closeWindows(opened);
      return slot.reply(msg.id, answer);
    }
    throw serviceError("no-method", `WorkerPoolHub has no method ${method}`);
  } catch (error) {
    slot.reply(msg.id, null, error);
  }
}
