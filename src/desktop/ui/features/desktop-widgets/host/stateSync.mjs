import {
  diffDesktopWidgetInstances,
  listPublicInstances,
  logicError,
} from "../serviceLogic.ts";
import { formatEventPayloadForCaller } from "./displayIds.mjs";
import { VALID_WIDGET_ID, buildOwnedWidgetsMap } from "./ownedWidgets.mjs";

const BOOTSTRAP_WAIT_TIMEOUT_MS = 2_000;
export const BOOTSTRAP_POLL_MS = 40;

export function createDesktopWidgetsStateSync({
  ctx,
  sourceSymbol,
  callRust,
  loaderEntries,
  entryInfo,
  maskDisplayId,
  getProvider,
}) {
  let initialized = false;
  let lastRaw = null;
  let lastInstances = [];
  let lastSyncedOwnedKey = "";
  const bootstrapWaiters = new Set();
  const runtimeSlotsByWindow = new Map();

  const mergedRuntimeOwnedMap = () => {
    const out = new Map();
    for (const perWindow of runtimeSlotsByWindow.values()) {
      for (const [pluginId, widgetIds] of perWindow.entries()) {
        let bucket = out.get(pluginId);
        if (!bucket) {
          bucket = new Set();
          out.set(pluginId, bucket);
        }
        for (const wid of widgetIds) bucket.add(wid);
      }
    }
    return out;
  };

  const syncOwnedWidgetsToRust = (ownedMap) => {
    if (typeof ctx?.rust?.call !== "function") return;
    const serialized = {};
    for (const [pluginId, set] of [...ownedMap.entries()].sort(([a], [b]) => a.localeCompare(b))) {
      if (!set || set.size === 0) continue;
      serialized[pluginId] = [...set].sort();
    }
    const key = JSON.stringify(serialized);
    if (key === lastSyncedOwnedKey) return;
    lastSyncedOwnedKey = key;
    void callRust("syncOwnedWidgets", { ownedWidgets: serialized }).catch(() => undefined);
  };

  const recipientsForOwner = (ownerPlugin) => {
    const targets = new Map();
    for (const entry of loaderEntries()) {
      const info = entryInfo(entry);
      if (!info.pluginId || !info.active) continue;
      if (info.pluginId === ownerPlugin || info.hasLayoutPermission) {
        targets.set(info.pluginId, info.hasSystemRead);
      }
    }
    return targets;
  };

  const observeState = (state, emitEvents = true) => {
    const raw = typeof state?.raw === "string" ? state.raw : null;
    const displays = Array.isArray(state?.displays) ? state.displays : [];
    const entries = loaderEntries();
    const pluginIds = entries
      .map((entry) => entry?.options?.id)
      .filter((id) => typeof id === "string" && id.length > 0);
    const ownedMap = buildOwnedWidgetsMap(entries, sourceSymbol, mergedRuntimeOwnedMap());
    syncOwnedWidgetsToRust(ownedMap);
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
    const provider = getProvider();
    if (provider && events.length > 0) {
      for (const ev of events) {
        for (const [targetPlugin, hasSystemRead] of recipientsForOwner(ev.ownerPlugin)) {
          const payload = formatEventPayloadForCaller(ev.payload, hasSystemRead, maskDisplayId);
          provider.emitOwn(ev.type, payload, targetPlugin);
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

  const registerSyncSlotOwners = () => {
    if (typeof ctx?.clients?.handle !== "function") return;
    ctx.clients.handle("syncSlotOwners", (params, caller) => {
      const win = typeof params?.window === "string" ? params.window : caller?.window;
      if (win !== "desktop" && win !== "island") {
        throw logicError("forbidden", "syncSlotOwners only accepts desktop or island runtime slot snapshots");
      }
      const perWin = new Map();
      const owners = params?.owners;
      if (owners && typeof owners === "object" && !Array.isArray(owners)) {
        for (const [pluginId, rawIds] of Object.entries(owners)) {
          if (typeof pluginId !== "string" || !pluginId || !Array.isArray(rawIds)) continue;
          const clean = new Set(
            rawIds
              .filter((item) => typeof item === "string" && VALID_WIDGET_ID.test(item.trim()))
              .map((item) => item.trim()),
          );
          if (clean.size > 0) perWin.set(pluginId, clean);
        }
      }
      runtimeSlotsByWindow.set(win, perWin);
      syncOwnedWidgetsToRust(buildOwnedWidgetsMap(loaderEntries(), sourceSymbol, mergedRuntimeOwnedMap()));
      return { synced: true };
    });
  };

  return {
    mergedRuntimeOwnedMap,
    observeState,
    readState,
    readBootstrappedState,
    waitForBootstrapStep,
    wakeBootstrapWaiters,
    registerSyncSlotOwners,
  };
}
