import { fuyuDesktopWidgetsV1 } from "@fuyu/plugin-services";
import { parseDesktopWidgetsSettings } from "../model.ts";
import {
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  MAX_WIDGETS_PER_PLUGIN,
  diffDesktopWidgetInstances,
  listPublicInstances,
  logicError,
  ownerPluginOfItem,
  planAddWidget,
  planRemoveWidget,
  planUpdateWidget,
  toPublicDisplays,
  validateAddParams,
} from "../serviceLogic.ts";

export const name = "desktop-widgets";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const LAYOUT_PERMISSION = "desktop:layout";
const STORAGE_KEY = "fuyu-desktop-widgets";
const MAX_CAS_RETRIES = 4;

function loaderEntries(ctx) {
  return ctx?.loader && typeof ctx.loader.entries === "function" ? [...ctx.loader.entries()] : [];
}

function knownPluginIds(ctx) {
  return loaderEntries(ctx)
    .map((entry) => entry?.options?.id)
    .filter((id) => typeof id === "string" && id.length > 0);
}

function entryInfo(entry, callerWindow = null, locale = "zh-CN") {
  const pluginId = typeof entry?.options?.id === "string" && entry.options.id ? entry.options.id : null;
  const meta = entry?.options?.[SOURCE] ?? null;
  const declared = meta?.declared ?? entry?.options ?? {};
  const permissions = Array.isArray(declared.permissions)
    ? declared.permissions
    : Array.isArray(meta?.permissions)
      ? meta.permissions
      : Array.isArray(entry?.options?.permissions)
        ? entry.options.permissions
        : [];
  const slots = Array.isArray(declared.slots)
    ? declared.slots
    : Array.isArray(entry?.options?.slots)
      ? entry.options.slots
      : [];
  const desktopMeta = meta?.desktopWidgets ?? declared.desktopWidgets ?? entry?.options?.desktopWidgets ?? null;
  const kind = meta?.kind ?? declared.kind ?? entry?.options?.kind ?? null;
  const client = declared.client ?? entry?.options?.client ?? null;
  const hasDesktopClient = Array.isArray(client)
    ? client.includes("desktop")
    : Array.isArray(meta?.clients)
      ? meta.clients.some((item) => item?.window === "desktop")
      : Boolean(client && typeof client === "object" && client.desktop);
  const isRestricted = callerWindow === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  const displayName = meta?.displayName ?? declared.displayName ?? entry?.options?.displayName ?? null;
  const readableName =
    displayName && typeof displayName === "object"
      ? (locale === "en" ? displayName.en || displayName["zh-CN"] : displayName["zh-CN"] || displayName.en) || pluginId
      : typeof displayName === "string"
        ? displayName
        : pluginId;
  const canPlaceDesktopWidgets =
    pluginId === BUILTIN_DESKTOP_WIDGETS_OWNER ||
    kind === "desktop-widget" ||
    kind === "hybrid" ||
    Boolean(desktopMeta) ||
    hasDesktopClient ||
    slots.includes("desktop.widget/v1") ||
    slots.includes("island.widget/v1");
  return {
    pluginId,
    readableName,
    isRestricted,
    hasLayoutPermission: !isRestricted && permissions.includes(LAYOUT_PERMISSION),
    canPlaceDesktopWidgets,
    defaultSize: typeof desktopMeta?.defaultSize === "string" ? desktopMeta.defaultSize : undefined,
    active: entry?.options?.disabled !== true,
  };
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

export function apply(ctx) {
  const logger = ctx.logger("desktop-widgets");
  let initialized = false;
  let lastRaw = null;
  let lastInstances = [];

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
    const pluginIds = knownPluginIds(ctx);
    const nextInstances = listPublicInstances(raw, displays, pluginIds);
    if (!initialized) {
      initialized = true;
      lastRaw = raw;
      lastInstances = nextInstances;
      return { raw, displays, pluginIds, instances: nextInstances };
    }
    if (raw === lastRaw) {
      return { raw, displays, pluginIds, instances: lastInstances };
    }
    const events = emitEvents ? diffDesktopWidgetInstances(lastInstances, nextInstances) : [];
    lastRaw = raw;
    lastInstances = nextInstances;
    if (provider && events.length > 0) {
      for (const ev of events) {
        for (const targetPlugin of recipientsForOwner(ev.ownerPlugin)) {
          provider.emit(ev.type, ev.payload, targetPlugin);
        }
      }
    }
    return { raw, displays, pluginIds, instances: nextInstances };
  };

  const readState = async (emitEvents = true) => {
    const state = await callRust("state", null);
    const observed = observeState(state, emitEvents);
    return { state, ...observed };
  };

  provider = ctx.services.provide(fuyuDesktopWidgetsV1, {
    status: async () => {
      const { state, raw, displays } = await readState(true);
      const settings = parseDesktopWidgetsSettings(raw);
      const supported = state?.supported !== false;
      const enabled = supported && state?.builtinEnabled !== false && settings.enabled;
      return {
        supported,
        enabled,
        visible: Boolean(enabled && state?.visible),
        locked: settings.locked,
        displays: toPublicDisplays(displays),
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
      if (!validated.validWidgetFormat || !info.canPlaceDesktopWidgets) {
        return { placed: false, reason: "unknown-widget" };
      }

      const initial = await readState(true);
      const initialSettings = initial.raw ? parseDesktopWidgetsSettings(initial.raw) : null;
      const ownInitialCount = initialSettings
        ? initialSettings.widgets.filter((item) => ownerPluginOfItem(item, initial.pluginIds) === info.pluginId).length
        : 0;
      if (ownInitialCount >= MAX_WIDGETS_PER_PLUGIN) {
        return { placed: false, reason: "limit" };
      }

      const grant = await callRust("ensureAddGrant", {
        pluginId: info.pluginId,
        pluginName: info.readableName,
        prompt: !info.isRestricted,
      });
      if (grant?.granted !== true) {
        return { placed: false, reason: "denied" };
      }

      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await readState(true);
        const plan = planAddWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          defaultSize: info.defaultSize,
          validated,
          displays: current.displays,
          knownPluginIds: current.pluginIds,
        });
        if (!plan.ok) return { placed: false, reason: plan.reason };
        const committed = await callRust("mutate", { before: current.raw, after: plan.afterRaw });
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
    const off = ctx.rust.on("settings.changed", (payload) => {
      if (Array.isArray(payload?.keys) && payload.keys.includes(STORAGE_KEY)) {
        void readState(true).catch((error) => logger.warn(`could not refresh desktop widgets state: ${error?.message ?? error}`));
      }
    });
    if (typeof ctx.effect === "function") ctx.effect(() => off, "desktop-widgets.settings.sync");
  }
}
