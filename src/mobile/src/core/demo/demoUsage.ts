import type { AgentUsageData } from "../agentUsage.ts";

const HOUR = 60 * 60_000;
const DAY = 24 * HOUR;

export function demoAgentUsage(now: number): AgentUsageData {
  return {
    readAt: now,
    agents: [
      {
        provider: "claudeCode",
        updatedAt: now - 2 * 60_000,
        plan: "Max",
        fiveHour: { name: "5-hour", used: 86, resetsAt: now + 2 * HOUR },
        sevenDay: { name: "Weekly", used: 62, resetsAt: now + 3 * DAY },
      },
      {
        provider: "codex",
        updatedAt: now - 3 * 60_000,
        plan: "Plus",
        fiveHour: { name: "5-hour", used: 34, resetsAt: now + 4 * HOUR },
        sevenDay: { name: "Weekly", used: 48, resetsAt: now + 4 * DAY },
      },
    ],
  };
}
