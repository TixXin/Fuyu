import { useCallback, useEffect, useState } from "react";
import { getMcpSetup, installMcpClient, uninstallMcpClient, type McpClient, type McpSetup } from "./api";

export function useMcpSetup(enabled: boolean) {
  const [setup, setSetup] = useState<McpSetup | null>(null);
  const [busy, setBusy] = useState<McpClient | null>(null);
  const [error, setError] = useState<unknown>(null);

  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    getMcpSetup().then(
      (next) => {
        if (alive) setSetup(next);
      },
      (reason: unknown) => {
        if (alive) setError(reason);
      },
    );
    return () => {
      alive = false;
    };
  }, [enabled]);

  const run = useCallback((client: McpClient, install: boolean) => {
    setBusy(client);
    setError(null);
    (install ? installMcpClient(client) : uninstallMcpClient(client))
      .then(setSetup, (reason: unknown) => setError(reason))
      .finally(() => setBusy(null));
  }, []);

  return { setup, busy, error, run };
}
