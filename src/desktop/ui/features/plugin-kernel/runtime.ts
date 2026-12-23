import * as React from "react";
import * as jsxRuntime from "react/jsx-runtime";
import { createPortal } from "react-dom";
import type { ClientEntry, ClientLoader, ClientWakeResult, DormantSlotEntry, HostConnection as Connection, PluginMessage, ServiceEventMessage } from "@fuyu/plugin-base/client";
import type { ServiceEntry } from "@fuyu/plugin-base/services";
import { installShared } from "@fuyu/plugin-base/client/react";
import * as ui from "@fuyu/plugin-base/client/ui";
import "@fuyu/plugin-base/client/ui.css";
import type { SlotRegistry } from "@fuyu/plugin-base/client/slots";
import { FALLBACK_LOCALE, getLoadedI18n, loadLocale } from "../../i18n";
import { islandNoticesV1 } from "../../lib/island-notices/service";
import { getPluginHostConnection } from "./api";
import { createClientHold } from "./clientHold.ts";
import { createDormantPlaceholderSync } from "./DormantSlotHost";
import { registerClientWaker, subscribeDormantSlots, updateDormantSlots, wakePluginClient } from "./dormantSlots.ts";
import { clientsSettled, islandClientsChanged, trackIslandClients } from "./islandClients.ts";
import { setIslandHostState, updateIslandHostConnection, updateIslandHostPlugins, type HostPluginSummary } from "./islandHostState.ts";
import { answerIslandRequest, attachIslandHost, islandControlFor } from "./islandControl.ts";
import { PLUGIN_BASE } from "./pluginBase.ts";
import { updatePluginNames, type PluginNameInput } from "./pluginNames.ts";
import { openPluginSettings } from "./settingsOpener.ts";
import { setShellOpen, setShellPlugins } from "./shellLink.ts";
import { windowServices } from "./services.ts";
import { selectWindowClients, slotSurfaceOf, subscribeSlotPoints, updateDeclaredSlotPoints, type DeclaredSlotPoint } from "./slotPointsRegistry.ts";
import { allWindowRegistries, windowSlots, type SlotWindow } from "./slots";
import { createWaitingMonitor, type WaitingPluginInput } from "./waitingMonitor.ts";

export type ClientFilter = (clients: readonly ClientEntry[], dormant: readonly DormantSlotEntry[]) => ClientEntry[];

export interface PluginRuntimeOptions {
  filter?: ClientFilter | null;
}

export interface PluginRuntime {
  registry: SlotRegistry;
  loader: ClientLoader;
  connection: Connection;
  wake(plugin: string): Promise<boolean>;
  setFilter(filter: ClientFilter | null): void;
}

const runtimes = new Map<SlotWindow, Promise<PluginRuntime | null>>();

function waitingText() {
  return (getLoadedI18n(loadLocale()) ?? getLoadedI18n(FALLBACK_LOCALE))?.island.pluginWaiting ?? null;
}

async function target(window: SlotWindow) {
  const connection = await getPluginHostConnection();
  if (window === "island") updateIslandHostConnection(connection);
  return connection.port !== null && connection.token !== null ? { port: connection.port, token: connection.token } : null;
}

async function start(window: SlotWindow, options?: PluginRuntimeOptions): Promise<PluginRuntime | null> {
  const first = await getPluginHostConnection();
  if (window === "island") updateIslandHostConnection(first);
  if (!first.enabled) return null;
  const { bindDocumentLocale, connectHost, createBridge, createLoader, createLocaleStore, createServiceProxy, DEV_LOG_METHOD, HostCallError } = await import("@fuyu/plugin-base/client");
  ui.installPortal(createPortal);
  installShared({ react: React, jsxRuntime, ui });
  const registry = windowSlots(window);
  const surface = window === "island" ? (new URLSearchParams(globalThis.location.search).get("window") ?? undefined) : undefined;
  const isIsland = window === "island" && surface === undefined;
  const localeStore = createLocaleStore(loadLocale());
  bindDocumentLocale(localeStore);
  let connection: Connection | null = null;
  const bridge = createBridge((method, params) => connection?.call(method, params) ?? Promise.reject(new Error("the plugin host is not connected")));
  const callHost = (method: string, params?: unknown) => connection?.call(method, params) ?? Promise.reject(new HostCallError("not-ready", "the plugin host is not connected"));
  const reportSetup = (plugin: string, state: { needed: boolean; hint?: unknown }) => callHost("settings.setup", { plugin, ...state });
  const wake = async (plugin: string): Promise<boolean> => {
    try {
      const result = (await callHost("client.wake", { plugin, window })) as ClientWakeResult | null;
      return Boolean(result?.active);
    } catch {
      return false;
    }
  };
  registerClientWaker(window, wake);
  const connectPlugin = (entry: ClientEntry) => {
    if (!entry.token) return null;
    const token = entry.token;
    let pluginConnection: Connection | null = null;
    const pluginBridge = createBridge((method, params) => pluginConnection?.call(method, params) ?? Promise.reject(new HostCallError("peer-gone", "the plugin host is not connected")));
    const pluginServices = createServiceProxy((method, params, options) => pluginConnection?.call(method, params, options) ?? Promise.reject(new HostCallError("peer-gone", "the plugin host is not connected")));
    pluginConnection = connectHost<{ services?: ServiceEntry[]; locale?: string }>({
      resolve: async () => {
        const info = await getPluginHostConnection();
        return info.port !== null ? { port: info.port, token } : null;
      },
      window,
      onSnapshot: (snapshot, { fresh }) => {
        if (typeof snapshot.locale === "string") localeStore.set(snapshot.locale);
        pluginServices.update(snapshot.services ?? []);
        if (fresh) void pluginServices.resubscribe();
      },
      onEvent: (name, data) => {
        if (name === "plugin") pluginBridge.deliver(data as PluginMessage);
        if (name === "service") pluginServices.deliver(data as ServiceEventMessage);
        if (name === "services") pluginServices.update(data as ServiceEntry[]);
        if (name === "locale") {
          const next = (data as { locale?: unknown } | null)?.locale;
          if (typeof next === "string") localeStore.set(next);
        }
      },
    });
    return {
      bridge: pluginBridge,
      services: pluginServices,
      ready: pluginConnection.ready(),
      close: () => pluginConnection?.close(),
    };
  };
  let clients: ClientEntry[] = [];
  let dormant: DormantSlotEntry[] = [];
  let slotPoints: Record<string, Partial<DeclaredSlotPoint>> = {};
  let clientFilter: ClientFilter | null = options?.filter ?? null;
  const dormantPlaceholders = window === "island"
    ? createDormantPlaceholderSync(registry, (plugin) => wakePluginClient(plugin, window), { surfaces: ["island", "side-dock"], targetWindow: "island" })
    : window === "plugin-window"
      ? createDormantPlaceholderSync(registry, (plugin) => wakePluginClient(plugin, window), { surfaces: ["plugin-window"], targetWindow: "plugin-window" })
      : null;
  if (dormantPlaceholders) {
    subscribeDormantSlots(() => dormantPlaceholders.resync());
    subscribeSlotPoints(() => dormantPlaceholders.resync());
  }
  const loader = createLoader({
    registry,
    base: PLUGIN_BASE,
    bridge,
    connectPlugin,
    openSettings: openPluginSettings,
    reportSetup,
    island: islandControlFor(window, callHost),
    locale: localeStore,
    onStatus: (status) => {
      dormantPlaceholders?.sync(dormant, clients, status);
      if (isIsland) islandClientsChanged();
    },
    sendDevLog: (plugin, records) => callHost(DEV_LOG_METHOD, { plugin, records }),
  });
  if (window === "island") attachIslandHost(callHost);
  if (isIsland) trackIslandClients((plugin) => clientsSettled(plugin, clients, loader.status()));
  const services = createServiceProxy((method, params, options) => connection?.call(method, params, options) ?? Promise.reject(new HostCallError("peer-gone", "the plugin host is not connected")));
  windowServices.attach(services);
  const waitingMonitor = window === "island"
    ? createWaitingMonitor({
        onOverdue: ({ id, waitingFor }) => {
          const text = waitingText();
          if (!text) return;
          void windowServices
            .get(islandNoticesV1)
            .notify({
              pluginId: id,
              pluginName: null,
              title: text.title(id),
              body: text.body(waitingFor.join(", ")),
              durationMs: 6000,
              actions: [],
            })
            .catch(() => undefined);
        },
      })
    : null;
  const hold = createClientHold<Partial<DeclaredSlotPoint>>({ onExpire: () => sync(), waitWhileLoading: window === "plugin-window" });
  const settle = () => {
    const current = hold.with(clients, dormant);
    updateDeclaredSlotPoints(hold.slotPoints(slotPoints), allWindowRegistries());
    return current;
  };
  const sync = () => {
    const current = settle();
    const selected = clientFilter ? clientFilter(current, dormant) : selectWindowClients(current, window, registry);
    void loader.sync(selected);
    dormantPlaceholders?.sync(dormant, clients, loader.status());
    if (isIsland) islandClientsChanged();
  };
  let lastReportedSlotOwners = "";
  const desktopWidgetSlotNames = () => [...new Set([...registry.names("desktop"), "island.widget/v1"])];
  const syncDesktopWidgetSlotOwners = () => {
    if (window !== "desktop" && window !== "island") return;
    if (!connection || connection.state !== "open") return;
    const owners: Record<string, string[]> = {};
    for (const slotName of desktopWidgetSlotNames()) {
      const entries = registry.items(slotName) as readonly { id?: unknown; owner?: unknown; external?: unknown }[];
      for (const item of entries) {
        if (item.external !== true || typeof item.owner !== "string" || typeof item.id !== "string") continue;
        const list = owners[item.owner] ?? (owners[item.owner] = []);
        if (!list.includes(item.id)) list.push(item.id);
      }
    }
    for (const list of Object.values(owners)) list.sort();
    const serialized = JSON.stringify(owners);
    if (serialized === lastReportedSlotOwners) return;
    lastReportedSlotOwners = serialized;
    void callHost("plugin.call", {
      plugin: "desktop-widgets",
      method: "syncSlotOwners",
      params: { window, owners },
    }).catch(() => undefined);
  };
  if (window === "desktop" || window === "island") {
    registry.subscribe((changedSlot) => {
      if (slotSurfaceOf(changedSlot, registry) === "desktop" || changedSlot === "island.widget/v1") {
        syncDesktopWidgetSlotOwners();
      }
    });
  }
  const setFilter = (next: ClientFilter | null) => {
    clientFilter = next;
    sync();
  };
  connection = connectHost<{ clients?: ClientEntry[]; dormantSlots?: DormantSlotEntry[]; slotPoints?: Record<string, Partial<DeclaredSlotPoint>>; services?: ServiceEntry[]; plugins?: (WaitingPluginInput & HostPluginSummary)[]; locale?: string }>({
    resolve: () => target(window),
    window,
    surface,
    onState: (nextState, detail) => {
      if (window === "plugin-window") setShellOpen(nextState === "open");
      if (window !== "island") return;
      if (nextState === "open") {
        setIslandHostState({ phase: "connected", error: null });
      } else if (nextState === "failed") {
        setIslandHostState({ phase: "error", error: detail ?? null });
      }
    },
    onSnapshot: (snapshot, { fresh }) => {
      if (typeof snapshot.locale === "string") localeStore.set(snapshot.locale);
      if (fresh) hold.reconnected(clients, slotPoints);
      if (snapshot.plugins) hold.plugins(snapshot.plugins, window !== "desktop" && window !== "plugin-window");
      clients = snapshot.clients ?? [];
      dormant = snapshot.dormantSlots ?? [];
      slotPoints = snapshot.slotPoints ?? {};
      settle();
      updateDormantSlots(dormant);
      services.update(snapshot.services ?? []);
      if (snapshot.plugins) {
        waitingMonitor?.update(snapshot.plugins);
        updatePluginNames(snapshot.plugins);
        if (window === "island") updateIslandHostPlugins(snapshot.plugins);
        if (window === "plugin-window") setShellPlugins(snapshot.plugins);
      }
      if (fresh) {
        lastReportedSlotOwners = "";
        void services.resubscribe();
      }
      sync();
      syncDesktopWidgetSlotOwners();
    },
    onEvent: (name, data) => {
      if (name === "plugin") bridge.deliver(data as PluginMessage);
      if (name === "service") services.deliver(data as ServiceEventMessage);
      if (name === "services") services.update(data as ServiceEntry[]);
      if (name === "locale") {
        const next = (data as { locale?: unknown } | null)?.locale;
        if (typeof next === "string") localeStore.set(next);
      }
      if (name === "island.request" && isIsland) void answerIslandRequest(data, callHost).catch((error: unknown) => console.error("Failed to answer an island request from the plugin host", error));
      if (name === "plugins" && Array.isArray(data)) {
        if (hold.plugins(data as HostPluginSummary[], true)) sync();
        waitingMonitor?.update(data as WaitingPluginInput[]);
        updatePluginNames(data as PluginNameInput[]);
        if (window === "island") updateIslandHostPlugins(data as HostPluginSummary[]);
      }
      if (name === "slotPoints" && data && typeof data === "object" && !Array.isArray(data)) {
        slotPoints = data as Record<string, Partial<DeclaredSlotPoint>>;
        sync();
        return;
      }
      if (name === "dormantSlots" && Array.isArray(data)) {
        dormant = data as DormantSlotEntry[];
        updateDormantSlots(dormant);
        sync();
        return;
      }
      if (name !== "clients") return;
      clients = data as ClientEntry[];
      sync();
    },
  });
  return { registry, loader, connection, wake, setFilter };
}

export function pluginRuntime(window: SlotWindow, options?: PluginRuntimeOptions): Promise<PluginRuntime | null> {
  let runtime = runtimes.get(window);
  if (!runtime) {
    runtime = start(window, options).catch(() => null);
    runtimes.set(window, runtime);
  } else if (options?.filter !== undefined) {
    void runtime.then((resolved) => resolved?.setFilter(options.filter ?? null));
  }
  return runtime;
}

export function desktopPluginRuntime(filter: ClientFilter = () => []): Promise<PluginRuntime | null> {
  return pluginRuntime("desktop", { filter });
}
