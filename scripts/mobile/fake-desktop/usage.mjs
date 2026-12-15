const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export const USAGE_MODES = ["normal", "warn", "exhausted", "empty", "stale"];

export function fakeUsage(mode, now = Date.now()) {
  if (mode === "empty") return { agents: [], readAt: now };
  if (mode === "warn") {
    return {
      readAt: now,
      agents: [
        {
          provider: "claudeCode",
          updatedAt: now - 2 * MINUTE,
          plan: "Max",
          fiveHour: { name: "5-hour", used: 86, resetsAt: now + 2 * HOUR },
          sevenDay: { name: "Weekly", used: 64, resetsAt: now + 3 * DAY },
        },
        {
          provider: "codex",
          updatedAt: now - 3 * MINUTE,
          plan: "Plus",
          fiveHour: { name: "5-hour", used: 28, resetsAt: now + 4 * HOUR },
          sevenDay: { name: "Weekly", used: 41, resetsAt: now + 5 * DAY },
        },
      ],
    };
  }
  if (mode === "exhausted") {
    return {
      readAt: now,
      agents: [
        {
          provider: "claudeCode",
          updatedAt: now - MINUTE,
          plan: "Max",
          fiveHour: { name: "5-hour", used: 100, resetsAt: now + 2 * HOUR },
          sevenDay: { name: "Weekly", used: 78, resetsAt: now + 3 * DAY },
        },
        {
          provider: "codex",
          updatedAt: now - 4 * MINUTE,
          plan: "Plus",
          fiveHour: { name: "5-hour", used: 35, resetsAt: now + 3 * HOUR },
          sevenDay: { name: "Weekly", used: 50, resetsAt: now + 4 * DAY },
        },
      ],
    };
  }
  if (mode === "stale") {
    return {
      readAt: now,
      agents: [
        {
          provider: "claudeCode",
          updatedAt: now - 40 * MINUTE,
          plan: "Max",
          stale: true,
          fiveHour: { name: "5-hour", used: 84, resetsAt: now + 2 * HOUR },
          sevenDay: { name: "Weekly", used: 58, resetsAt: now + 3 * DAY },
        },
      ],
    };
  }
  return {
    readAt: now,
    agents: [
      {
        provider: "claudeCode",
        updatedAt: now - 2 * MINUTE,
        plan: "Max",
        fiveHour: { name: "5-hour", used: 45, resetsAt: now + 3 * HOUR },
        sevenDay: { name: "Weekly", used: 32, resetsAt: now + 4 * DAY },
      },
      {
        provider: "codex",
        updatedAt: now - 3 * MINUTE,
        plan: "Plus",
        fiveHour: { name: "5-hour", used: 20, resetsAt: now + 4 * HOUR },
        sevenDay: { name: "Weekly", used: 15, resetsAt: now + 5 * DAY },
      },
    ],
  };
}

export function quotaAlertForMode(mode, now = Date.now()) {
  if (mode === "warn") {
    return { provider: "claudeCode", level: "low", window: "fiveHour", used: 86, resetsAt: now + 2 * HOUR, at: now };
  }
  if (mode === "exhausted") {
    return { provider: "claudeCode", level: "exhausted", window: "fiveHour", used: 100, resetsAt: now + 2 * HOUR, at: now };
  }
  return null;
}

export function exhaustedQuotaSession(now = Date.now()) {
  return {
    key: "claudeCode:s-quota",
    provider: "claudeCode",
    sessionId: "s-quota",
    title: "整理第二阶段发布说明",
    cwd: "/Users/demo/fuyu",
    phase: "failed",
    light: "failed",
    updatedAt: now - MINUTE,
    remoteHost: null,
    listed: true,
    unseen: false,
    lastReply: "5-hour usage limit reached",
  };
}

export function exhaustedQuotaTranscript(now = Date.now()) {
  return [
    { id: "quota-1", seq: 1, role: "user", blocks: [{ kind: "text", text: "帮我整理第二阶段的发布说明" }], timestamp: now - 3 * MINUTE },
    { id: "quota-2", seq: 2, role: "assistant", blocks: [{ kind: "text", text: "好，我先汇总各个任务的改动要点。" }], model: "claude-sonnet-5-5", timestamp: now - 2 * MINUTE },
    { id: "quota-3", seq: 3, role: "assistant", blocks: [{ kind: "error", message: "5-hour usage limit reached" }], model: "claude-sonnet-5-5", timestamp: now - MINUTE },
  ];
}
