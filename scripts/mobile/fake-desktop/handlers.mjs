import { editsSession, editsTranscript } from "./edits.mjs";
import { planSessions, planTranscript } from "./plan.mjs";
import { editsBigSession, editsBigTranscript } from "./editsBig.mjs";
import { readFileSync } from "node:fs";
import { baseSessions, baseTodos, localDay, longTranscript, manySessions, richTranscript, shortTranscript } from "./data.mjs";
import { approvalOf, approvalsOf } from "./approvals.mjs";
import { createFakeAttachments } from "./attachments.mjs";
import { toolOutput } from "./live.mjs";
import { replyCaps, replyRefusal } from "./reply.mjs";
import { createFakePush } from "./push.mjs";
import { applyFakeLiveToSession, createFakeLiveState, handleFakeLiveToken } from "./liveActivity.mjs";
import { fakeNewSessionLog, fakeNewSessionOptions, handleFakeNewSession } from "./newSession.mjs";
import { fakeSlashCommands } from "./slashCommands.mjs";
import { createSurfaces } from "./surfaces.mjs";
import { exhaustedQuotaSession, failureReasonSessions, failureReasonTranscript, fakeUsage } from "./usage.mjs";

const BRIDGE_MANIFEST = new URL("../../../plugins/v3/official/mobile-bridge/package.json", import.meta.url);

export function readFakeBridgeVersion(manifestPath = BRIDGE_MANIFEST) {
  try {
    const parsed = JSON.parse(readFileSync(manifestPath, "utf8"));
    return typeof parsed?.version === "string" && parsed.version.trim() ? parsed.version.trim() : undefined;
  } catch {
    return undefined;
  }
}

const FAKE_BRIDGE_VERSION = readFakeBridgeVersion();

const OLD_MISSING = ["agents.usage", "agents.newSessionOptions", "agents.newSession", "agents.newSessionLog", "appearance.get", "control.interrupt", "control.slashCommands", "control.uploadStart", "control.uploadChunk", "control.uploadDone", "control.uploadCancel", "transcript.toolOutput", "device.unpair", "surfaces.list", "surfaces.call", "surfaces.subscribe", "surfaces.unsubscribe", "surfaces.audit", "surfaces.revoke", "push.register", "push.setPrefs", "push.liveToken", "push.liveOrder", "push.unregister", "push.status", "push.presence"];
const fail = (code, message) => Object.assign(new Error(message ?? code), { code });
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function createState(scenario, name) {
  const state = { name, scenario, slowMs: 0, failing: new Map(), revoked: new Set(), clips: [], clipsInitialized: false, files: [], audit: [], playing: true, volume: 40, muted: false, brightness: 70, awake: false, keepAwakeActive: scenario !== "empty", approvals: [], lastAnswers: null, todos: [], transcripts: new Map(), appended: new Set(), nextApproval: 1, nextTodo: 100, reply: { mode: "cli" }, steer: { on: false, stop: "ok", code: "NOT_RUNNING" }, bumped: new Map(), stopped: new Set(), unlockedReply: null, slashMode: "default", usageMode: "normal", sentLog: [], attachmentsLog: [], push: null, newSessionMode: "off", createdSessions: [], newSessionLogs: [], newSessionClientIds: new Map(), nextNewSession: 1 };
  state.push = createFakePush(state);
  state.live = createFakeLiveState();
  resetScenario(state, scenario);
  return state;
}

export function resetScenario(state, scenario) {
  const now = Date.now();
  state.scenario = scenario;
  state.outputMode = "short";
  state.slowMs = scenario === "slow" ? 4000 : 0;
  state.failing.clear();
  state.history = true;
  state.revoked.clear();
  state.clips = [];
  state.clipsInitialized = false;
  state.transcripts.clear();
  state.bumped.clear();
  state.planProgress?.clear();
  state.createdSessions = [];
  state.newSessionClientIds.clear();
  state.usageMode = scenario === "empty" ? "empty" : "normal";
  state.keepAwakeActive = scenario !== "empty";
  state.todos = scenario === "empty" ? [] : baseTodos(now);
  state.approvals = scenario === "empty" ? [] : [approvalOf("command", state.nextApproval++, now), approvalOf("question", state.nextApproval++, now)];
  if (scenario === "old") state.approvals = state.approvals.map(({ questions: _q, ...item }) => (item.kind === "question" ? { ...item, canDecide: false } : item));
  if (scenario === "no-permission") state.approvals = state.approvals.map((item) => ({ ...item, canDecide: false }));
}

export function addApproval(state, kind) {
  const items = approvalsOf(kind, () => state.nextApproval++, Date.now());
  state.approvals.push(...items);
  return items;
}

export function sessionsOf(state) {
  const now = Date.now();
  if (state.scenario === "empty") return [...state.createdSessions];
  const list = [...state.createdSessions, ...(state.scenario === "many" ? [...baseSessions(now), ...manySessions(now)] : baseSessions(now))];
  if (state.usageMode === "exhausted") list.unshift(exhaustedQuotaSession(now));
  if (state.usageMode === "reasons") list.unshift(...failureReasonSessions(now));
  if (state.scenario === "edits") list.unshift(editsSession(now), editsBigSession(now));
  if (state.scenario === "plan") list.unshift(...planSessions(now));
  if (state.scenario === "long") list.unshift({ ...list[2], key: "claudeCode:s-long", provider: "claudeCode", sessionId: "s-long", title: "两千条消息的长会话", light: "done", updatedAt: now });
  return list.map((item) => {
    const pending = state.approvals.filter((approval) => approval.sessionId === item.sessionId).length;
    const bumpedAt = state.bumped.get(item.sessionId);
    const light = bumpedAt ? "yourTurn" : state.stopped.has(item.sessionId) && item.light === "working" ? "done" : item.light;
    const next = applyFakeLiveToSession(state, { ...item, ...(bumpedAt ? { updatedAt: bumpedAt } : {}), ...(pending ? { pendingApprovals: pending, light: "needs" } : { pendingApprovals: 0, light: light === "needs" ? "working" : light }) });
    if (state.scenario !== "old") return next;
    delete next.pendingApprovals;
    delete next.lastReply;
    delete next.turnStartedAt;
    delete next.failureReason;
    delete next.activityKind;
    return next;
  });
}

function transcriptOf(state, sessionId) {
  const cached = state.transcripts.get(sessionId);
  if (cached) return cached;
  const now = Date.now();
  const reasonTranscript = failureReasonTranscript(sessionId, now);
  let list = reasonTranscript ?? planTranscript(sessionId, now) ?? (sessionId === "s-long" ? longTranscript(now) : sessionId === "s-edits" ? editsTranscript(now) : sessionId === "s-edits-big" ? editsBigTranscript(now) : sessionId === "s-need" || sessionId === "s-run" ? richTranscript(now) : shortTranscript(now));
  if (sessionId.startsWith("m-") && Number(sessionId.slice(2)) % 3 === 0) list = [];
  if (state.scenario === "old") list = list.map((message) => ({ ...message, blocks: message.blocks.map(({ edit, exitCode, durationMs, added, removed, ...block }) => block) }));
  state.transcripts.set(sessionId, list);
  return list;
}

export const lastSeqOf = (state, sessionId) => transcriptOf(state, sessionId).at(-1)?.seq ?? 0;

export function appendMessage(state, sessionId, text, role = "assistant", id) {
  return appendBlocks(state, sessionId, role, [{ kind: "text", text }], id);
}

export function appendBlocks(state, sessionId, role, blocks, id) {
  const list = transcriptOf(state, sessionId);
  const seq = lastSeqOf(state, sessionId) + 1;
  const message = { id: id ?? `a-${sessionId}-${seq}`, seq, role, blocks, timestamp: Date.now() };
  list.push(message);
  return message;
}

function tail(state, { sessionId, limit: asked = 50, cursor, before }) {
  const list = transcriptOf(state, sessionId);
  const limit = Math.min(200, Math.max(1, asked));
  if (before !== undefined) {
    const older = list.filter((message) => message.seq < Number(before));
    const messages = older.slice(-limit);
    return { messages, nextCursor: messages.length ? String(messages.at(-1).seq) : null, hasMore: older.length > messages.length };
  }
  if (cursor === undefined) {
    const messages = list.slice(-limit);
    return { messages, nextCursor: messages.length ? String(messages.at(-1).seq) : null, hasMore: list.length > messages.length };
  }
  const after = list.filter((message) => message.seq > Number(cursor));
  const messages = after.slice(0, limit);
  return { messages, nextCursor: messages.length ? String(messages.at(-1).seq) : cursor, hasMore: after.length > messages.length };
}

export function createHandlers(state, events) {
  const surfaces = createSurfaces(state, events);
  const attachments = createFakeAttachments(state);
  const sent = new Map();
  const denied = () => state.scenario === "no-permission";
  const day = () => localDay();
  const todos = (date) => ({ date: date ?? day(), todos: !date || date === day() ? state.todos : [], activeTodoId: null });

  const handlers = {
    "desktop.about": () => ({
      name: state.name,
      protocol: 1,
      ...(state.scenario === "old" ? {} : { desktopVersion: "0.3.18-fake", ...(FAKE_BRIDGE_VERSION ? { bridgeVersion: FAKE_BRIDGE_VERSION } : {}), keepAwakeActive: state.awake || state.keepAwakeActive }),
      controlAllowed: !denied(),
      keepAwake: state.awake,
      methods: Object.keys(handlers)
        .filter((method) => (state.scenario !== "old" || !OLD_MISSING.includes(method)))
        .sort(),
      features: state.scenario === "old" ? [] : [...(state.history ? ["transcript.before"] : []), "transcript.stream", "control.attachments", "agents.newSession"],
    }),
    "agents.sessions": () => ({ sessions: sessionsOf(state), others: [] }),
    "agents.newSessionOptions": () => fakeNewSessionOptions(state),
    "agents.newSession": (params, context) => handleFakeNewSession(state, params, context, events, appendMessage),
    "agents.newSessionLog": () => fakeNewSessionLog(state),
    "agents.usage": () => fakeUsage(state.usageMode, Date.now()),
    "appearance.get": () => ({ jellyfishStyle: "vector" }),
    "transcript.tail": (params) => tail(state, params),
    "transcript.toolOutput": (params) => toolOutput(state.outputMode, params),
    "transcript.subscribe": () => ({ watching: true }),
    "transcript.unsubscribe": () => ({ watching: false }),
    "control.capabilities": () => ({ ...replyCaps(state.reply, denied(), { oldScenario: state.scenario === "old" }), ...(state.steer.on ? { canSteer: true } : {}) }),
    "control.uploadStart": (params, context) => {
      if (denied()) throw fail("DESKTOP_CONTROL_NOT_GRANTED", "desktop control is not granted");
      const known = sessionsOf(state).some((item) => item.provider === params?.provider && item.sessionId === params?.sessionId);
      if (!known) throw fail("NOT_FOUND", "session not found");
      return attachments.start(params, context);
    },
    "control.uploadChunk": (params, context) => {
      if (denied()) throw fail("DESKTOP_CONTROL_NOT_GRANTED", "desktop control is not granted");
      return attachments.chunk(params, context);
    },
    "control.uploadDone": (params, context) => {
      if (denied()) throw fail("DESKTOP_CONTROL_NOT_GRANTED", "desktop control is not granted");
      return attachments.done(params, context);
    },
    "control.uploadCancel": (params, context) => {
      if (denied()) throw fail("DESKTOP_CONTROL_NOT_GRANTED", "desktop control is not granted");
      return attachments.cancel(params, context);
    },
    "control.sendPrompt": (params, context) => {
      const { provider, sessionId, text = "", clientId, attachments: attRefs } = params;
      if (denied()) return { accepted: false, errorCode: "DENIED", message: "not allowed" };
      const refused = replyRefusal(state.reply, params);
      if (refused) return refused;
      const resolved = Array.isArray(attRefs) && attRefs.length > 0
        ? attachments.resolveForPrompt(context.deviceId, { provider, sessionId }, attRefs)
        : [];
      const fullText = resolved.length
        ? (text.trim() ? `${text.trim()}\n\n${resolved.map((item) => item.path).join("\n")}` : resolved.map((item) => item.path).join("\n"))
        : text;
      const key = clientId ?? `${sessionId}:${fullText}:${Date.now()}`;
      if (!sent.has(key)) {
        sent.set(key, { accepted: true });
        state.sentLog.push({ sessionId, text: fullText, attachments: resolved.map((item) => ({ name: item.name, path: item.path, bytes: item.bytes })), clientId: clientId ?? null, at: Date.now() });
        console.log(`[sendPrompt] #${state.sentLog.length} ${sessionId} (${clientId ?? "no-id"}): ${fullText.slice(0, 80)}`);
        events.appended(sessionId, appendMessage(state, sessionId, fullText, "user"));
        const echoParts = [text.trim(), ...resolved.map((item) => `[附件: ${item.name}]`)].filter(Boolean);
        setTimeout(() => events.appended(sessionId, appendMessage(state, sessionId, `收到：${echoParts.join(" ").slice(0, 80)}\n\n（假电脑的自动回复）`)), 2500);
      }
      return sent.get(key);
    },
    "control.interrupt": ({ sessionId }) => {
      if (state.steer.stop === "fail") return { stopped: false, errorCode: state.steer.code, message: "nothing to stop" };
      state.stopped.add(sessionId);
      setTimeout(() => events.sessions?.(), 1500);
      return { stopped: true, mode: "soft" };
    },
    "control.slashCommands": (params) => fakeSlashCommands(state.slashMode, params),
    "approvals.list": () => ({
      approvals: state.scenario === "old"
        ? state.approvals.map(({ questions: _q, ...item }) => (item.kind === "question" ? { ...item, canDecide: false } : item))
        : state.approvals,
    }),
    "approvals.decide": ({ id, decision, message, sessionAllowId, answers }) => {
      if (denied()) throw fail("DENIED");
      const index = state.approvals.findIndex((item) => item.id === id);
      if (index < 0) throw fail("NOT_FOUND", "already handled");
      const target = state.approvals[index];
      if (decision === "allowSession" && target.sessionAllow?.id !== sessionAllowId) throw fail("SCOPE_MISMATCH");
      if (decision === "answer") {
        if (state.scenario === "old" || target.kind !== "question" || !target.canDecide || !Array.isArray(target.questions)) {
          throw fail("UNSUPPORTED_KIND", "cannot answer");
        }
        if (!answers || typeof answers !== "object" || Array.isArray(answers) || Object.keys(answers).length === 0) {
          throw fail("BAD_PARAMS", "missing answers");
        }
      }
      const [item] = state.approvals.splice(index, 1);
      if (decision === "answer") {
        state.lastAnswers = { id, agent: item.agent, sessionId: item.sessionId, answers };
        console.log(`[approval] answer #${id} ${JSON.stringify(answers)}`);
        const summary = Object.entries(answers).map(([q, a]) => `Q: ${q}\nA: ${a}`).join("\n\n");
        events.appended(item.sessionId, appendMessage(state, item.sessionId, `已收到手机回答：\n${summary}`));
      } else {
        console.log(`[approval] ${decision} #${id} ${item.toolName}${message ? ` (${message})` : ""}`);
      }
      setTimeout(() => events.closed(id), 50);
      return { accepted: true, id, decision };
    },
    "todos.list": ({ date }) => todos(date),
    "todos.add": ({ title, date }) => {
      const todo = { id: `t-${state.nextTodo++}`, title, completed: false, createdAt: Date.now() };
      if (!date || date === day()) state.todos.push(todo);
      events.todos();
      return todo;
    },
    "todos.update": ({ id, title, completed }) => {
      const todo = state.todos.find((item) => item.id === id);
      if (!todo) throw fail("NOT_FOUND");
      Object.assign(todo, title ? { title } : {}, completed === undefined ? {} : { completed });
      events.todos();
      return todo;
    },
    "todos.remove": ({ id }) => {
      state.todos = state.todos.filter((item) => item.id !== id);
      events.todos();
      return { ok: true };
    },
    "device.unpair": (_params, { session, gateway, afterReply }) => {
      session.closing = true;
      afterReply(() => gateway.revokeSelf(session));
      return { unpaired: true };
    },
    "push.register": (params, context) => state.push.register(context?.deviceId, params),
    "push.setPrefs": (params, context) => state.push.setPrefs(context?.deviceId, params),
    "push.liveToken": (params, context) => handleFakeLiveToken(state, context?.deviceId, params),
    "push.liveOrder": () => ({ boot: "fake-desktop-boot", seq: (state.liveOrderSeq = (state.liveOrderSeq ?? 0) + 1) }),
    "push.unregister": (_params, context) => state.push.unregister(context?.deviceId),
    "push.status": (_params, context) => state.push.status(context?.deviceId),
    "push.presence": (params, context) => state.push.presence(context?.deviceId, params),
    "surfaces.list": () => surfaces.list(),
    "surfaces.call": (params) => surfaces.call(params),
    "surfaces.subscribe": () => ({ ok: true }),
    "surfaces.unsubscribe": () => ({ ok: true }),
    "surfaces.audit": () => surfaces.audit(),
    "surfaces.revoke": (params) => surfaces.revoke(params),
  };

  const wrapped = {};
  for (const method of Object.keys(handlers)) {
    wrapped[method] = async (params, context) => {
      console.log(`[rpc] ${method}${method === "surfaces.call" ? ` ${params.plugin} ${params.method}` : ""}`);
      if (state.slowMs) await wait(state.slowMs);
      if (state.scenario === "old" && OLD_MISSING.includes(method)) throw fail("UNKNOWN_METHOD", `unknown method ${method}`);
      const code = state.failing.get(method) ?? (state.scenario === "errors" && method !== "desktop.about" ? "FAILED" : null);
      if (code && !(method === "push.register" && code === "NO_GATEWAY")) throw fail(code, `fake failure of ${method}`);
      return handlers[method](params, context);
    };
  }
  return wrapped;
}
