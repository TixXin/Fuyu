import { useEffect, useRef, useState } from "react";
import { listenAgentSessionsChanged, listAgentSessions, listenAgentStatusChanged, type AgentSessionSummary } from "./api";
import { sameAgentSessions } from "./sessionList";

const NO_SESSIONS: AgentSessionSummary[] = [];

export function useAgentSessions(enabled: boolean, windowHours?: number) {
  const [sessions, setSessions] = useState<AgentSessionSummary[]>(NO_SESSIONS);
  const isLoading = useRef(false);

  useEffect(() => {
    if (!enabled) {
      setSessions(NO_SESSIONS);
      return;
    }
    let cancelled = false;
    let again = false;
    const refresh = async () => {
      if (isLoading.current) {
        again = true;
        return;
      }
      isLoading.current = true;
      try {
        const next = await listAgentSessions(windowHours);
        if (!cancelled) setSessions((current) => (sameAgentSessions(current, next) ? current : next));
      } catch (error) {
        console.error("Failed to list agent sessions", error);
      } finally {
        isLoading.current = false;
        if (again && !cancelled) {
          again = false;
          void refresh();
        }
      }
    };
    const onChange = () => {
      if (!cancelled) void refresh();
    };
    const unlisten = Promise.all([listenAgentSessionsChanged(onChange), listenAgentStatusChanged(onChange)]).catch(() => undefined);
    void refresh();
    return () => {
      cancelled = true;
      void unlisten.then((stops) => stops?.forEach((stop) => stop()));
    };
  }, [enabled, windowHours]);

  return sessions;
}
