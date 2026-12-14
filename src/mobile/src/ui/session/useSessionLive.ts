import { useEffect, useMemo } from "react";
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
    const entry = list.data?.sessions?.find((item) => item.provider === provider && item.sessionId === sessionId);
    const light = entry?.light ?? fallbackLight ?? null;
    return {
      title: entry?.title?.trim() || null,
      light,
      working: light === "working",
      cwd: entry?.cwd ?? null,
      remoteHost: entry?.remoteHost ?? null,
      ...(typeof entry?.turnStartedAt === "number" ? { turnStartedAt: entry.turnStartedAt } : {}),
    };
  }, [list.data, provider, sessionId, fallbackLight]);
}
