import type { AgentSessionSummary } from "../api";
import { sessionLight } from "../sessionLight.ts";
import type { TrayAgents } from "../../plugin-kernel/trayRegistry.ts";

export function trayAgents(sessions: readonly AgentSessionSummary[]): TrayAgents | null {
  let running = 0;
  let waiting = 0;
  for (const session of sessions) {
    if (session.closed || session.parentId) continue;
    const light = sessionLight(session);
    if (light === "working") running += 1;
    else if (light === "needs" || light === "yourTurn") waiting += 1;
  }
  return running + waiting > 0 ? { running, waiting } : null;
}
