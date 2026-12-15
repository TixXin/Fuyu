import { useEffect, useRef, useState } from "react";
import type { RefreshScheduleSpec } from "../../lib/refresh-scheduler/policy";
import { refreshScheduler } from "../../lib/refresh-scheduler/scheduler";
import { listAgentSessions, listenAgentStatusChanged, type AgentSessionSummary } from "./api";
import { sameAgentSessions } from "./sessionList";

const NO_SESSIONS: AgentSessionSummary[] = [];

export function useAgentSessions(
  enabled: boolean,
  spec: RefreshScheduleSpec,
  windowHours?: number,
  idleIntervalMs = spec.normalMs,
) {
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
      refreshScheduler.markRan(spec.id);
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
    const stop = refreshScheduler.register(spec, tick, { runImmediately: true });
    const unlisten = listenAgentStatusChanged(() => {
      if (!cancelled) void refresh();
    }).catch(() => undefined);
    return () => {
      cancelled = true;
      stop();
      void unlisten.then((stopListening) => stopListening?.());
    };
  }, [enabled, spec, windowHours, idleIntervalMs]);

  return sessions;
}
