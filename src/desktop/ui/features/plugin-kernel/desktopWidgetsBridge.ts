import { useSyncExternalStore } from "react";
import { isBuiltinEnabled } from "./builtinSwitches.ts";
import { useBuiltinPlugins } from "./useBuiltinPlugins.ts";

export type DesktopWidgetsPinSnapshot = {
  readonly enabled: boolean;
  readonly widgetIds: readonly string[];
};

export type DesktopWidgetsBridge = {
  readonly owner: string;
  readonly subscribe: (listener: () => void) => () => void;
  readonly snapshot: () => DesktopWidgetsPinSnapshot;
  readonly pinWidget: (widgetId: string, pluginId?: string) => void;
};

const EMPTY: DesktopWidgetsPinSnapshot = { enabled: false, widgetIds: [] };
const noopSubscribe = () => () => undefined;
const emptySnapshot = () => EMPTY;

let registered: DesktopWidgetsBridge | null = null;
const registryListeners = new Set<() => void>();

export function registerDesktopWidgetsBridge(bridge: DesktopWidgetsBridge): () => void {
  registered = bridge;
  for (const listener of registryListeners) listener();
  return () => {
    if (registered === bridge) {
      registered = null;
      for (const listener of registryListeners) listener();
    }
  };
}

function subscribeRegistry(listener: () => void) {
  registryListeners.add(listener);
  return () => {
    registryListeners.delete(listener);
  };
}

export function useDesktopWidgetsBridge(): {
  available: boolean;
  enabled: boolean;
  widgetIds: readonly string[];
  pinWidget: (widgetId: string, pluginId?: string) => void;
} {
  const bridge = useSyncExternalStore(subscribeRegistry, () => registered);
  const plugins = useBuiltinPlugins();
  const active = bridge !== null && isBuiltinEnabled(plugins, bridge.owner);
  const snap = useSyncExternalStore(
    active && bridge ? bridge.subscribe : noopSubscribe,
    active && bridge ? bridge.snapshot : emptySnapshot,
  );
  return {
    available: active,
    enabled: active && snap.enabled,
    widgetIds: active ? snap.widgetIds : EMPTY.widgetIds,
    pinWidget: (widgetId: string, pluginId?: string) => {
      if (active && bridge) bridge.pinWidget(widgetId, pluginId);
    },
  };
}
