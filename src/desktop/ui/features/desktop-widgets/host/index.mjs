import { fuyuDesktopWidgetsV1 } from "@fuyu/plugin-services";
import { parseDesktopWidgetsSettings } from "../model.ts";
import {
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  MAX_WIDGETS_PER_PLUGIN,
  diffDesktopWidgetInstances,
  isWidgetOwnedByCaller,
  listPublicInstances,
  logicError,
  ownerPluginOfItem,
  planAddWidget,
  planRemoveWidget,
  planUpdateWidget,
  toPublicDisplays,
  validateAddParams,
} from "../serviceLogic.ts";
import { buildEntryInfo, buildOwnedWidgetsMap } from "./ownedWidgets.mjs";

export const name = "desktop-widgets";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const STORAGE_KEY = "fuyu-desktop-widgets";
const GRANT_DECISION_EVENT = "desktopWidgets.grantDecision";
const MAX_CAS_RETRIES = 4;
const GRANT_WAIT_TIMEOUT_MS = 60_000;
const BOOTSTRAP_WAIT_TIMEOUT_MS = 2_000;
const BOOTSTRAP_POLL_MS = 40;

function loaderEntries(ctx) {
  return ctx?.loader && typeof ctx.loader.entries === "function" ? [...ctx.loader.entries()] : [];
}

function entryInfo(entry, callerWindow = null, locale = "zh-CN") {
  return buildEntryInfo(entry, {
    sourceSymbol: SOURCE,
    tierSymbol: TIER,
    builtinOwner: BUILTIN_DESKTOP_WIDGETS_OWNER,
    callerWindow,
    locale,
  });
}

function requirePluginCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId) {
    throw logicError("forbidden", "fuyu.desktop-widgets/v1 requires a plugin caller");
  }
  const entry = loaderEntries(ctx).find((item) => item?.options?.id === pluginId) ?? null;
  const locale = typeof ctx?.locale?.current === "function" ? ctx.locale.current() : "zh-CN";
  return { ...entryInfo(entry, caller?.window ?? null, locale), pluginId };
}

function statusHasSystemRead(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId) return Boolean(caller?.window);
  const entry = loaderEntries(ctx).find((item) => item?.options?.id === pluginId) ?? null;
  return entryInfo(entry, caller?.window ?? null).hasSystemRead;
}

export function apply(ctx) {
  const logger = ctx.logger("desktop-widgets");
  let initialized = false;
  let lastRaw = null;
  let lastInstances = [];
  const pendingGrants = new Map();
  const bootstrapWaiters = new Set();

  const callRust = (method, params) => ctx.rust.call(`desktopWidgets.${method}`, params);

  let provider = null;

  const recipientsForOwner = (ownerPlugin) => {
    const targets = new Set();
    for (const entry of loaderEntries(ctx)) {
      const info = entryInfo(entry);
      if (!info.pluginId || !info.active) continue;
      if (info.pluginId === ownerPlugin || info.hasLayoutPermission) {
        targets.add(info.pluginId);
      }
    }
    return targets;
  };

  const observeState = (state, emitEvents = true) => {
    const raw = typeof state?.raw === "string" ? state.raw : null;
    const displays = Array.isArray(state?.displays) ? state.displays : [];
    const entries = loaderEntries(ctx);
    const pluginIds = entries
      .map((entry) => entry?.options?.id)
      .filter((id) => typeof id === "string" && id.length > 0);
    const ownedMap = buildOwnedWidgetsMap(entries, SOURCE);
    const nextInstances = listPublicInstances(raw, displays, pluginIds, ownedMap);
    if (!initialized) {
      initialized = true;
      lastRaw = raw;
      lastInstances = nextInstances;
      return { raw, displays, pluginIds, ownedMap, instances: nextInstances };
    }
    if (raw === lastRaw) {
      return { raw, displays, pluginIds, ownedMap, instances: lastInstances };
    }
    const events = emitEvents ? diffDesktopWidgetInstances(lastInstances, nextInstances) : [];
    lastRaw = raw;
    lastInstances = nextInstances;
    if (provider && events.length > 0) {
      for (const ev of events) {
        for (const targetPlugin of recipientsForOwner(ev.ownerPlugin)) {
          provider.emitOwn(ev.type, ev.payload, targetPlugin);
        }
      }
    }
    return { raw, displays, pluginIds, ownedMap, instances: nextInstances };
  };

  const readState = async (emitEvents = true) => {
    const state = await callRust("state", null);
    const observed = observeState(state, emitEvents);
    return { state, ...observed };
  };

  const waitForBootstrapStep = (ms) =>
    new Promise((resolve) => {
      const done = () => {
        clearTimeout(timer);
        bootstrapWaiters.delete(done);
        resolve();
      };
      const timer = setTimeout(done, ms);
      timer.unref?.();
      bootstrapWaiters.add(done);
    });

  const wakeBootstrapWaiters = () => {
    for (const done of [...bootstrapWaiters]) done();
  };

  const readBootstrappedState = async () => {
    const deadline = Date.now() + BOOTSTRAP_WAIT_TIMEOUT_MS;
    while (true) {
      const current = await readState(true);
      if (current.raw !== null || current.state?.bootstrapping !== true) return current;
      const remaining = deadline - Date.now();
      if (remaining <= 0) return current;
      await waitForBootstrapStep(Math.min(BOOTSTRAP_POLL_MS, remaining));
    }
  };

  const ensureAddGrant = async (info) => {
    if (pendingGrants.has(info.pluginId)) {
      throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
    }
    let waiter = null;
    pendingGrants.set(info.pluginId, {
      requestId: null,
      settle: null,
      timer: null,
    });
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
      if (grant?.granted === true) return true;
      if (grant?.status === "pending") {
        throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
      }
      if (grant?.status === "prompting" && typeof grant.requestId === "number") {
        return await new Promise((resolve) => {
          const timer = setTimeout(() => resolve(false), GRANT_WAIT_TIMEOUT_MS);
          timer.unref?.();
          waiter = { requestId: grant.requestId, settle: resolve, timer };
          pendingGrants.set(info.pluginId, waiter);
        });
      }
      return false;
    } finally {
      if (waiter?.timer) clearTimeout(waiter.timer);
      const current = pendingGrants.get(info.pluginId);
      if (!waiter || current === waiter) pendingGrants.delete(info.pluginId);
    }
  };

  provider = ctx.services.provide(fuyuDesktopWidgetsV1, {
    status: async (_params, caller) => {
      const hasSystemRead = statusHasSystemRead(ctx, caller);
      const { state, raw, displays } = await readState(true);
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
      const info = requirePluginCaller(ctx, caller);
      const { instances } = await readState(true);
      const visible = info.hasLayoutPermission
        ? instances
        : instances.filter((item) => item.ownerPlugin === info.pluginId);
      return { instances: visible };
    },

    add: async (params, caller) => {
      const info = requirePluginCaller(ctx, caller);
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

      const initial = await readBootstrappedState();
      const initialSettings = initial.raw ? parseDesktopWidgetsSettings(initial.raw) : null;
      const ownInitialCount = initialSettings
        ? initialSettings.widgets.filter(
            (item) => ownerPluginOfItem(item, initial.pluginIds, initial.ownedMap) === info.pluginId,
          ).length
        : 0;
      if (ownInitialCount >= MAX_WIDGETS_PER_PLUGIN) {
        return { placed: false, reason: "limit" };
      }

      const granted = await ensureAddGrant(info);
      if (!granted) {
        return { placed: false, reason: "denied" };
      }

      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await readBootstrappedState();
        const plan = planAddWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          defaultSize: info.defaultSize,
          validated,
          displays: current.displays,
          knownPluginIds: current.pluginIds,
          ownedWidgetsByPlugin: current.ownedMap,
        });
        if (!plan.ok) return { placed: false, reason: plan.reason };
        let committed;
        try {
          committed = await callRust("mutate", { before: current.raw, after: plan.afterRaw });
        } catch (error) {
          if (error?.code === "not-ready") {
            await waitForBootstrapStep(BOOTSTRAP_POLL_MS);
            continue;
          }
          throw error;
        }
        if (!committed?.conflict) {
          observeState({ ...current.state, raw: committed?.current ?? plan.afterRaw }, true);
          return { placed: true, instanceId: plan.instance.instanceId, instance: plan.instance };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },

    update: async (params, caller) => {
      const info = requirePluginCaller(ctx, caller);
      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await readState(true);
        const plan = planUpdateWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          hasLayoutPermission: info.hasLayoutPermission,
          params,
          displays: current.displays,
          knownPluginIds: current.pluginIds,
          ownedWidgetsByPlugin: current.ownedMap,
        });
        if (!plan.ok) return { updated: false, reason: plan.reason };
        const committed = await callRust("mutate", { before: current.raw, after: plan.afterRaw });
        if (!committed?.conflict) {
          observeState({ ...current.state, raw: committed?.current ?? plan.afterRaw }, true);
          return { updated: true, instance: plan.instance };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },

    remove: async (params, caller) => {
      const info = requirePluginCaller(ctx, caller);
      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await readState(true);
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
          observeState({ ...current.state, raw: committed?.current ?? plan.afterRaw }, true);
          return { removed: true };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },
  });

  if (typeof ctx?.rust?.call === "function") {
    void readState(false).catch((error) => logger.warn(`could not initialize desktop widgets state: ${error?.message ?? error}`));
  }
  if (typeof ctx?.rust?.on === "function") {
    const offSettings = ctx.rust.on("settings.changed", (payload) => {
      if (Array.isArray(payload?.keys) && payload.keys.includes(STORAGE_KEY)) {
        wakeBootstrapWaiters();
        void readState(true).catch((error) => logger.warn(`could not refresh desktop widgets state: ${error?.message ?? error}`));
      }
    });
    const offGrant = ctx.rust.on(GRANT_DECISION_EVENT, (payload) => {
      const pluginId = typeof payload?.pluginId === "string" ? payload.pluginId : "";
      const waiter = pendingGrants.get(pluginId);
      if (!waiter || typeof waiter.settle !== "function") return;
      if (typeof payload?.requestId === "number" && waiter.requestId !== null && payload.requestId !== waiter.requestId) return;
      waiter.settle(payload?.granted === true);
    });
    if (typeof ctx.effect === "function") {
      ctx.effect(
        () => () => {
          offSettings();
          offGrant();
          for (const waiter of pendingGrants.values()) {
            if (waiter.timer) clearTimeout(waiter.timer);
            waiter.settle?.(false);
          }
          pendingGrants.clear();
          wakeBootstrapWaiters();
        },
        "desktop-widgets.settings.sync",
      );
    }
  }
}
