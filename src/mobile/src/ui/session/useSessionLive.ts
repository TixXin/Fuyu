import { useEffect, useMemo } from "react";
import { localCache } from "../../core/localCache.ts";
import { markSessionsBusy } from "../../core/sendQueue.ts";
import { useRpc } from "../../core/useRpc.ts";
import type { SessionEntry } from "../home/SessionRow.tsx";
import { resolveSessionLive, type SessionLive } from "./sessionLiveState.ts";

export type { SessionLive } from "./sessionLiveState.ts";

export function useSessionLive(
  desktopId: string | null,
  provider: string,
  sessionId: string,
  fallbackLight: string | undefined,
  online = true,
): SessionLive {
  const list = useRpc<{ sessions?: SessionEntry[] }>("agents.sessions", undefined, ["agents.changed"], online, desktopId);
  useEffect(() => {
    if (online && desktopId && list.data?.sessions) markSessionsBusy(desktopId, list.data.sessions);
  }, [online, desktopId, list.data]);
  return useMemo(() => {
    const liveEntry = list.data?.sessions?.find((item) => item.provider === provider && item.sessionId === sessionId);
    const cachedEntry = localCache.cachedSession(desktopId, provider, sessionId);
    return resolveSessionLive({ online, liveEntry, cachedEntry, fallbackLight });
  }, [online, list.data, desktopId, provider, sessionId, fallbackLight]);
}
