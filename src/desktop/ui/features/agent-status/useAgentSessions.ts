import { useEffect, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { listAgentSessions, listenAgentStatusChanged, type AgentSessionSummary } from "./api";
import { sameAgentSessions } from "./sessionList";

const NO_SESSIONS: AgentSessionSummary[] = [];

export function useAgentSessions(enabled: boolean, intervalMs: number, windowHours?: number, idleIntervalMs = intervalMs) {
  const [sessions, setSessions] = useState<AgentSessionSummary[]>(NO_SESSIONS);
  const isLoading = useRef(false);

  useEffect(() => {
    if (!enabled) {
      setSessions(NO_SESSIONS);
      return;
    }
    let cancelled = false;
    let lastReadAt = 0;
    let busy = false;
    const refresh = async () => {
      if (isLoading.current) return;
      isLoading.current = true;
      lastReadAt = Date.now();
      try {
        const next = await listAgentSessions(windowHours);
        busy = next.some((session) => session.phase === "running" || session.phase === "waiting");
        if (!cancelled) setSessions((current) => (sameAgentSessions(current, next) ? current : next));
      } catch (error) {
        console.error("Failed to list agent sessions", error);
      } finally {
        isLoading.current = false;
      }
    };
    const tick = () => {
      if (busy || Date.now() - lastReadAt >= idleIntervalMs) void refresh();
    };
    void refresh();
    const stop = visibilityInterval(tick, intervalMs);
    const unlisten = listenAgentStatusChanged(() => {
      if (!cancelled) void refresh();
    }).catch(() => undefined);
    return () => {
      cancelled = true;
      stop();
      void unlisten.then((stopListening) => stopListening?.());
    };
  }, [enabled, intervalMs, windowHours, idleIntervalMs]);

  return sessions;
}
