import { useEffect, useState, useSyncExternalStore } from "react";
import { shellLink, subscribeShellLink, waitsForPlugin } from "../../features/plugin-kernel/shellLink.ts";

const SHOW_AFTER_MS = 1500;

export function usePluginWait(plugin: string): boolean {
  const waiting = waitsForPlugin(useSyncExternalStore(subscribeShellLink, shellLink, shellLink), plugin);
  const [overdue, setOverdue] = useState(false);
  useEffect(() => {
    if (!waiting) return;
    const timer = setTimeout(() => setOverdue(true), SHOW_AFTER_MS);
    return () => {
      clearTimeout(timer);
      setOverdue(false);
    };
  }, [waiting]);
  return waiting && overdue;
}
