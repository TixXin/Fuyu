import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { listenIslandEntry } from "../../../lib/island-entry/api.ts";
import { readIslandAlerts, type IslandAlert } from "../islandAlerts.ts";

export const AGENT_ALERTS_EVENT = "agent-alerts";

export function listenAgentAlerts(onAlerts: (alerts: IslandAlert[]) => void) {
  return listenIslandEntry(AGENT_ALERTS_EVENT, (payload) => onAlerts(readIslandAlerts(payload)));
}

const AGENT_SEEN_TURNS_EVENT = "agent-seen-turns-changed";

export type AgentSeenTurns = { since: number; seen: Record<string, number> };

export function adoptAgentSeenTurns(seen: Record<string, number>) {
  return invoke<AgentSeenTurns | null>("adopt_agent_seen_turns", { seen });
}

export function markAgentSessionSeen(key: string, turn: number) {
  return invoke<void>("mark_agent_session_seen", { key, turn });
}

export function listenAgentSeenTurns(onChange: (turns: AgentSeenTurns) => void) {
  return listen<AgentSeenTurns>(AGENT_SEEN_TURNS_EVENT, ({ payload }) => onChange(payload));
}

export function reportAgentHiddenSessions(hidden: Record<string, number>) {
  return invoke<void>("report_agent_hidden_sessions", { hidden });
}
