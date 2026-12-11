import { useEffect, useMemo } from "react";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useRpc } from "../../core/useRpc.ts";
import type { SessionEntry } from "../home/SessionList.tsx";

export type SessionLive = { light: string | null; working: boolean; turnStartedAt?: number };

export function useSessionLive(provider: string, sessionId: string, fallbackLight: string | undefined): SessionLive {
  const list = useRpc<{ sessions?: SessionEntry[] }>("agents.sessions", undefined, ["agents.changed"]);
  useEffect(() => {
    if (list.data?.sessions) markSessionsBusy(list.data.sessions);
  }, [list.data]);
  return useMemo(() => {
    const entry = list.data?.sessions?.find((item) => item.provider === provider && item.sessionId === sessionId);
    const light = entry?.light ?? fallbackLight ?? null;
    return { light, working: light === "working", ...(typeof entry?.turnStartedAt === "number" ? { turnStartedAt: entry.turnStartedAt } : {}) };
  }, [list.data, provider, sessionId, fallbackLight]);
}
