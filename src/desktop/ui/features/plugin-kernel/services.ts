import { createWindowServices } from "@fuyu/plugin-base/client/window-services";
import type { ServiceProxy } from "@fuyu/plugin-base/client";
import type { ServiceClient, ServiceDefinitionLike } from "@fuyu/plugin-base/services";
import { builtinPlugins, cachedDisabledBuiltinIds, disabledBuiltinIds, subscribeBuiltinPlugins } from "./builtinSwitches.ts";

const raw = createWindowServices();
let syncing = false;
let layers: ServiceProxy[] = [];

function ensureSync() {
  if (syncing || typeof window === "undefined") return;
  syncing = true;
  if (builtinPlugins() === null) {
    const cachedDisabled = cachedDisabledBuiltinIds();
    if (cachedDisabled.length > 0) raw.setDisabledOwners(cachedDisabled);
  }
  subscribeBuiltinPlugins((plugins) => raw.setDisabledOwners(disabledBuiltinIds(plugins)));
}

function settle() {
  raw.attach(layers[layers.length - 1] ?? null);
}

export type LayeredWindowServices = Omit<typeof raw, "attach"> & {
  attach(proxy: ServiceProxy | null): () => void;
  onHost<S extends ServiceDefinitionLike>(service: S): ServiceClient<S> | null;
};

export const windowServices: LayeredWindowServices = {
  ...raw,
  provide(service, impl, options) {
    ensureSync();
    return raw.provide(service, impl, options);
  },
  onHost(service) {
    const proxy = layers[layers.length - 1];
    return proxy?.has(service.name) ? proxy.get(service) : null;
  },
  attach(proxy) {
    ensureSync();
    if (proxy === null) {
      layers = [];
      settle();
      return () => undefined;
    }
    layers = [...layers.filter((item) => item !== proxy), proxy];
    settle();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      if (!layers.includes(proxy)) return;
      layers = layers.filter((item) => item !== proxy);
      settle();
    };
  },
};
