import {
  connectHost,
  createServiceProxy,
  HostCallError,
  type HostConnection as ClientHostConnection,
  type ServiceEventMessage,
  type ServiceProxy,
  type SnapshotInfo,
} from "@fuyu/plugin-base/client";
import type { ServiceEntry } from "@fuyu/plugin-base/services";
import { getPluginHostConnection, type HostConnection } from "./api.ts";
import { windowServices, type LayeredWindowServices } from "./services.ts";

export interface HostServicesSnapshot {
  services?: ServiceEntry[];
}

export interface HostServicesConnectorOptions {
  resolve: () => Promise<{ port: number; token: string } | null>;
  window: string;
  onSnapshot: (snapshot: HostServicesSnapshot, info: SnapshotInfo) => void;
  onEvent: (name: string, data: unknown) => void;
  onState?: (state: string, detail?: string) => void;
}

export interface HostServicesProxyDeps {
  getConnection?: () => Promise<Pick<HostConnection, "enabled" | "port" | "token">>;
  connect?: (options: HostServicesConnectorOptions) => Pick<ClientHostConnection, "call" | "close">;
  services?: Pick<LayeredWindowServices, "attach">;
  onState?: (state: string, detail?: string) => void;
}

export function attachWindowHostServices(windowLabel: string, deps: HostServicesProxyDeps = {}): () => void {
  const getConnection = deps.getConnection ?? getPluginHostConnection;
  const connect = deps.connect ?? ((options: HostServicesConnectorOptions) => connectHost<HostServicesSnapshot>(options));
  const targetServices = deps.services ?? windowServices;

  let stopped = false;
  let connection: Pick<ClientHostConnection, "call" | "close"> | null = null;
  let detach: (() => void) | null = null;

  const resolve = async () => {
    const info = await getConnection();
    return info.enabled && info.port !== null && info.token !== null ? { port: info.port, token: info.token } : null;
  };

  void getConnection()
    .then((first) => {
      if (stopped || !first?.enabled) return;
      const proxy: ServiceProxy = createServiceProxy((method, params, options) =>
        connection ? connection.call(method, params, options) : Promise.reject(new HostCallError("peer-gone", "the plugin host is not connected")),
      );
      connection = connect({
        resolve,
        window: windowLabel,
        onSnapshot: (snapshot, { fresh }) => {
          proxy.update(snapshot.services ?? []);
          if (fresh) void proxy.resubscribe();
        },
        onEvent: (name, data) => {
          if (name === "service") proxy.deliver(data as ServiceEventMessage);
          if (name === "services") proxy.update(data as ServiceEntry[]);
        },
        onState: (state, detail) => {
          if (state !== "open") proxy.update([]);
          deps.onState?.(state, detail);
        },
      });
      detach = targetServices.attach(proxy);
    })
    .catch(() => undefined);

  return () => {
    if (stopped) return;
    stopped = true;
    detach?.();
    detach = null;
    connection?.close();
    connection = null;
  };
}
