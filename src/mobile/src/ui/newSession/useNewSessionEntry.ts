import { useCallback, useEffect, useState } from "react";
import { connection, type ComputerSnapshot } from "../../core/connection.ts";
import {
  NEW_SESSION_ENABLED,
  parseNewSessionOptions,
  shouldShowNewSessionEntry,
  supportsNewSessionFeature,
  type NewSessionOptions,
} from "./newSessionState.ts";

export function useNewSessionOptions(computer: ComputerSnapshot | null, demo: boolean) {
  const desktopId = computer?.id ?? null;
  const online = computer?.state === "online";
  const epoch = computer?.epoch ?? 0;
  const [options, setOptions] = useState<NewSessionOptions | null>(null);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    if (!NEW_SESSION_ENABLED || demo || !online || !desktopId) {
      setOptions(null);
      setLoading(false);
      return;
    }
    const client = connection.rpcFor(desktopId);
    if (!client) {
      setOptions(null);
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      const about = await client.request<{ features?: string[]; methods?: string[] }>("desktop.about");
      if (!supportsNewSessionFeature(about)) {
        setOptions(null);
        return;
      }
      const raw = await client.request<unknown>("agents.newSessionOptions", {});
      setOptions(parseNewSessionOptions(raw));
    } catch {
      setOptions(null);
    } finally {
      setLoading(false);
    }
  }, [demo, online, desktopId]);

  useEffect(() => {
    let active = true;
    if (!NEW_SESSION_ENABLED || demo || !online || !desktopId) {
      setOptions(null);
      setLoading(false);
      return undefined;
    }
    const client = connection.rpcFor(desktopId);
    if (!client) {
      setOptions(null);
      setLoading(false);
      return undefined;
    }
    void load();
    const off = client.on("agents.changed", () => {
      if (active) void load();
    });
    return () => {
      active = false;
      off();
    };
  }, [demo, online, desktopId, epoch, load]);

  return {
    available: shouldShowNewSessionEntry(options, NEW_SESSION_ENABLED),
    options,
    loading,
    refresh: load,
  };
}
