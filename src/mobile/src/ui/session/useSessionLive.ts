import { useEffect, useMemo } from "react";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useRpc } from "../../core/useRpc.ts";
import type { SessionEntry } from "../home/SessionRow.tsx";

export type SessionLive = { light: string | null; working: boolean; turnStartedAt?: number };

export function useSessionLive(desktopId: string | null, provider: string, sessionId: string, fallbackLight: string | undefined): SessionLive {
  const list = useRpc<{ sessions?: SessionEntry[] }>("agents.sessions", undefined, ["agents.changed"], true, desktopId);
  useEffect(() => {
    if (desktopId && list.data?.sessions) markSessionsBusy(desktopId, list.data.sessions);
  }, [desktopId, list.data]);
  return useMemo(() => {
    const entry = list.data?.sessions?.find((item) => item.provider === provider && item.sessionId === sessionId);
    const light = entry?.light ?? fallbackLight ?? null;
    return { light, working: light === "working", ...(typeof entry?.turnStartedAt === "number" ? { turnStartedAt: entry.turnStartedAt } : {}) };
  }, [list.data, provider, sessionId, fallbackLight]);
}
