import { emit } from "@tauri-apps/api/event";
import { detectAlerts, phasesOf, type AgentAlertKinds, type SessionPhases } from "../../../src/desktop/ui/features/agent-status/alerts";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { AGENT_ALERTS_EVENT } from "../../../src/desktop/ui/features/agent-status/attention/api";
import type { IslandAlert } from "../../../src/desktop/ui/features/agent-status/islandAlerts";
import { sessionKey } from "../../../src/desktop/ui/features/agent-status/unseen";

export function mockAgentAlerts(kinds: AgentAlertKinds) {
  let seen: SessionPhases | null = null;
  const tell = (alerts: readonly IslandAlert[]) => emit(AGENT_ALERTS_EVENT, { alerts });

  return {
    kinds,
    tell,
    look(sessions: AgentSessionSummary[]) {
      const alerts = detectAlerts(seen, sessions, kinds);
      seen = phasesOf(sessions, seen);
      return alerts.length > 0 ? tell(alerts.map(({ kind, session }) => ({ kind, key: sessionKey(session), phase: session.phase }))) : Promise.resolve();
    },
  };
}
