import { validateExtensionSchema } from "@fuyu/plugin-manifest";
import {
  EXTENSIONS_BRIDGE_NAME, REMOTE_CALLBACK_PREFIX, assertPointName, callerInfo, canOwnPoint,
  cloneData, isObject, normalizeContributionInput, normalizePointServices, servicesForPoint,
} from "./extensionsHelpers.mjs";
import { runAs } from "../host/access.mjs";
import { pluginId } from "../host/clients.mjs";
import { entryOf, installInjectableAccessor } from "../host/owner.mjs";
import { eventKey, serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";

export function invokeRemoteCallback(ext, rawArgs) {
  const args =
    rawArgs && typeof rawArgs === "object" && rawArgs.__fuyuExtInvoke === true
      ? [rawArgs.payload, Object.freeze({ point: ext.point, id: ext.id, plugin: ext.plugin, caller: rawArgs.caller })]
      : [rawArgs];
  return runAs(ext.plugin, () => ext.handler(...args));
}

export function installRemoteExtensions(ctx, link, { allowDefine = false, unavailableError } = {}) {
  const handlesByPoint = new Map();
  let handlersBound = false;

  const ensureLocalListeners = () => {
    if (handlersBound) return;
    handlersBound = true;
    ctx.on(eventKey(EXTENSIONS_BRIDGE_NAME, "changed"), (data) => {
      const set = handlesByPoint.get(data?.point);
      if (!set) return;
      for (const h of [...set]) h.applyChanged(data);
    });
    ctx.on(eventKey(EXTENSIONS_BRIDGE_NAME, "handoff"), (data) => {
      const set = handlesByPoint.get(data?.point);
      if (!set) return;
      for (const h of [...set]) {
        if (h.plugin === data?.targetPlugin) h.applyHandoff(data?.event);
      }
    });
  };

  const definePoint = (caller, pointName, spec = {}, who = "ctx.extensions.define") => {
    if (!allowDefine) throw unavailableError(who === "ctx.extensions.consume" ? "extensions.consume" : "extensions.define");
    assertPointName(pointName, who);
    if (spec !== undefined && !isObject(spec)) throw serviceError("bad-params", `${who}(${pointName}): spec must be an object`);
    if (spec?.schema !== undefined && spec?.schema !== null) {
      const checked = validateExtensionSchema(spec.schema, `${pointName}.schema`);
      if (!checked.ok) throw serviceError("bad-params", checked.errors.map((err) => err.message).join("; "), { point: pointName, errors: checked.errors });
    }
    if (spec?.onChange !== undefined && typeof spec.onChange !== "function") {
      throw serviceError("bad-params", `ctx.extensions.define(${pointName}): spec.onChange must be a function`);
    }
    if (spec?.onHandoff !== undefined && typeof spec.onHandoff !== "function") {
      throw serviceError("bad-params", `ctx.extensions.define(${pointName}): spec.onHandoff must be a function`);
    }
    const info = callerInfo(caller);
    const services = normalizePointServices(pointName, spec, null);
    const auth = canOwnPoint(info, pointName, null, services);
    if (!auth.allowed) {
      throw serviceError("extension-point-scope", `${info.plugin} cannot define extension point "${pointName}": third-party points must match <scope>.<point>/v<N> or be covered by fuyu.replaces`, { point: pointName, plugin: info.plugin });
    }
    ensureLocalListeners();
    const plugin = info.plugin;
    const offChanged = link.listen(EXTENSIONS_BRIDGE_NAME, "changed", plugin);
    const offHandoff = link.listen(EXTENSIONS_BRIDGE_NAME, "handoff", plugin);
    const allowHandoff = spec?.allowHandoff === true || who === "ctx.extensions.consume" || servicesForPoint(pointName).length > 0;
    const listeners = new Set(spec?.onChange ? [spec.onChange] : []);
    let rawEntries = [];
    let invocableKeys = new Set();
    let currentOwner = plugin;
    let isActive = true;
    let disposed = false;

    const wrapEntries = () =>
      rawEntries.map((item) => {
        const key = `${item.plugin}:${item.id}`;
        const invocable = invocableKeys.has(key) || Boolean(item.command);
        return Object.freeze({
          id: item.id,
          plugin: item.plugin,
          kind: item.kind,
          data: cloneData(item.data),
          order: item.order,
          ...(item.command ? { command: item.command } : {}),
          ...(invocable ? { invoke: (payload) => invokeEntry(key, payload) } : {}),
        });
      });

    const record = {
      plugin,
      applyChanged(data) {
        if (disposed) return;
        currentOwner = data?.owner ?? currentOwner;
        isActive = currentOwner === plugin;
        rawEntries = Array.isArray(data?.entries) ? data.entries : [];
        invocableKeys = new Set(Array.isArray(data?.invocableKeys) ? data.invocableKeys : []);
        if (isActive && listeners.size > 0) {
          const snapshot = wrapEntries();
          for (const fn of [...listeners]) {
            try {
              fn(snapshot);
            } catch (err) {
              caller.logger?.("extensions")?.warn?.(err);
            }
          }
        }
      },
      applyHandoff(ev) {
        if (disposed || !ev) return;
        currentOwner = ev.owner ?? currentOwner;
        isActive = Boolean(ev.active);
        if (spec?.onHandoff) {
          try {
            spec.onHandoff(ev);
          } catch (err) {
            caller.logger?.("extensions")?.warn?.(err);
          }
        }
      },
    };

    let bucket = handlesByPoint.get(pointName);
    if (!bucket) handlesByPoint.set(pointName, (bucket = new Set()));
    bucket.add(record);

    const ready = link
      .remoteService(
        EXTENSIONS_BRIDGE_NAME,
        "define",
        {
          point: pointName,
          allowHandoff,
          replacing: auth.replacing,
          schema: spec?.schema ? cloneData(spec.schema) : undefined,
          multiple: spec?.multiple,
          description: spec?.description,
          service: spec?.service,
          services,
        },
        { plugin },
      )
      .then((res) => {
        if (!disposed && res && typeof res === "object") {
          currentOwner = res.owner ?? plugin;
          isActive = Boolean(res.active);
          rawEntries = Array.isArray(res.entries) ? res.entries : [];
          invocableKeys = new Set(Array.isArray(res.invocableKeys) ? res.invocableKeys : []);
        }
        return res;
      });
    link.trackInit?.(ready);

    async function invokeEntry(entryId, payload) {
      await ready;
      return link.remoteService(EXTENSIONS_BRIDGE_NAME, "invoke", { point: pointName, entryId, payload }, { plugin });
    }

    const cleanup = () => {
      if (disposed) return;
      disposed = true;
      listeners.clear();
      offChanged?.();
      offHandoff?.();
      bucket.delete(record);
      if (bucket.size === 0 && handlesByPoint.get(pointName) === bucket) handlesByPoint.delete(pointName);
      void link.remoteService(EXTENSIONS_BRIDGE_NAME, "undefine", { point: pointName }, { plugin }).catch(() => null);
    };

    const stopEffect = caller.effect(() => cleanup, `ctx.extensions.define(${pointName})`);
    ready.catch((err) => {
      cleanup();
      caller.logger?.("extensions")?.warn?.(err);
    });

    return Object.freeze({
      get point() { return pointName; },
      get owner() { return currentOwner; },
      get active() { return !disposed && isActive; },
      ready,
      list: () => wrapEntries(),
      invoke: (entryId, payload) => invokeEntry(entryId, payload),
      onChange(listener) {
        if (typeof listener !== "function") throw new TypeError(`extension point "${pointName}" onChange requires a function`);
        return caller.effect(() => {
          listeners.add(listener);
          return () => listeners.delete(listener);
        }, `ctx.extensions.onChange(${pointName})`);
      },
      dispose: () => {
        cleanup();
        return Promise.resolve(stopEffect()).then(() => {});
      },
    });
  };

  return installInjectableAccessor(ctx, "extensions", function () {
    const caller = this;
    return Object.freeze({
      define: (pointName, spec) => definePoint(caller, pointName, spec, "ctx.extensions.define"),
      consume: (pointName, spec) => definePoint(caller, pointName, { allowHandoff: true, ...spec }, "ctx.extensions.consume"),
      contribute(pointName, input) {
        assertPointName(pointName, "ctx.extensions.contribute");
        const plugin = pluginId(caller);
        const declared = entryOf(caller)?.options?.[SOURCE]?.declared ?? null;
        const normalized = normalizeContributionInput(pointName, input, declared, false);
        let command = normalized.command;
        let handlerKey = null;
        if (normalized.handler) {
          command = `${REMOTE_CALLBACK_PREFIX}${pointName}:${normalized.id}`;
          handlerKey = `${plugin}\0${command}`;
          link.extensionHandlers.set(handlerKey, { handler: normalized.handler, point: pointName, id: normalized.id, plugin });
        }
        const remoteCall = link.remoteService(
          EXTENSIONS_BRIDGE_NAME,
          "contribute",
          { point: pointName, id: normalized.id, data: normalized.data, command, order: normalized.order },
          { plugin },
        );
        link.trackInit?.(remoteCall);
        const dispose = caller.effect(() => () => {
          if (handlerKey) link.extensionHandlers.delete(handlerKey);
          void link.remoteService(EXTENSIONS_BRIDGE_NAME, "withdraw", { point: pointName, id: normalized.id }, { plugin }).catch(() => null);
        }, `ctx.extensions.contribute(${pointName}:${normalized.id})`);
        remoteCall.catch((error) => {
          if (handlerKey) link.extensionHandlers.delete(handlerKey);
          void dispose();
          caller.logger("extensions").warn(error);
        });
        return Object.assign(() => dispose(), { ready: remoteCall });
      },
      list: (pointName) => link.remoteService(EXTENSIONS_BRIDGE_NAME, "list", { point: pointName ?? null }, { plugin: pluginId(caller) }),
    });
  });
}
