import { useCallback, useEffect, useSyncExternalStore } from "react";
import { isBuiltinEnabled } from "./builtinSwitches";
import {
  layoutAvailabilitySnapshot,
  probeLayoutAvailability,
  subscribeLayoutAvailability,
} from "./layoutPreviewRegistry";
import { useBuiltinPlugins } from "./useBuiltinPlugins";

export function useLayoutAvailability(): string {
  const plugins = useBuiltinPlugins();
  const enabled = useCallback((owner: string) => isBuiltinEnabled(plugins, owner), [plugins]);
  useEffect(() => {
    if (!plugins) return;
    probeLayoutAvailability(enabled);
  }, [enabled, plugins]);
  const subscribe = useCallback(
    (listener: () => void) => (plugins ? subscribeLayoutAvailability(listener, enabled) : () => undefined),
    [enabled, plugins],
  );
  const snapshot = useCallback(() => layoutAvailabilitySnapshot(enabled), [enabled]);
  return useSyncExternalStore(subscribe, snapshot);
}
