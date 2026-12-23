import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { readOwnFile, refusedWrite, writeOwnFile } from "../../../../../packages/own-data-file/src/index.mjs";
import {
  BASE_PLUGIN_ID,
  BUILTIN_DESKTOP_WIDGETS_OWNER,
  STARTER_WIDGET_CATALOG,
  STORAGE_KEY,
  type BaseWidgetsViewState,
  type DesktopLayoutPreset,
  type DesktopWidgetSize,
  type ExternalWidgetSummary,
  type HostDisplayRecord,
} from "./types.ts";
import { isPlainObject, parseDesktopWidgetsSettings } from "./model.ts";
import { formatEventPayloadForCaller } from "./displayIds.ts";
import { diffDesktopWidgetInstances, listPublicInstances, logicError, type InstanceDiffEvent } from "./serviceLogic.ts";

const VALID_WIDGET_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
const PRESETS_FILE = "presets.json";
const MAX_PRESETS = 16;

export type ContributorRecord = {
  id: string;
  active?: boolean;
  restricted?: boolean;
  hasLayoutPermission?: boolean;
  hasSystemRead?: boolean;
  canPlaceDesktopWidgets?: boolean;
  ownedWidgetIds?: string[] | null;
  defaultSize?: DesktopWidgetSize;
  displayName?: string | Record<string, string> | null;
};

export type CanvasClientLike = {
  state(): Promise<{
    supported?: boolean;
    open?: boolean;
    visible?: boolean;
    bootstrapping?: boolean;
    builtinEnabled?: boolean;
    displays?: HostDisplayRecord[];
    plugins?: ContributorRecord[];
  }>;
  syncOwnedWidgets(params: { ownedWidgets: Record<string, string[]> }): Promise<unknown>;
};

export type SettingsKvClientLike = {
  get(params: { key: string }): Promise<{ raw?: string | null; version?: number; bootstrapping?: boolean }>;
};

export type ProviderLike = {
  emitOwn(event: InstanceDiffEvent["type"], payload: unknown, targetPlugin: string): void;
};

function presetsFrom(raw: unknown): DesktopLayoutPreset[] {
  if (!Array.isArray(raw)) throw new Error("it is not a list of layout presets");
  return raw
    .filter((item): item is DesktopLayoutPreset => isPlainObject(item) && typeof item.id === "string" && typeof item.name === "string" && Array.isArray(item.items))
    .slice(0, MAX_PRESETS);
}

export function readPresets(dataDir?: string | null): DesktopLayoutPreset[] {
  if (!dataDir) return [];
  return readOwnFile(join(dataDir, PRESETS_FILE), presetsFrom).value ?? [];
}

export function changePresets(dataDir: string | null | undefined, locale: string, change: (presets: DesktopLayoutPreset[]) => DesktopLayoutPreset[]): void {
  if (!dataDir) return;
  const file = join(dataDir, PRESETS_FILE);
  const { state, value } = readOwnFile(file, presetsFrom);
  if (state === "unreadable") throw refusedWrite(locale);
  writeOwnFile(file, change(value ?? []).slice(0, MAX_PRESETS), { parse: presetsFrom, locale });
}

function readablePluginName(displayName: ContributorRecord["displayName"], fallback: string, locale: string): string {
  if (typeof displayName === "string" && displayName.trim()) return displayName.trim();
  if (isPlainObject(displayName)) {
    const text = locale.startsWith("en")
      ? (displayName.en ?? displayName["zh-CN"])
      : (displayName["zh-CN"] ?? displayName.en);
    if (typeof text === "string" && text.trim()) return text.trim();
  }
  return fallback;
}

export function createBaseStateSync(input: {
  ctx: Context;
  canvas: CanvasClientLike;
  settingsKv: SettingsKvClientLike;
  maskDisplayId: (rawDisplayId: string) => string;
  getProvider: () => ProviderLike | null;
  onViewChanged?: () => void;
}) {
  let initialized = false;
  let lastRaw: string | null = null;
  let lastInstances = listPublicInstances(null, []);
  let lastPlugins: ContributorRecord[] = [];
  let lastSyncedOwnedKey = "";
  const runtimeSlotsByWindow = new Map<string, Map<string, Set<string>>>();

  const mergedRuntimeOwnedMap = (): Map<string, Set<string>> => {
    const out = new Map<string, Set<string>>();
    for (const perWin of runtimeSlotsByWindow.values()) {
      for (const [pluginId, widgetIds] of perWin.entries()) {
        let bucket = out.get(pluginId);
        if (!bucket) {
          bucket = new Set<string>();
          out.set(pluginId, bucket);
        }
        for (const wid of widgetIds) bucket.add(wid);
      }
    }
    return out;
  };

  const buildOwnedMap = (): Map<string, Set<string>> => {
    const runtime = mergedRuntimeOwnedMap();
    const out = new Map<string, Set<string>>();
    for (const rec of lastPlugins) {
      if (!rec?.id) continue;
      const set = new Set<string>();
      if (Array.isArray(rec.ownedWidgetIds)) {
        for (const wid of rec.ownedWidgetIds) {
          if (typeof wid === "string" && VALID_WIDGET_ID.test(wid)) set.add(wid);
        }
      }
      const rset = runtime.get(rec.id);
      if (rset) for (const wid of rset) set.add(wid);
      if (set.size > 0) out.set(rec.id, set);
    }
    for (const [pid, rset] of runtime.entries()) {
      if (rset.size === 0) continue;
      const merged = new Set(out.get(pid) ?? []);
      for (const wid of rset) merged.add(wid);
      out.set(pid, merged);
    }
    return out;
  };

  const syncOwnedWidgets = (ownedMap: Map<string, Set<string>>) => {
    const serialized: Record<string, string[]> = {};
    for (const [pluginId, set] of [...ownedMap.entries()].sort(([a], [b]) => a.localeCompare(b))) {
      if (set.size === 0) continue;
      serialized[pluginId] = [...set].sort();
    }
    const key = JSON.stringify(serialized);
    if (key === lastSyncedOwnedKey) return;
    lastSyncedOwnedKey = key;
    void input.canvas.syncOwnedWidgets({ ownedWidgets: serialized }).catch(() => undefined);
  };

  const entryInfo = (rec: ContributorRecord, callerWindow?: string | null) => {
    const isRestricted = callerWindow === "peer" || rec.restricted === true;
    const ownedMap = buildOwnedMap();
    const ownedSet = ownedMap.get(rec.id) ?? (Array.isArray(rec.ownedWidgetIds) ? new Set<string>() : null);
    return {
      pluginId: rec.id,
      isRestricted,
      hasLayoutPermission: !isRestricted && rec.hasLayoutPermission === true,
      hasSystemRead: !isRestricted && rec.hasSystemRead === true,
      canPlaceDesktopWidgets:
        rec.canPlaceDesktopWidgets === true ||
        rec.id === BUILTIN_DESKTOP_WIDGETS_OWNER ||
        rec.id === BASE_PLUGIN_ID,
      ownedWidgetIds: ownedSet,
      defaultSize: rec.defaultSize,
      active: rec.active !== false,
    };
  };

  const callerInfo = (caller?: { plugin?: string; window?: string }) => {
    const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!pluginId) throw logicError("forbidden", "fuyu.desktop-widgets/v1 requires a plugin caller");
    const rec = lastPlugins.find((item) => item?.id === pluginId) ?? { id: pluginId };
    return entryInfo(rec, caller?.window ?? null);
  };

  const statusHasSystemRead = (caller?: { plugin?: string; window?: string }): boolean => {
    const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
    if (!pluginId) return Boolean(caller?.window);
    const rec = lastPlugins.find((item) => item?.id === pluginId) ?? { id: pluginId };
    return entryInfo(rec, caller?.window ?? null).hasSystemRead;
  };

  const observeState = (
    state: {
      supported?: boolean;
      open?: boolean;
      visible?: boolean;
      bootstrapping?: boolean;
      builtinEnabled?: boolean;
      raw?: string | null;
      displays?: HostDisplayRecord[];
      plugins?: ContributorRecord[];
    },
    emitEvents = true,
  ) => {
    const raw = typeof state.raw === "string" ? state.raw : null;
    const displays = Array.isArray(state.displays) ? state.displays : [];
    if (Array.isArray(state.plugins)) lastPlugins = state.plugins;
    const pluginIds = lastPlugins.map((item) => item.id).filter(Boolean);
    const ownedMap = buildOwnedMap();
    syncOwnedWidgets(ownedMap);
    const nextInstances = listPublicInstances(raw, displays, pluginIds, ownedMap);
    if (!initialized) {
      initialized = true;
      lastRaw = raw;
      lastInstances = nextInstances;
      return { raw, displays, pluginIds, ownedMap, instances: nextInstances };
    }
    if (raw === lastRaw) {
      lastInstances = nextInstances;
      return { raw, displays, pluginIds, ownedMap, instances: nextInstances };
    }
    const events = emitEvents ? diffDesktopWidgetInstances(lastInstances, nextInstances) : [];
    lastRaw = raw;
    lastInstances = nextInstances;
    const provider = input.getProvider();
    if (provider && events.length > 0) {
      for (const ev of events) {
        for (const rec of lastPlugins) {
          const info = entryInfo(rec);
          if (!info.pluginId || !info.active) continue;
          if (info.pluginId === ev.ownerPlugin || info.hasLayoutPermission) {
            const payload = formatEventPayloadForCaller(ev.payload, info.hasSystemRead, input.maskDisplayId);
            provider.emitOwn(ev.type, payload, info.pluginId);
          }
        }
      }
    }
    input.onViewChanged?.();
    return { raw, displays, pluginIds, ownedMap, instances: nextInstances };
  };

  const readState = async (emitEvents = true) => {
    const [canvasState, kvSnap] = await Promise.all([
      input.canvas.state(),
      input.settingsKv.get({ key: STORAGE_KEY }),
    ]);
    const state = {
      ...canvasState,
      raw: typeof kvSnap?.raw === "string" ? kvSnap.raw : null,
      bootstrapping: Boolean(canvasState?.bootstrapping || kvSnap?.bootstrapping),
    };
    const observed = observeState(state, emitEvents);
    return { state, ...observed };
  };

  const handleSyncSlotOwners = (params: unknown, caller?: { window?: string }) => {
    const win = caller?.window;
    if (win !== "desktop" && win !== "island") {
      throw logicError("forbidden", "syncSlotOwners only accepts desktop or island runtime slot snapshots");
    }
    const perWin = new Map<string, Set<string>>();
    const owners = isPlainObject(params) ? params.owners : null;
    if (isPlainObject(owners)) {
      for (const [pluginId, rawIds] of Object.entries(owners)) {
        if (!pluginId || !Array.isArray(rawIds)) continue;
        const clean = new Set(
          rawIds
            .filter((item): item is string => typeof item === "string" && VALID_WIDGET_ID.test(item.trim()))
            .map((item) => item.trim()),
        );
        if (clean.size > 0) perWin.set(pluginId, clean);
      }
    }
    runtimeSlotsByWindow.set(win, perWin);
    syncOwnedWidgets(buildOwnedMap());
    input.onViewChanged?.();
    return { synced: true };
  };

  const buildViewState = async (locale: string): Promise<BaseWidgetsViewState> => {
    const { state, raw, displays, ownedMap } = await readState(true);
    const settings = parseDesktopWidgetsSettings(raw);
    const starterIds = new Set(STARTER_WIDGET_CATALOG.map((item) => item.id));
    const externalWidgets: ExternalWidgetSummary[] = [];
    for (const rec of lastPlugins) {
      if (!rec.id || rec.id === BASE_PLUGIN_ID || rec.id === BUILTIN_DESKTOP_WIDGETS_OWNER) continue;
      if (rec.active === false || rec.canPlaceDesktopWidgets !== true) continue;
      const owned = ownedMap.get(rec.id);
      const ids = owned && owned.size > 0 ? [...owned] : [rec.id];
      for (const wid of ids) {
        if (starterIds.has(wid)) continue;
        externalWidgets.push({
          id: wid,
          pluginId: rec.id,
          name: readablePluginName(rec.displayName, wid, locale),
          defaultSize: rec.defaultSize ?? "m",
        });
      }
    }
    const presets = readPresets(input.ctx.dataDir).map((p) => ({
      id: p.id,
      name: p.name,
      widgets: p.items.length,
    }));
    return {
      supported: state.supported !== false,
      open: state.open === true,
      visible: state.visible === true,
      settings,
      displays,
      externalWidgets,
      presets,
    };
  };

  return {
    callerInfo,
    statusHasSystemRead,
    observeState,
    readState,
    handleSyncSlotOwners,
    buildViewState,
  };
}
