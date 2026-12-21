import { sessionsOf } from "./handlers.mjs";

export const LIVE_MODES = ["start", "update", "waiting", "question", "done", "error", "clear", "state"];

export function createFakeLiveState() {
  return {
    activityKinds: new Map([["s-run", "reading"]]),
    tokens: new Map(),
    overrideLight: new Map(),
  };
}

export function applyFakeLiveToSession(state, session) {
  const live = state.live;
  if (!live) return session;
  const override = live.overrideLight.get(session.sessionId);
  const light = override ?? session.light;
  const activityKind = light === "working" ? (live.activityKinds.get(session.sessionId) ?? "working") : undefined;
  return {
    ...session,
    light,
    ...(activityKind ? { activityKind } : {}),
  };
}

export function handleFakeLiveToken(state, deviceId, params) {
  if (!state.live) state.live = createFakeLiveState();
  const id = deviceId || "fake-phone";
  const activityId = typeof params?.activityId === "string" ? params.activityId : "act-1";
  const token = typeof params?.token === "string" ? params.token.trim() : "";
  if (!token) {
    state.live.tokens.delete(id);
    console.log(`[live] cleared token for ${id}`);
    return { registered: false };
  }
  const expiresAt = Date.now() + 30 * 24 * 60 * 60 * 1000;
  state.live.tokens.set(id, { activityId, tokenPrefix: token.slice(0, 10), environment: params?.environment ?? "sandbox", frequentPushes: params?.frequentPushes });
  console.log(`[live] registered token for ${id} activity=${activityId}`);
  return { registered: true, activityId, expiresAt };
}

export function runLiveCommand(state, events, addApproval, mode = "state", category = "running", listSessions = sessionsOf) {
  if (!state.live) state.live = createFakeLiveState();
  if (!LIVE_MODES.includes(mode)) return `没有这种 live 命令：${mode}（${LIVE_MODES.join(" | ")}）`;
  if (mode === "state") {
    const tokens = [...state.live.tokens.entries()].map(([id, info]) => `${id}: ${info.activityId} (${info.tokenPrefix}…)`);
    const kinds = [...state.live.activityKinds.entries()].map(([sid, k]) => `${sid}=${k}`);
    return `live 令牌：${tokens.join("；") || "无"}\n动作类别：${kinds.join("、") || "无"}`;
  }
  if (mode === "clear") {
    state.live.overrideLight.clear();
    state.live.activityKinds.set("s-run", "reading");
    state.approvals = [];
    events.sessions();
    return "已重置实时进度状态";
  }
  if (mode === "start") {
    state.live.overrideLight.set("s-run", "working");
    state.live.activityKinds.set("s-run", "reading");
    events.sessions();
    return "实时进度：开始（s-run reading）";
  }
  if (mode === "update") {
    state.live.overrideLight.set("s-run", "working");
    state.live.activityKinds.set("s-run", category || "running");
    events.sessions();
    return `实时进度：更新（s-run ${category || "running"}）`;
  }
  if (mode === "waiting" || mode === "question") {
    const items = addApproval(state, mode === "question" ? "question" : "command");
    events.sessions();
    return `实时进度：等你（${mode} #${items[0]?.id ?? ""}）`;
  }
  if (mode === "done" || mode === "error") {
    state.approvals = [];
    const sessions = typeof listSessions === "function" ? listSessions(state) : Array.isArray(state.sessions) ? state.sessions : [];
    for (const s of sessions) {
      if (s.light === "working" || s.light === "needs" || s.light === "yourTurn") {
        state.live.overrideLight.set(s.sessionId, mode === "error" ? "failed" : "done");
      }
    }
    events.sessions();
    return `实时进度：结束（${mode}）`;
  }
  return "ok";
}
