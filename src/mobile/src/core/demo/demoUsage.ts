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
      {
        provider: "antigravity",
        updatedAt: now - 4 * 60_000,
        plan: "AI Pro",
        fiveHour: { name: "", used: 42, resetsAt: now + 3 * HOUR },
        sevenDay: null,
        models: [{ name: "3p5h", used: 81, resetsAt: now + 2 * HOUR }],
      },
      {
        provider: "cursor",
        updatedAt: now - 5 * 60_000,
        plan: "Pro",
        fiveHour: null,
        sevenDay: null,
        models: [{ name: "month", used: 56, resetsAt: now + 12 * DAY }],
      },
      {
        provider: "dsh",
        updatedAt: now - 5 * 60_000,
        fiveHour: null,
        sevenDay: null,
        balance: {
          available: true,
          wallets: [{ currency: "CNY", total: "36.80", toppedUp: "30.00", granted: "6.80" }],
        },
      },
    ],
  };
}
