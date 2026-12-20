export const NEW_SESSION_MODES = ["off", "on", "deny-device", "rate", "spawn-fail", "pending"];

export function runNewSessionCommand(state, refresh, mode = "on") {
  if (!NEW_SESSION_MODES.includes(mode)) return `没有这种新建会话模式：${mode}（${NEW_SESSION_MODES.join(" | ")}）`;
  state.newSessionMode = mode;
  refresh();
  return `新建会话模式 ${mode}`;
}

const ALLOWED_START_FIELDS = new Set(["dirId", "provider", "text", "permissionMode", "effort", "clientId"]);
const ALLOWED_MODES = new Set(["default", "plan"]);

const FAKE_DIRS = [
  { id: "dir-fuyu", label: "Fuyu", path: "~/projects/Fuyu" },
  { id: "dir-notes", label: "notes", path: "~/projects/notes" },
];

const FAKE_AGENTS = [
  {
    provider: "claudeCode",
    permissionModes: ["default", "plan"],
    effortOptions: ["low", "medium", "high", "max"],
  },
];

const FAKE_LIMITS = {
  minIntervalMs: 30_000,
  perTenMinutes: 3,
  perDay: 20,
  maxRunning: 2,
};

const fail = (code, message) => Object.assign(new Error(message ?? code), { code });

export function fakeNewSessionOptions(state) {
  if (state.scenario === "no-permission" || state.newSessionMode === "off" || state.newSessionMode === "deny-device") {
    return { allowed: false };
  }
  return {
    allowed: true,
    dirs: FAKE_DIRS,
    agents: FAKE_AGENTS,
    limits: FAKE_LIMITS,
  };
}

export function handleFakeNewSession(state, params, context, events, appendMessage) {
  if (!params || typeof params !== "object" || Array.isArray(params)) {
    throw fail("BAD_PARAMS", "params must be an object");
  }
  for (const key of Object.keys(params)) {
    if (!ALLOWED_START_FIELDS.has(key)) {
      throw fail("BAD_PARAMS", `unexpected field ${key}`);
    }
  }
  const dirId = typeof params.dirId === "string" ? params.dirId.trim() : "";
  const provider = typeof params.provider === "string" ? params.provider.trim() : "";
  const text = typeof params.text === "string" ? params.text : "";
  const clientId = typeof params.clientId === "string" ? params.clientId.trim() : "";
  const permissionMode = typeof params.permissionMode === "string" && params.permissionMode.trim() ? params.permissionMode.trim() : "default";
  if (!dirId || !provider || !clientId || !text.trim()) {
    throw fail("BAD_PARAMS", "missing required field");
  }
  if (Buffer.byteLength(text, "utf8") > 32 * 1024) {
    throw fail("BAD_PARAMS", "text exceeds 32 KB");
  }

  const deviceId = context?.deviceId ?? "fake-phone";
  const record = (accepted, extra = {}) => {
    const dir = FAKE_DIRS.find((item) => item.id === dirId);
    state.newSessionLogs.unshift({
      at: Date.now(),
      deviceId,
      pairedName: "Fake iPhone",
      dirId,
      dirLabel: dir?.label ?? dirId,
      dirPath: dir?.path ?? "",
      provider,
      permissionMode,
      accepted,
      pending: Boolean(extra.pending),
      ...(extra.sessionId ? { sessionId: extra.sessionId } : {}),
      ...(extra.errorCode ? { errorCode: extra.errorCode } : {}),
      ...(typeof extra.retryAfterMs === "number" ? { retryAfterMs: extra.retryAfterMs } : {}),
      textBytes: Buffer.byteLength(text, "utf8"),
      textSha256Prefix: "0123456789abcdef",
      clientId,
    });
    if (state.newSessionLogs.length > 50) state.newSessionLogs.length = 50;
  };

  if (state.scenario === "no-permission" || state.newSessionMode === "off") {
    record(false, { errorCode: "NEW_SESSION_NOT_ALLOWED" });
    return { accepted: false, errorCode: "NEW_SESSION_NOT_ALLOWED", message: "turned off" };
  }
  if (state.newSessionMode === "deny-device") {
    record(false, { errorCode: "DEVICE_NOT_ALLOWED" });
    return { accepted: false, errorCode: "DEVICE_NOT_ALLOWED", message: "device not allowed" };
  }
  const existing = state.newSessionClientIds.get(`${deviceId}:${clientId}`);
  if (existing) return existing;

  const dir = FAKE_DIRS.find((item) => item.id === dirId);
  if (!dir) {
    record(false, { errorCode: "DIR_NOT_ALLOWED" });
    return { accepted: false, errorCode: "DIR_NOT_ALLOWED", message: "dir not allowed" };
  }
  if (provider !== "claudeCode") {
    record(false, { errorCode: "AGENT_NOT_ALLOWED" });
    return { accepted: false, errorCode: "AGENT_NOT_ALLOWED", message: "agent not allowed" };
  }
  if (!ALLOWED_MODES.has(permissionMode)) {
    record(false, { errorCode: "PERMISSION_MODE_NOT_ALLOWED" });
    return { accepted: false, errorCode: "PERMISSION_MODE_NOT_ALLOWED", message: "permission mode not allowed" };
  }
  if (state.newSessionMode === "rate") {
    record(false, { errorCode: "RATE_LIMITED", retryAfterMs: 25_000 });
    return { accepted: false, errorCode: "RATE_LIMITED", retryAfterMs: 25_000, message: "rate limited" };
  }
  if (state.newSessionMode === "spawn-fail") {
    record(false, { errorCode: "SPAWN_FAILED" });
    return { accepted: false, errorCode: "SPAWN_FAILED", message: "claude exited immediately" };
  }

  const sessionId = `ns-${state.nextNewSession++}`;
  const pending = state.newSessionMode === "pending";
  const answer = pending
    ? { accepted: true, provider, sessionId, pending: true }
    : { accepted: true, provider, sessionId };
  state.newSessionClientIds.set(`${deviceId}:${clientId}`, answer);
  record(true, { sessionId, pending });

  if (!pending) {
    const now = Date.now();
    state.createdSessions.unshift({
      key: `${provider}:${sessionId}`,
      provider,
      sessionId,
      title: text.trim().slice(0, 48),
      cwd: dir.path,
      phase: "running",
      light: "working",
      updatedAt: now,
      turnStartedAt: now,
      remoteHost: null,
      listed: true,
      unseen: false,
      lastReply: "",
    });
    state.transcripts.set(sessionId, [
      { id: `u-${sessionId}-1`, seq: 1, role: "user", blocks: [{ kind: "text", text }], timestamp: now },
    ]);
    events.sessions?.();
    setTimeout(() => {
      const target = state.createdSessions.find((item) => item.sessionId === sessionId);
      if (target) {
        target.phase = "completed";
        target.light = "done";
        target.updatedAt = Date.now();
        target.lastReply = `已在新会话里收到：${text.trim().slice(0, 60)}`;
      }
      events.appended(sessionId, appendMessage(state, sessionId, `已在新会话里收到：${text.trim().slice(0, 80)}\n\n（假电脑新建会话的自动回复）`));
      events.sessions?.();
    }, 2000);
  } else {
    state.transcripts.set(sessionId, []);
  }
  return answer;
}
