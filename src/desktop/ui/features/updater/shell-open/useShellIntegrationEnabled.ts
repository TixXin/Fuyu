import { useEffect, useState } from "react";
import { loadShellIntegration, SHELL_INTEGRATION_KEY, saveShellIntegration } from "./storage.ts";

export function useShellIntegrationEnabled(): [boolean, (enabled: boolean) => void] {
  const [enabled, setEnabled] = useState(() => loadShellIntegration().enabled);
  useEffect(() => {
    const follow = (event: StorageEvent) => {
      if (event.key === null || event.key === SHELL_INTEGRATION_KEY) setEnabled(loadShellIntegration().enabled);
    };
    window.addEventListener("storage", follow);
    return () => window.removeEventListener("storage", follow);
  }, []);
  const change = (next: boolean) => {
    saveShellIntegration({ enabled: next });
    setEnabled(next);
  };
  return [enabled, change];
}
