import { useEffect, useState } from "react";
import { connectHost, createServiceProxy, type ConnectionState, type ServiceEventMessage, type SnapshotInfo } from "@fuyu/plugin-base/client";
import type { ServiceEntry } from "@fuyu/plugin-base/services";
import { getPluginHostConnection, getPluginHostMemory, type HostMemory, type HostSafeMode } from "../../features/plugin-kernel/api";
import { windowServices } from "../../features/plugin-kernel/services";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import type { AccessReader } from "./PluginAccessRecord";
import { normalizeAccess } from "./pluginAccess";
import { devToolsOver, type DevPluginTools } from "./pluginDevLog.ts";
import { normalizeDiagnosis, type DiagnosisReader } from "./pluginDiagnosis.ts";
import { publishPluginStatuses } from "./pluginSetupStore";

export type PluginKind = "essential" | "builtin" | "third-party";

export interface PluginUsage {
  cpuMs: number;
  calls: number;
  applyMs: number | null;
  timers: number;
  listeners: number;
  services: number;
  clients: number;
  errors: number;
  heapBytes?: number | null;
  heapDeltaBytes?: number | null;
}

export type RequiredPlugin = { id: string; range: string; found: string | null; off: boolean };
export type EnhancedPlugin = { id: string; range: string; found: string | null; off: boolean; active: boolean };

export interface PluginStatus {
  id: string;
  name: string;
  state: string;
  kind?: PluginKind;
  source?: string;
  displayName?: { "zh-CN"?: string; en?: string };
  undeclared?: { provides?: string[]; client?: string[] };
  unreachableClients?: string[];
  heldClients?: string[];
  waitingFor?: string[];
  provides?: string[];
  replaces?: string[];
  permissions?: string[];
  requires?: Record<string, string>;
  enhances?: EnhancedPlugin[];
  disabledServices?: string[];
  replacedServices?: { service: string; by: string }[];
  error?: string;
  reason?: string;
  blocked?: { by: "errors"; errors: number; windowMs: number } | { by: "safe-mode"; mode: "third-party" | "foundation" | "minimal" } | { by: "requires"; missing: RequiredPlugin[] };
  lastError?: { at: number; text: string };
  devLog?: { unseenErrors: number; lastErrorAt: number | null };
  tier?: "restricted";
  activatedBy?: string;
  usage?: PluginUsage;
  setup?: { hint?: string | { "zh-CN"?: string; en?: string } | null };
}

export interface HostInfo {
  pid: number;
  node: string;
  startedAt: number;
  safe: "third-party" | "foundation" | "minimal" | null;
  dev: boolean;
  rssBytes: number;
  heapUsedBytes: number;
  externalBytes?: number;
  arrayBuffersBytes?: number;
  cpuMs: number;
}

export interface PluginHostSnapshot {
  plugins?: PluginStatus[];
  host?: HostInfo;
  services?: ServiceEntry[];
}

export interface PluginHostHandlers {
  onSnapshot: (snapshot: PluginHostSnapshot, info?: SnapshotInfo) => void;
  onEvent: (name: string, data: unknown) => void;
  onState: (state: ConnectionState) => void;
}

export type PluginHostStateWithBisect = "bisect";

export type PluginHostConnector = (handlers: PluginHostHandlers) => {
  close(): void;
  call?: (method: string, params?: unknown, options?: { timeoutMs?: number }) => Promise<unknown>;
};

export interface PluginHostView {
  connection: ConnectionState;
  plugins: PluginStatus[] | null;
  services?: ServiceEntry[] | null;
  host: HostInfo | null;
  memory: HostMemory | null;
  safeMode: HostSafeMode | null;
  bisect?: (off: readonly string[]) => Promise<{ off: string[]; unknown: string[] }>;
  access?: AccessReader;
  diagnose?: DiagnosisReader;
  devTools?: DevPluginTools;
}

async function target() {
  const connection = await getPluginHostConnection();
  return connection.port !== null && connection.token !== null ? { port: connection.port, token: connection.token } : null;
}

export const connectSettingsToHost: PluginHostConnector = (handlers) =>
  connectHost<PluginHostSnapshot>({ resolve: target, window: "settings", ...handlers });

let hostEnabled: Promise<boolean> | null = null;

export function loadPluginHostEnabled(): Promise<boolean> {
  hostEnabled ??= getPluginHostConnection()
    .then((connection) => connection?.enabled === true)
    .catch(() => false);
  return hostEnabled;
}

function useLoaded(load: () => Promise<boolean>): boolean | null {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => {
    let live = true;
    void load().then((value) => {
      if (live) setOn(value);
    });
    return () => {
      live = false;
    };
  }, [load]);
  return on;
}

export function usePluginHostEnabled(): boolean | null {
  return useLoaded(loadPluginHostEnabled);
}

const START: PluginHostView = { connection: "connecting", plugins: null, host: null, memory: null, safeMode: null };

const MEMORY_EVERY_MS = 5000;

export function usePluginHostStatus(connect: PluginHostConnector = connectSettingsToHost): PluginHostView {
  const [view, setView] = useState<PluginHostView>(START);
  useEffect(() => {
    let callRef: ((method: string, params?: unknown, options?: { timeoutMs?: number }) => Promise<unknown>) | null = null;
    const proxy = createServiceProxy((method, params, options) => callRef!(method, params, options));
    let opened = false;
    const connection = connect({
      onSnapshot: (snapshot, info) => {
        setView((current) => ({ ...current, plugins: snapshot.plugins ?? [], services: snapshot.services ?? [], host: snapshot.host ?? null }));
        publishPluginStatuses(snapshot.plugins ?? []);
        if (snapshot.services) proxy.update(snapshot.services);
        if (info?.fresh && callRef) void proxy.resubscribe();
      },
      onEvent: (name, data) => {
        if (name === "plugins") {
          setView((current) => ({ ...current, plugins: data as PluginStatus[] }));
          publishPluginStatuses(data as PluginStatus[]);
        }
        if (name === "host") setView((current) => ({ ...current, host: data as HostInfo }));
        if (name === "service") proxy.deliver(data as ServiceEventMessage);
        if (name === "services") {
          const list = data as ServiceEntry[];
          setView((current) => ({ ...current, services: list }));
          proxy.update(list);
        }
      },
      onState: (state) => {
        opened ||= state === "open";
        const connection = state === "reconnecting" && !opened ? "connecting" : state;
        setView((current) => (current.connection === connection ? current : { ...current, connection }));
      },
    });
    const attached = typeof connection.call === "function";
    let detach: (() => void) | null = null;
    if (attached) {
      callRef = (method, params, options) => connection.call!(method, params, options);
      detach = windowServices.attach(proxy);
    }
    const runBisect = attached
      ? async (off: readonly string[]) => {
          const res = (await connection.call!("bisect", { off: [...off] })) as { off?: string[]; unknown?: string[] } | null;
          return { off: res?.off ?? [...off], unknown: res?.unknown ?? [] };
        }
      : undefined;
    const readAccess: AccessReader | undefined = attached ? async (plugin) => normalizeAccess(plugin, await connection.call!("access", { plugin })) : undefined;
    const diagnose: DiagnosisReader | undefined = attached ? async (plugin) => normalizeDiagnosis(await connection.call!("diag", { plugin })) : undefined;
    const devTools = attached ? devToolsOver((method, params) => connection.call!(method, params)) : undefined;
    setView((current) => ({ ...current, bisect: runBisect, access: readAccess, diagnose, devTools }));
    return () => {
      detach?.();
      connection.close();
    };
  }, [connect]);
  const pid = view.connection === "open" ? view.host?.pid ?? null : null;
  useEffect(() => {
    if (pid === null) return;
    let live = true;
    const read = () =>
      void getPluginHostMemory()
        .then((memory) => {
          if (live) setView((current) => ({ ...current, memory: memory?.pid === pid ? memory : null }));
        })
        .catch(() => undefined);
    read();
    void getPluginHostConnection()
      .then((connection) => {
        if (live) setView((current) => ({ ...current, safeMode: connection.safeMode ?? null }));
      })
      .catch(() => undefined);
    const stop = visibilityInterval(read, MEMORY_EVERY_MS);
    return () => {
      live = false;
      stop();
    };
  }, [pid]);
  return view;
}
