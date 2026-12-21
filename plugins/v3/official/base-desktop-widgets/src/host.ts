import type { Context } from "@fuyu/plugin-base";
import { desktopCanvasV1, fuyuDesktopWidgetsV1, settingsKvV1 } from "@fuyu/plugin-services";
import {
  MAX_WIDGETS_PER_PLUGIN,
  STORAGE_KEY,
  type DesktopWidgetsSettings,
} from "./types.ts";
import {
  clampDesktopOpacity,
  defaultDesktopWidgetItems,
  isPlainObject,
  parseDesktopWidgetsSettings,
  serializeDesktopWidgetsSettings,
  toggleDesktopWidgetItem,
} from "./model.ts";
import { applyLayoutPreset, captureLayoutPreset } from "./presets.ts";
import { formatInstanceForCaller, maskDisplayIdWithSalt, resolveDisplaySalt } from "./displayIds.ts";
import {
  isWidgetOwnedByCaller,
  logicError,
  ownerPluginOfItem,
  toPublicDisplays,
} from "./serviceLogic.ts";
import { planAddWidget, planRemoveWidget, planUpdateWidget, validateAddParams } from "./widgetPlans.ts";
import { createBaseStateSync, readPresets, writePresets, type ProviderLike } from "./stateSync.ts";

const MAX_CAS_RETRIES = 4;
const GRANT_WAIT_TIMEOUT_MS = 60_000;

export const name = "@fuyu/base-desktop-widgets";

export const inject = {
  "desktop.canvas/v1": null,
  "settings.kv/v1": null,
  clients: { required: false },
  commands: { required: false },
  locale: { required: false },
  settings: { required: false },
};

export function apply(ctx: Context) {
  const displaySalt = resolveDisplaySalt(ctx.dataDir);
  const maskDisplayId = (rawId: string) => maskDisplayIdWithSalt(rawId, displaySalt);
  const canvas = ctx.services.get(desktopCanvasV1);
  const settingsKv = ctx.services.get(settingsKvV1);
  type GrantWaiter = {
    requestId: number | null;
    settle: ((decision: "granted" | "denied" | "not-foreground") => void) | null;
    cancelTimer: (() => void) | null;
  };
  const pendingGrants = new Map<string, GrantWaiter>();
  let provider: ProviderLike | null = null;

  const publishChanged = () => {
    try {
      ctx.clients?.publish("stateChanged", { at: Date.now() });
    } catch {
      void 0;
    }
  };

  const stateSync = createBaseStateSync({
    ctx,
    canvas: canvas as unknown as Parameters<typeof createBaseStateSync>[0]["canvas"],
    settingsKv: settingsKv as unknown as Parameters<typeof createBaseStateSync>[0]["settingsKv"],
    maskDisplayId,
    getProvider: () => provider,
    onViewChanged: publishChanged,
  });

  const commitLayout = async (before: string | null, after: string) => {
    const committed = await settingsKv.cas({ key: STORAGE_KEY, before, after });
    return {
      conflict: committed?.conflict === true,
      current: typeof committed?.raw === "string" ? committed.raw : null,
    };
  };

  const mutateUserSettings = async (
    updater: (current: DesktopWidgetsSettings, displays: Awaited<ReturnType<typeof stateSync.readState>>["displays"]) => DesktopWidgetsSettings,
  ) => {
    for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
      const current = await stateSync.readState(true);
      const base = parseDesktopWidgetsSettings(current.raw);
      const next = updater(base, current.displays);
      const afterRaw = serializeDesktopWidgetsSettings(next);
      const committed = await commitLayout(current.raw, afterRaw);
      if (!committed.conflict) {
        stateSync.observeState({ ...current.state, raw: committed.current ?? afterRaw }, true);
        publishChanged();
        return;
      }
    }
    throw logicError("failed", "could not save desktop widgets settings due to concurrent updates");
  };

  const ensureAddGrant = async (info: { pluginId: string; isRestricted: boolean }) => {
    if (pendingGrants.has(info.pluginId)) {
      throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
    }
    const slot: { current: GrantWaiter | null } = { current: null };
    pendingGrants.set(info.pluginId, { requestId: null, settle: null, cancelTimer: null });
    try {
      let grant: { granted?: boolean; status?: string | null; requestId?: number | null } | null = null;
      try {
        grant = await canvas.ensureAddGrant({ pluginId: info.pluginId, prompt: !info.isRestricted });
      } catch (error) {
        const code = (error as { code?: string })?.code;
        if (code === "pending" || code === "pending-confirmation") {
          throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
        }
        throw error;
      }
      if (grant?.granted === true) return "granted" as const;
      if (grant?.status === "pending") {
        throw logicError("pending-confirmation", "waiting for user confirmation to place desktop widgets");
      }
      if (grant?.status === "not-foreground" || grant?.status === "background") {
        return "not-foreground" as const;
      }
      if (grant?.status === "prompting" && typeof grant.requestId === "number") {
        const reqId = grant.requestId;
        return await new Promise<"granted" | "denied" | "not-foreground">((resolve) => {
          const stopTimer = ctx.setTimeout(() => resolve("denied"), GRANT_WAIT_TIMEOUT_MS);
          const created: GrantWaiter = { requestId: reqId, settle: resolve, cancelTimer: () => void stopTimer() };
          slot.current = created;
          pendingGrants.set(info.pluginId, created);
        });
      }
      return "denied" as const;
    } finally {
      slot.current?.cancelTimer?.();
      const cur = pendingGrants.get(info.pluginId);
      if (!slot.current || cur === slot.current) pendingGrants.delete(info.pluginId);
    }
  };

  const svcProvider = ctx.services.provide(fuyuDesktopWidgetsV1, {
    status: async (_params, caller) => {
      const { state, raw, displays } = await stateSync.readState(true);
      const hasSystemRead = stateSync.statusHasSystemRead(caller);
      const settings = parseDesktopWidgetsSettings(raw);
      const supported = state.supported !== false;
      const enabled = supported && state.builtinEnabled !== false && settings.enabled;
      return {
        supported,
        enabled,
        visible: Boolean(enabled && state.visible),
        locked: settings.locked,
        ...(hasSystemRead ? { displays: toPublicDisplays(displays) } : {}),
      };
    },

    list: async (_params, caller) => {
      const info = stateSync.callerInfo(caller);
      const { instances } = await stateSync.readState(true);
      const visible = info.hasLayoutPermission
        ? instances
        : instances.filter((item) => item.ownerPlugin === info.pluginId);
      return {
        instances: visible.map((item) => formatInstanceForCaller(item, info.hasSystemRead, maskDisplayId)),
      };
    },

    add: async (params, caller) => {
      const info = stateSync.callerInfo(caller);
      const validated = validateAddParams(params);
      const initial = await stateSync.readState(true);
      if (
        !validated.validWidgetFormat ||
        !isWidgetOwnedByCaller({
          widgetId: validated.widgetId,
          callerPlugin: info.pluginId,
          canPlaceDesktopWidgets: info.canPlaceDesktopWidgets,
          ownedWidgetIds: info.ownedWidgetIds,
        })
      ) {
        return { placed: false as const, reason: "unknown-widget" as const };
      }

      const initialSettings = initial.raw ? parseDesktopWidgetsSettings(initial.raw) : null;
      const ownCount = initialSettings
        ? initialSettings.widgets.filter((item) => ownerPluginOfItem(item, initial.pluginIds, initial.ownedMap) === info.pluginId).length
        : 0;
      if (ownCount >= MAX_WIDGETS_PER_PLUGIN) {
        return { placed: false as const, reason: "limit" as const };
      }

      const decision = await ensureAddGrant(info);
      if (decision !== "granted") {
        return { placed: false as const, reason: decision };
      }

      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await stateSync.readState(true);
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
        if (!plan.ok) return { placed: false as const, reason: plan.reason };
        const committed = await commitLayout(current.raw, plan.afterRaw);
        if (!committed.conflict) {
          stateSync.observeState({ ...current.state, raw: committed.current ?? plan.afterRaw }, true);
          const formatted = formatInstanceForCaller(plan.instance, info.hasSystemRead, maskDisplayId);
          return { placed: true as const, instanceId: formatted.instanceId, instance: formatted };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },

    update: async (params, caller) => {
      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await stateSync.readState(true);
        const info = stateSync.callerInfo(caller);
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
        if (!plan.ok) return { updated: false as const, reason: plan.reason };
        const committed = await commitLayout(current.raw, plan.afterRaw);
        if (!committed.conflict) {
          stateSync.observeState({ ...current.state, raw: committed.current ?? plan.afterRaw }, true);
          return {
            updated: true as const,
            instance: formatInstanceForCaller(plan.instance, info.hasSystemRead, maskDisplayId),
          };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },

    remove: async (params, caller) => {
      for (let attempt = 0; attempt < MAX_CAS_RETRIES; attempt += 1) {
        const current = await stateSync.readState(true);
        const info = stateSync.callerInfo(caller);
        const plan = planRemoveWidget({
          raw: current.raw,
          callerPlugin: info.pluginId,
          hasLayoutPermission: info.hasLayoutPermission,
          params,
          knownPluginIds: current.pluginIds,
          ownedWidgetsByPlugin: current.ownedMap,
        });
        if (!plan.ok) return { removed: false };
        const committed = await commitLayout(current.raw, plan.afterRaw);
        if (!committed.conflict) {
          stateSync.observeState({ ...current.state, raw: committed.current ?? plan.afterRaw }, true);
          return { removed: true };
        }
      }
      throw logicError("failed", "could not save desktop widgets layout due to concurrent modifications");
    },
  });
  provider = svcProvider as unknown as ProviderLike;

  const currentLocale = () => (typeof ctx.locale?.current === "string" ? ctx.locale.current : "zh-CN");

  if (ctx.clients) {
    ctx.clients.handle("syncSlotOwners", (params, caller) => stateSync.handleSyncSlotOwners(params, caller));
    ctx.clients.handle("getState", () => stateSync.buildViewState(currentLocale()));
    ctx.clients.handle("setEnabled", async (params) => {
      const enabled = isPlainObject(params) && params.enabled === true;
      await mutateUserSettings((cur) => ({ ...cur, enabled }));
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("setMonitor", async (params) => {
      const rawKey = isPlainObject(params) && typeof params.monitorKey === "string" ? params.monitorKey.trim() : "";
      const monitorKey = rawKey ? rawKey : null;
      await mutateUserSettings((cur) => ({ ...cur, monitorKey }));
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("setOpacity", async (params) => {
      const opacity = isPlainObject(params) && typeof params.opacity === "number" ? clampDesktopOpacity(params.opacity) : 84;
      await mutateUserSettings((cur) => ({ ...cur, opacity }));
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("setLocked", async (params) => {
      const locked = isPlainObject(params) && params.locked === true;
      await mutateUserSettings((cur) => ({ ...cur, locked }));
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("toggleWidget", async (params) => {
      const widgetId = isPlainObject(params) && typeof params.widgetId === "string" ? params.widgetId.trim() : "";
      if (!widgetId) throw logicError("bad-params", "widgetId is required");
      const enabled = isPlainObject(params) && params.enabled === true;
      const pluginId = isPlainObject(params) && typeof params.pluginId === "string" && params.pluginId.trim() ? params.pluginId.trim() : undefined;
      await mutateUserSettings((cur, displays) => {
        const primary = displays.find((d) => d.primary) ?? displays[0];
        return toggleDesktopWidgetItem(
          cur,
          widgetId,
          enabled,
          pluginId,
          primary?.logicalWorkWidth ?? 1280,
          primary?.logicalWorkHeight ?? 800,
        );
      });
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("resetLayout", async () => {
      await mutateUserSettings((cur, displays) => {
        const primary = displays.find((d) => d.primary) ?? displays[0];
        return {
          ...cur,
          widgets: defaultDesktopWidgetItems(primary?.logicalWorkWidth ?? 1280, primary?.logicalWorkHeight ?? 800),
        };
      });
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("savePreset", async (params) => {
      const presetName = isPlainObject(params) && typeof params.name === "string" ? params.name.trim() : "";
      if (!presetName) throw logicError("bad-params", "preset name is required");
      const current = await stateSync.readState(true);
      const settings = parseDesktopWidgetsSettings(current.raw);
      const existing = readPresets(ctx.dataDir);
      const id = `preset-${Date.now()}`;
      const preset = captureLayoutPreset(id, presetName.slice(0, 40), settings, current.displays, Date.now());
      writePresets(ctx.dataDir, [preset, ...existing]);
      publishChanged();
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("applyPreset", async (params) => {
      const id = isPlainObject(params) && typeof params.id === "string" ? params.id.trim() : "";
      const preset = readPresets(ctx.dataDir).find((item) => item.id === id);
      if (!preset) throw logicError("not-found", `preset "${id}" not found`);
      await mutateUserSettings((cur, displays) => applyLayoutPreset(preset, cur, displays).settings);
      return stateSync.buildViewState(currentLocale());
    });
    ctx.clients.handle("deletePreset", async (params) => {
      const id = isPlainObject(params) && typeof params.id === "string" ? params.id.trim() : "";
      const remaining = readPresets(ctx.dataDir).filter((item) => item.id !== id);
      writePresets(ctx.dataDir, remaining);
      publishChanged();
      return stateSync.buildViewState(currentLocale());
    });
  }

  ctx.commands?.register("toggle-enabled", async () => {
    await mutateUserSettings((cur) => ({ ...cur, enabled: !cur.enabled }));
  });
  ctx.commands?.register("toggle-locked", async () => {
    await mutateUserSettings((cur) => ({ ...cur, locked: !cur.locked }));
  });

  void stateSync
    .readState(false)
    .catch((error: unknown) => console.warn(`[base-desktop-widgets] could not initialize desktop widgets state: ${(error as Error)?.message ?? error}`));

  const offSettings = settingsKv.on("changed", (payload) => {
    if (Array.isArray(payload?.keys) && payload.keys.includes(STORAGE_KEY)) {
      void stateSync.readState(true).catch(() => undefined);
    }
  });

  const offGrant = canvas.on("grantDecision", (payload) => {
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

  return () => {
    void offSettings();
    void offGrant();
    for (const waiter of pendingGrants.values()) {
      waiter.cancelTimer?.();
      waiter.settle?.("denied");
    }
    pendingGrants.clear();
  };
}
