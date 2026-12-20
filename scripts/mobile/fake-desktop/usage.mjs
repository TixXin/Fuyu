const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

export const USAGE_MODES = ["normal", "warn", "exhausted", "multi", "reasons", "empty", "stale"];

export function fakeUsage(mode, now = Date.now()) {
  if (mode === "empty") return { agents: [], readAt: now };
  if (mode === "multi" || mode === "reasons") {
    return {
      readAt: now,
      prefs: { warnPercent: 80, show: "used" },
      agents: [
        {
          provider: "claudeCode",
          updatedAt: now - 2 * MINUTE,
          plan: "Max",
          fiveHour: { name: "5-hour", used: mode === "reasons" ? 100 : 48, resetsAt: now + 2 * HOUR },
          sevenDay: { name: "Weekly", used: 36, resetsAt: now + 3 * DAY },
        },
        {
          provider: "codex",
          updatedAt: now - 3 * MINUTE,
          plan: "Plus",
          fiveHour: { name: "5-hour", used: 26, resetsAt: now + 4 * HOUR },
          sevenDay: { name: "Weekly", used: 30, resetsAt: now + 5 * DAY },
        },
        {
          provider: "antigravity",
          updatedAt: now - 2 * MINUTE,
          plan: "AI Pro",
          fiveHour: { name: "gemini5h", used: 42, resetsAt: now + 3 * HOUR },
          sevenDay: { name: "gemini7d", used: 68, resetsAt: now + 4 * DAY },
          models: [
            { name: "3p5h", used: 84, resetsAt: now + 2 * HOUR },
            { name: "3p7d", used: 100, resetsAt: now + 4 * DAY },
          ],
        },
        {
          provider: "cursor",
          updatedAt: now - 4 * MINUTE,
          plan: "Pro",
          fiveHour: null,
          sevenDay: null,
          models: [
            { name: "month", used: 62, resetsAt: now + 12 * DAY },
            { name: "cursorAuto", used: 31, resetsAt: null },
            { name: "cursorApi", used: 18, resetsAt: null },
          ],
        },
        {
          provider: "glm",
          updatedAt: now - 3 * MINUTE,
          plan: "GLM Coding Pro",
          fiveHour: { name: "", used: 52, resetsAt: now + 2 * HOUR },
          sevenDay: { name: "", used: 19, resetsAt: now + 4 * DAY },
          models: [{ name: "mcpMonth", used: 14, resetsAt: now + 15 * DAY }],
        },
        {
          provider: "kimiCode",
          updatedAt: now - 4 * MINUTE,
          fiveHour: { name: "", used: 33, resetsAt: now + 3 * HOUR },
          sevenDay: null,
          models: [{ name: "month", used: 41, resetsAt: now + 18 * DAY }],
        },
        {
          provider: "dsh",
          updatedAt: now - 2 * MINUTE,
          fiveHour: null,
          sevenDay: null,
          balance: {
            available: mode !== "reasons",
            wallets: [
              {
                currency: "CNY",
                total: mode === "reasons" ? "0.00" : "28.50",
                toppedUp: mode === "reasons" ? "0.00" : "20.00",
                granted: mode === "reasons" ? "0.00" : "8.50",
              },
            ],
          },
        },
        {
          provider: "workbuddy",
          updatedAt: now - 5 * MINUTE,
          plan: "Pro",
          fiveHour: null,
          sevenDay: null,
          balance: {
            credits: { today: 12.5, sevenDay: 42.75, total: 88.25, totalTokens: 24500, sessions: 4 },
          },
        },
        {
          provider: "openrouter",
          updatedAt: now - 4 * MINUTE,
          fiveHour: null,
          sevenDay: null,
          balance: {
            available: true,
            wallets: [{ currency: "USD", total: "14.20", toppedUp: "14.20", granted: "0.00" }],
          },
        },
      ],
    };
  }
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
    failureReason: "quota",
    updatedAt: now - MINUTE,
    remoteHost: null,
    listed: true,
    unseen: false,
    lastReply: "5-hour usage limit reached",
  };
}

export function failureReasonSessions(now = Date.now()) {
  return [
    exhaustedQuotaSession(now),
    {
      key: "dsh:s-balance",
      provider: "dsh",
      sessionId: "s-balance",
      title: "检查 DeepSeek 余额耗尽提示",
      cwd: "/Users/demo/fuyu",
      phase: "failed",
      light: "failed",
      failureReason: "quota",
      updatedAt: now - 2 * MINUTE,
      remoteHost: null,
      listed: true,
      unseen: false,
      lastReply: "Insufficient balance",
    },
    {
      key: "cursor:s-ratelimit",
      provider: "cursor",
      sessionId: "s-ratelimit",
      title: "验证限流停下提示",
      cwd: "/Users/demo/fuyu",
      phase: "failed",
      light: "failed",
      failureReason: "rateLimit",
      updatedAt: now - 3 * MINUTE,
      remoteHost: null,
      listed: true,
      unseen: false,
      lastReply: "429 Too Many Requests",
    },
    {
      key: "codex:s-network",
      provider: "codex",
      sessionId: "s-network",
      title: "验证网络中断提示",
      cwd: "/Users/demo/fuyu",
      phase: "failed",
      light: "failed",
      failureReason: "network",
      updatedAt: now - 4 * MINUTE,
      remoteHost: null,
      listed: true,
      unseen: false,
      lastReply: "Connection timed out",
    },
    {
      key: "antigravity:s-stopped",
      provider: "antigravity",
      sessionId: "s-stopped",
      title: "验证手动停止提示",
      cwd: "/Users/demo/fuyu",
      phase: "failed",
      light: "failed",
      failureReason: "stopped",
      updatedAt: now - 5 * MINUTE,
      remoteHost: null,
      listed: true,
      unseen: false,
      lastReply: "Interrupted by user",
    },
  ];
}

export function exhaustedQuotaTranscript(now = Date.now()) {
  return [
    { id: "quota-1", seq: 1, role: "user", blocks: [{ kind: "text", text: "帮我整理第二阶段的发布说明" }], timestamp: now - 3 * MINUTE },
    { id: "quota-2", seq: 2, role: "assistant", blocks: [{ kind: "text", text: "好，我先汇总各个任务的改动要点。" }], model: "claude-sonnet-5-5", timestamp: now - 2 * MINUTE },
    { id: "quota-3", seq: 3, role: "assistant", blocks: [{ kind: "error", message: "5-hour usage limit reached" }], model: "claude-sonnet-5-5", timestamp: now - MINUTE },
  ];
}

export function failureReasonTranscript(sessionId, now = Date.now()) {
  if (sessionId === "s-quota") return exhaustedQuotaTranscript(now);
  const errorBySession = {
    "s-balance": "账户余额不足，请充值后重试。",
    "s-ratelimit": "HTTP 429 Too Many Requests",
    "s-network": "Request timed out while contacting API",
    "s-stopped": "[Request interrupted by user]",
  };
  const message = errorBySession[sessionId];
  if (!message) return null;
  return [
    { id: `${sessionId}-1`, seq: 1, role: "user", blocks: [{ kind: "text", text: "继续完成刚才的步骤" }], timestamp: now - 3 * MINUTE },
    { id: `${sessionId}-2`, seq: 2, role: "assistant", blocks: [{ kind: "error", message }], timestamp: now - MINUTE },
  ];
}
