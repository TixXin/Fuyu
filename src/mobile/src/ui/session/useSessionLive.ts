import { useEffect, useMemo } from "react";
import { localCache } from "../../core/localCache.ts";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useRpc } from "../../core/useRpc.ts";
import type { SessionEntry } from "../home/SessionRow.tsx";

export type SessionLive = { title: string | null; light: string | null; working: boolean; turnStartedAt?: number; cwd: string | null; remoteHost: string | null };

export function useSessionLive(desktopId: string | null, provider: string, sessionId: string, fallbackLight: string | undefined): SessionLive {
  const list = useRpc<{ sessions?: SessionEntry[] }>("agents.sessions", undefined, ["agents.changed"], true, desktopId);
  useEffect(() => {
    if (desktopId && list.data?.sessions) markSessionsBusy(desktopId, list.data.sessions);
  }, [desktopId, list.data]);
  return useMemo(() => {
    const entry =
      list.data?.sessions?.find((item) => item.provider === provider && item.sessionId === sessionId) ??
      localCache.cachedSession(desktopId, provider, sessionId);
    const light = entry?.light ?? fallbackLight ?? null;
    return {
      title: entry?.title?.trim() || null,
      light,
      working: light === "working",
      cwd: entry?.cwd ?? null,
      remoteHost: entry?.remoteHost ?? null,
      ...(entry && "turnStartedAt" in entry && typeof entry.turnStartedAt === "number" ? { turnStartedAt: entry.turnStartedAt } : {}),
    };
  }, [list.data, desktopId, provider, sessionId, fallbackLight]);
}
