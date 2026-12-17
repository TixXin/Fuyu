import { useCallback, useEffect, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { getAgentStatus, listenAgentStatusChanged, type AgentStatusSnapshot } from "./api";
import { DEFAULT_AGENT_STATUS, listAgentStatuses } from "./status";

const FALLBACK_POLL_MS = 60_000;

export function useAgentStatus(enabled = true) {
  const [agentStatus, setAgentStatus] =
    useState<AgentStatusSnapshot>(DEFAULT_AGENT_STATUS);
  const isRefreshingAgentStatus = useRef(false);

  const applyAgentStatus = useCallback((snapshot: AgentStatusSnapshot) => {
    setAgentStatus((currentState) => {
      const current = listAgentStatuses(currentState);
      const next = listAgentStatuses(snapshot);
      const unchanged =
        currentState.statusPath === snapshot.statusPath &&
        current.length === next.length &&
        next.every((entry, index) =>
          current[index].key === entry.key &&
          current[index].label === entry.label &&
          current[index].status.phase === entry.status.phase &&
          current[index].status.taskId === entry.status.taskId &&
          current[index].status.title === entry.status.title,
        );
      return unchanged ? currentState : snapshot;
    });
  }, []);

  const refreshAgentStatus = useCallback(async () => {
    if (isRefreshingAgentStatus.current) {
      return;
    }

    isRefreshingAgentStatus.current = true;
    try {
      applyAgentStatus(await getAgentStatus());
    } catch (error) {
      console.error("Failed to read agent status", error);
      setAgentStatus(DEFAULT_AGENT_STATUS);
    } finally {
      isRefreshingAgentStatus.current = false;
    }
  }, [applyAgentStatus]);

  useEffect(() => {
    if (!enabled) {
      setAgentStatus(DEFAULT_AGENT_STATUS);
      return;
    }

    let disposed = false;
    const unlisten = listenAgentStatusChanged((snapshot) => {
      if (!disposed) applyAgentStatus(snapshot);
    }).catch(() => undefined);
    void refreshAgentStatus();
    const stopPolling = visibilityInterval(() => {
      void refreshAgentStatus();
    }, FALLBACK_POLL_MS);
    return () => {
      disposed = true;
      stopPolling();
      void unlisten.then((stop) => stop?.());
    };
  }, [enabled, applyAgentStatus, refreshAgentStatus]);

  return agentStatus;
}
