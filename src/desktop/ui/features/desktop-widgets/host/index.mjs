import { fuyuDesktopWidgetsV1 } from "@fuyu/plugin-services";
import { parseDesktopWidgetsSettings } from "../model.ts";
import {
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  MAX_WIDGETS_PER_PLUGIN,
  isWidgetOwnedByCaller,
  logicError,
  ownerPluginOfItem,
  planAddWidget,
  planRemoveWidget,
  planUpdateWidget,
  toPublicDisplays,
  validateAddParams,
} from "../serviceLogic.ts";
import {
  formatInstanceForCaller,
  maskDisplayIdWithSalt,
  resolveDisplaySalt,
} from "./displayIds.mjs";
import { buildEntryInfo } from "./ownedWidgets.mjs";
import { BOOTSTRAP_POLL_MS, createDesktopWidgetsStateSync } from "./stateSync.mjs";

export const name = "desktop-widgets";
export const inject = { clients: { required: false } };

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const STORAGE_KEY = "fuyu-desktop-widgets";
const GRANT_DECISION_EVENT = "desktopWidgets.grantDecision";
const MAX_CAS_RETRIES = 4;
const GRANT_WAIT_TIMEOUT_MS = 60_000;

function readLoaderEntries(ctx) {
  return ctx?.loader && typeof ctx.loader.entries === "function" ? [...ctx.loader.entries()] : [];
}

export function apply(ctx) {
  const logger = ctx.logger("desktop-widgets");
  const displaySalt = resolveDisplaySalt(ctx?.dataDir);
  const maskDisplayId = (rawDisplayId) => maskDisplayIdWithSalt(rawDisplayId, displaySalt);
  const pendingGrants = new Map();
  let provider = null;

  const callRust = (method, params) => ctx.rust.call(`desktopWidgets.${method}`, params);
  const loaderEntries = () => readLoaderEntries(ctx);

  let stateSync = null;
  const entryInfo = (entry, callerWindow = null, locale = "zh-CN") =>
    buildEntryInfo(entry, {
      sourceSymbol: SOURCE,
      tierSymbol: TIER,
      builtinOwner: BUILTIN_DESKTOP_WIDGETS_OWNER,
      callerWindow,
      locale,
      runtimeOwnedMap: stateSync ? stateSync.mergedRuntimeOwnedMap() : null,
    });

  stateSync = createDesktopWidgetsStateSync({
    ctx,
    sourceSymbol: SOURCE,
    callRust,
    loaderEntries,
    entryInfo,
    maskDisplayId,
    getProvider: () => provider,
  });

  const requirePluginCaller = (caller) => {
    const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!pluginId) {
      throw logicError("forbidden", "fuyu.desktop-widgets/v1 requires a plugin caller");
    }
    const entry = loaderEntries().find((item) => item?.options?.id === pluginId) ?? null;
    const locale = typeof ctx?.locale?.current === "function" ? ctx.locale.current() : "zh-CN";
    return { ...entryInfo(entry, caller?.window ?? null, locale), pluginId };
  };

  const statusHasSystemRead = (caller) => {
    const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!pluginId) return Boolean(caller?.window);
    const entry = loaderEntries().find((item) => item?.options?.id === pluginId) ?? null;
    return entryInfo(entry, caller?.window ?? null).hasSystemRead;
  };

  const ensureAddGrant = async (info) => {
    if (pendingGrants.has(info.pluginId)) {
      throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
    }
    let waiter = null;
    pendingGrants.set(info.pluginId, { requestId: null, settle: null, timer: null });
    try {
      let grant;
      try {
        grant = await callRust("ensureAddGrant", {
          pluginId: info.pluginId,
          pluginName: info.readableName,
          prompt: !info.isRestricted,
        });
      } catch (error) {
        if (error?.code === "pending" || error?.code === "pending-confirmation") {
          throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
        }
        throw error;
      }
      if (grant?.granted === true) return "granted";
      if (grant?.status === "pending") {
        throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
      }
      if (grant?.status === "not-foreground" || grant?.status === "background") {
        return "not-foreground";
      }
      if (grant?.status === "prompting" && typeof grant.requestId === "number") {
        return await new Promise((resolve) => {
          const timer = setTimeout(() => resolve("denied"), GRANT_WAIT_TIMEOUT_MS);
          timer.unref?.();
          waiter = { requestId: grant.requestId, settle: resolve, timer };
          pendingGrants.set(info.pluginId, waiter);
        });
      }
      return "denied";
    } finally {
      if (waiter?.timer) clearTimeout(waiter.timer);
      const current = pendingGrants.get(info.pluginId);
      if (!waiter || current === waiter) pendingGrants.delete(info.pluginId);
    }
  };

  stateSync.registerSyncSlotOwners();

  provider = ctx.services.provide(fuyuDesktopWidgetsV1, {
    status: async (_params, caller) => {
      const hasSystemRead = statusHasSystemRead(caller);
      const { state, raw, displays } = await stateSync.readState(true);
      const settings = parseDesktopWidgetsSettings(raw);
      const supported = state?.supported !== false;
      const enabled = supported && state?.builtinEnabled !== false && settings.enabled;
      return {
        supported,
        enabled,
        visible: Boolean(enabled && state?.visible),
        locked: settings.locked,
        ...(hasSystemRead ? { displays: toPublicDisplays(displays) } : {}),
      };
    },

    list: async (_params, caller) => {
      const info = requirePluginCaller(caller);
      const { instances } = await stateSync.readState(true);
      const visible = info.hasLayoutPermission
        ? instances
        : instances.filter((item) => item.ownerPlugin === info.pluginId);
      return {
        instances: visible.map((item) => formatInstanceForCaller(item, info.hasSystemRead, maskDisplayId)),
      };
    },

    add: async (params, caller) => {
      const info = requirePluginCaller(caller);
      const validated = validateAddParams(params);
      if (
        !validated.validWidgetFormat ||
        !isWidgetOwnedByCaller({
          widgetId: validated.widgetId,
          callerPlugin: info.pluginId,
          canPlaceDesktopWidgets: info.canPlaceDesktopWidgets,
          ownedWidgetIds: info.ownedWidgetIds,
        })
      ) {
        return { placed: false, reason: "unknown-widget" };
      }

      const initial = await stateSync.readBootstrappedState();
      const initialSettings = initial.raw ? parseDesktopWidgetsSettings(initial.raw) : null;
      const ownInitialCount = initialSettings
        ? initialSettings.widgets.filter(
            (item) => ownerPluginOfItem(item, initial.pluginIds, initial.ownedMap) === info.pluginId,
          ).length
        : 0;
      if (ownInitialCount >= MAX_WIDGETS_PER_PLUGIN) {
        return { placed: false, reason: "limit" };
      }

      const grantDecision = await ensureAddGrant(info);
      if (grantDecision !== "granted") {
        return { placed: false, reason: grantDecision };
      }

      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await stateSync.readBootstrappedState();
        const plan = planAddWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          defaultSize: info.defaultSize,
          validated,
          displays: current.displays,
          knownPluginIds: current.pluginIds,
          ownedWidgetsByPlugin: current.ownedMap,
          maskDisplayId,
        });
        if (!plan.ok) return { placed: false, reason: plan.reason };
        let committed;
        try {
          committed = await callRust("mutate", { before: current.raw, after: plan.afterRaw });
        } catch (error) {
          if (error?.code === "not-ready") {
            await stateSync.waitForBootstrapStep(BOOTSTRAP_POLL_MS);
            continue;
          }
          throw error;
        }
        if (!committed?.conflict) {
          stateSync.observeState({ ...current.state, raw: committed?.current ?? plan.afterRaw }, true);
          const formatted = formatInstanceForCaller(plan.instance, info.hasSystemRead, maskDisplayId);
          return { placed: true, instanceId: formatted.instanceId, instance: formatted };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },

    update: async (params, caller) => {
      const info = requirePluginCaller(caller);
      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await stateSync.readState(true);
        const plan = planUpdateWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          hasLayoutPermission: info.hasLayoutPermission,
          params,
          displays: current.displays,
          knownPluginIds: current.pluginIds,
          ownedWidgetsByPlugin: current.ownedMap,
          maskDisplayId,
        });
        if (!plan.ok) return { updated: false, reason: plan.reason };
        const committed = await callRust("mutate", { before: current.raw, after: plan.afterRaw });
        if (!committed?.conflict) {
          stateSync.observeState({ ...current.state, raw: committed?.current ?? plan.afterRaw }, true);
          return {
            updated: true,
            instance: formatInstanceForCaller(plan.instance, info.hasSystemRead, maskDisplayId),
          };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },

    remove: async (params, caller) => {
      const info = requirePluginCaller(caller);
      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await stateSync.readState(true);
        const plan = planRemoveWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          hasLayoutPermission: info.hasLayoutPermission,
          params,
          knownPluginIds: current.pluginIds,
          ownedWidgetsByPlugin: current.ownedMap,
        });
        if (!plan.ok) return { removed: false };
        const committed = await callRust("mutate", { before: current.raw, after: plan.afterRaw });
        if (!committed?.conflict) {
          stateSync.observeState({ ...current.state, raw: committed?.current ?? plan.afterRaw }, true);
          return { removed: true };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },
  });

  if (typeof ctx?.rust?.call === "function") {
    void stateSync
      .readState(false)
      .catch((error) => logger.warn(`could not initialize desktop widgets state: ${error?.message ?? error}`));
  }
  if (typeof ctx?.rust?.on === "function") {
    const offSettings = ctx.rust.on("settings.changed", (payload) => {
      if (Array.isArray(payload?.keys) && payload.keys.includes(STORAGE_KEY)) {
        stateSync.wakeBootstrapWaiters();
        void stateSync
          .readState(true)
          .catch((error) => logger.warn(`could not refresh desktop widgets state: ${error?.message ?? error}`));
      }
    });
    const offGrant = ctx.rust.on(GRANT_DECISION_EVENT, (payload) => {
      const pluginId = typeof payload?.pluginId === "string" ? payload.pluginId : "";
      const waiter = pendingGrants.get(pluginId);
      if (!waiter || typeof waiter.settle !== "function") return;
      if (typeof payload?.requestId === "number" && waiter.requestId !== null && payload.requestId !== waiter.requestId) return;
      const decision =
        payload?.granted === true
          ? "granted"
          : payload?.reason === "not-foreground" || payload?.reason === "background"
            ? "not-foreground"
            : "denied";
      waiter.settle(decision);
    });
    if (typeof ctx.effect === "function") {
      ctx.effect(
        () => () => {
          offSettings();
          offGrant();
          for (const waiter of pendingGrants.values()) {
            if (waiter.timer) clearTimeout(waiter.timer);
            waiter.settle?.("denied");
          }
          pendingGrants.clear();
          stateSync.wakeBootstrapWaiters();
        },
        "desktop-widgets.settings.sync",
      );
    }
  }
}
