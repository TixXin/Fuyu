import type { AgentSessionEntry, MobileApprovalItem } from "../client.ts";
import { createDemoSurfaces, type DemoSurfacesController } from "./demoSurfaces.ts";
import { demoGitDiff, demoGitStatus } from "./demoGit.ts";
import { demoSlashCommandsFor } from "./demoSlashCommands.ts";
import { createDemoTodos, type DemoTodosController } from "./demoTodos.ts";
import { demoAgentUsage } from "./demoUsage.ts";
import { buildEnFixtures } from "./fixturesEn.ts";
import { buildZhFixtures } from "./fixturesZh.ts";
import { demoClipPng, utf8Bytes } from "./image.ts";
import { demoError, type DemoBlock, type DemoFixtures, type DemoLang, type DemoMessage, type RpcEndpoint } from "./types.ts";

const SUPPORTED_METHODS = [
  "agents.sessions", "agents.usage", "approvals.decide", "approvals.list",
  "control.capabilities", "control.interrupt", "control.sendPrompt", "control.slashCommands",
  "desktop.about", "device.unpair",
  "git.diff", "git.status",
  "surfaces.audit", "surfaces.call", "surfaces.list", "surfaces.revoke", "surfaces.subscribe", "surfaces.unsubscribe",
  "todos.add", "todos.list", "todos.remove", "todos.update",
  "transcript.subscribe", "transcript.tail", "transcript.toolOutput", "transcript.unsubscribe",
];

type ActiveStream = {
  streamId: string;
  provider: string;
  sessionId: string;
  seq: number;
  timers: ReturnType<typeof setTimeout>[];
};

export type DemoClientOptions = {
  lang?: DemoLang;
  now?: () => number;
  streamStepMs?: number;
};

export class DemoClient implements RpcEndpoint {
  private lang: DemoLang;
  private readonly now: () => number;
  private readonly streamStepMs: number;
  private closed = false;
  private fixtures: DemoFixtures;
  private sessions: AgentSessionEntry[];
  private approvals: MobileApprovalItem[];
  private transcripts: Map<string, DemoMessage[]>;
  private sentPrompts = new Map<string, { accepted: true }>();
  private nextStreamId = 1;
  private listeners = new Map<string, Set<(data: unknown) => void>>();
  private closeListeners = new Set<(error: Error) => void>();
  private activeStreams = new Map<string, ActiveStream>();
  private allTimers = new Set<ReturnType<typeof setTimeout>>();
  private surfaces: DemoSurfacesController;
  private todos: DemoTodosController;

  private loadFixtures(lang: DemoLang) {
    const clip = demoClipPng();
    this.fixtures = lang === "zh" ? buildZhFixtures(this.now(), clip) : buildEnFixtures(this.now(), clip);
    this.sessions = this.fixtures.sessions.map((item) => ({ ...item }));
    this.approvals = this.fixtures.approvals.map((item) => ({ ...item }));
    this.transcripts = new Map(Object.entries(this.fixtures.transcripts).map(([id, rows]) => [id, rows.map((row) => ({ ...row }))]));
  }

  constructor(options: DemoClientOptions = {}) {
    this.lang = options.lang ?? "zh";
    this.now = options.now ?? Date.now;
    this.streamStepMs = options.streamStepMs ?? 90;
    this.fixtures = buildZhFixtures(this.now(), demoClipPng());
    this.sessions = [];
    this.approvals = [];
    this.transcripts = new Map();
    this.loadFixtures(this.lang);
    this.surfaces = createDemoSurfaces(this.fixtures, this.now, (event, data) => this.emit(event, data));
    this.todos = createDemoTodos(this.fixtures, this.now, () => this.emit("todos.changed", {}));
  }

  get connected(): boolean {
    return !this.closed;
  }

  get desktopName(): string {
    return this.fixtures.desktopName;
  }

  get phoneName(): string {
    return this.fixtures.phoneName;
  }

  setLang(next: DemoLang): boolean {
    if (this.closed || next === this.lang) return false;
    this.lang = next;
    this.stopAllStreams();
    this.loadFixtures(next);
    this.todos.reset(this.fixtures);
    this.surfaces.updateFixtures(this.fixtures);
    this.emit("agents.changed", {});
    this.emit("approvals.closed", {});
    this.emit("todos.changed", {});
    return true;
  }

  on(event: string, listener: (data: unknown) => void): () => void {
    let bucket = this.listeners.get(event);
    if (!bucket) {
      bucket = new Set();
      this.listeners.set(event, bucket);
    }
    bucket.add(listener);
    return () => {
      bucket?.delete(listener);
    };
  }

  onClose(listener: (error: Error) => void): () => void {
    this.closeListeners.add(listener);
    return () => {
      this.closeListeners.delete(listener);
    };
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.stopAllStreams();
    for (const timer of this.allTimers) clearTimeout(timer);
    this.allTimers.clear();
    const error = demoError("CLOSED", "demo closed");
    for (const listener of this.closeListeners) listener(error);
    this.listeners.clear();
    this.closeListeners.clear();
  }

  async request<T = unknown>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    if (this.closed) throw demoError("CLOSED", "demo closed");
    return this.handle(method, params) as T;
  }

  private handle(method: string, params: Record<string, unknown>): unknown {
    switch (method) {
      case "desktop.about":
        return {
          name: this.fixtures.desktopName,
          protocol: 1,
          controlAllowed: true,
          keepAwake: this.surfaces.keepAwake(),
          keepAwakeActive: this.surfaces.keepAwake() || this.sessions.some((item) => item.light === "working" || item.light === "needs"),
          methods: [...SUPPORTED_METHODS],
          features: ["transcript.before"],
        };
      case "agents.sessions":
        return { sessions: this.sessions.map((item) => ({ ...item })), others: [] };
      case "agents.usage":
        return demoAgentUsage(this.now());
      case "git.status":
        return demoGitStatus(params);
      case "git.diff":
        return demoGitDiff(params);
      case "transcript.tail":
        return this.handleTail(params);
      case "transcript.toolOutput":
        return this.handleToolOutput(params);
      case "transcript.subscribe":
        return { watching: true };
      case "transcript.unsubscribe":
        return { watching: false };
      case "control.capabilities":
        return { canSendPrompt: true, needsUnlock: false, canInterrupt: true, channel: "claude-cli", canSwitchEffort: true, effortOptions: ["low", "medium", "high"], permissionModes: ["default", "acceptEdits", "plan"] };
      case "control.sendPrompt":
        return this.handleSendPrompt(params);
      case "control.interrupt":
        return this.handleInterrupt(params);
      case "control.slashCommands":
        return demoSlashCommandsFor(params);
      case "approvals.list":
        return { approvals: this.approvals.map((item) => ({ ...item })) };
      case "approvals.decide":
        return this.handleDecide(params);
      case "todos.list":
        return this.todos.list(params);
      case "todos.add":
        return this.todos.add(params);
      case "todos.update":
        return this.todos.update(params);
      case "todos.remove":
        return this.todos.remove(params);
      case "device.unpair":
        return { unpaired: true };
      case "surfaces.list":
        return this.surfaces.list();
      case "surfaces.call":
        return this.surfaces.call(params);
      case "surfaces.subscribe":
      case "surfaces.unsubscribe":
        return { ok: true };
      case "surfaces.audit":
        return this.surfaces.audit();
      case "surfaces.revoke":
        return this.surfaces.revoke(params);
      default:
        throw demoError("UNKNOWN_METHOD", `unknown method ${method}`);
    }
  }

  private emit(event: string, data: unknown) {
    if (this.closed) return;
    const bucket = this.listeners.get(event);
    if (!bucket) return;
    for (const listener of [...bucket]) listener(data);
  }

  private schedule(run: () => void, ms: number): ReturnType<typeof setTimeout> {
    const timer = setTimeout(() => {
      this.allTimers.delete(timer);
      if (!this.closed) run();
    }, ms);
    this.allTimers.add(timer);
    return timer;
  }

  private messagesOf(sessionId: string): DemoMessage[] {
    let list = this.transcripts.get(sessionId);
    if (!list) {
      list = [];
      this.transcripts.set(sessionId, list);
    }
    return list;
  }

  private append(provider: string, sessionId: string, role: "user" | "assistant", blocks: DemoBlock[], id?: string): DemoMessage {
    const list = this.messagesOf(sessionId);
    const seq = (list.at(-1)?.seq ?? 0) + 1;
    const message: DemoMessage = {
      id: id ?? `demo-${sessionId}-${seq}`,
      seq,
      role,
      blocks,
      model: role === "assistant" ? (list.findLast((entry) => entry.model)?.model ?? "claude-sonnet") : undefined,
      timestamp: this.now(),
    };
    list.push(message);
    this.emit("transcript.appended", { provider, sessionId, messages: [message] });
    return message;
  }

  private patchSession(sessionId: string, patch: Partial<AgentSessionEntry>) {
    this.sessions = this.sessions.map((item) => (item.sessionId === sessionId ? { ...item, ...patch, updatedAt: this.now() } : item));
    this.emit("agents.changed", {});
  }

  private idlePatch(sessionId: string, lastReply: string): Partial<AgentSessionEntry> {
    const remaining = this.approvals.filter((entry) => entry.sessionId === sessionId);
    if (remaining.length > 0) {
      const light = remaining.every((entry) => entry.kind === "question") ? "yourTurn" : "needs";
      return { light, phase: "waiting", pendingApprovals: remaining.length, turnStartedAt: undefined, lastReply };
    }
    return { light: "done", phase: "idle", pendingApprovals: 0, turnStartedAt: undefined, lastReply };
  }

  private handleTail(params: Record<string, unknown>) {
    const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
    const limit = Math.min(200, Math.max(1, typeof params.limit === "number" ? params.limit : 80));
    const list = this.messagesOf(sessionId);
    if (params.before !== undefined) {
      const before = Number(params.before);
      const older = list.filter((item) => item.seq < before);
      const messages = older.slice(-limit);
      return { messages, nextCursor: messages.length ? String(messages.at(-1)!.seq) : null, hasMore: older.length > messages.length };
    }
    if (params.cursor !== undefined) {
      const cursor = Number(params.cursor);
      const after = list.filter((item) => item.seq > cursor);
      const messages = after.slice(0, limit);
      return { messages, nextCursor: messages.length ? String(messages.at(-1)!.seq) : String(params.cursor), hasMore: after.length > messages.length };
    }
    const initialLimit = list.length > 10 ? Math.min(limit, 8) : limit;
    const messages = list.slice(-initialLimit);
    return { messages, nextCursor: messages.length ? String(messages.at(-1)!.seq) : null, hasMore: list.length > messages.length };
  }

  private handleToolOutput(params: Record<string, unknown>) {
    const callId = typeof params.callId === "string" ? params.callId : "";
    const output = this.fixtures.toolOutputs[callId];
    if (!output) return { ...params, found: false };
    return { ...params, found: true, output, totalBytes: utf8Bytes(output).length, truncated: false };
  }

  private handleSendPrompt(params: Record<string, unknown>) {
    const provider = typeof params.provider === "string" ? params.provider : "claudeCode";
    const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
    const text = typeof params.text === "string" ? params.text : "";
    const clientId = typeof params.clientId === "string" ? params.clientId : `${sessionId}:${this.now()}`;
    if (this.sentPrompts.has(clientId)) return this.sentPrompts.get(clientId);
    const accepted = { accepted: true as const };
    this.sentPrompts.set(clientId, accepted);
    const userMessage = this.append(provider, sessionId, "user", [{ kind: "text", text }]);
    this.patchSession(sessionId, { light: "working", phase: "working", turnStartedAt: this.now() });
    this.startStream(provider, sessionId, userMessage.seq, text);
    return accepted;
  }

  private startStream(provider: string, sessionId: string, baseSeq: number, prompt: string) {
    this.cancelStream(sessionId, false);
    const streamId = `demo-st-${this.nextStreamId++}`;
    const messageId = `demo-msg-${streamId}`;
    const chunks = this.fixtures.replyChunks(prompt);
    const active: ActiveStream = { streamId, provider, sessionId, seq: 0, timers: [] };
    this.activeStreams.set(sessionId, active);
    let full = "";
    chunks.forEach((chunk, index) => {
      const timer = this.schedule(() => {
        if (this.activeStreams.get(sessionId) !== active) return;
        full += chunk;
        active.seq += 1;
        this.emit("transcript.stream", { provider, sessionId, streamId, messageId, baseSeq, role: "assistant", phase: "delta", seq: active.seq, mode: "append", text: chunk, updatedAt: this.now() });
      }, (index + 1) * this.streamStepMs);
      active.timers.push(timer);
    });
    const finishTimer = this.schedule(() => {
      if (this.activeStreams.get(sessionId) !== active) return;
      active.seq += 1;
      this.emit("transcript.stream", { provider, sessionId, streamId, messageId, baseSeq, role: "assistant", phase: "done", seq: active.seq, updatedAt: this.now() });
      const commitTimer = this.schedule(() => {
        if (this.activeStreams.get(sessionId) !== active) return;
        this.activeStreams.delete(sessionId);
        this.append(provider, sessionId, "assistant", [{ kind: "text", text: full }], messageId);
        this.patchSession(sessionId, this.idlePatch(sessionId, full.split("\n")[0]));
      }, this.streamStepMs);
      active.timers.push(commitTimer);
    }, (chunks.length + 1) * this.streamStepMs);
    active.timers.push(finishTimer);
  }

  private cancelStream(sessionId: string, notify: boolean): boolean {
    const active = this.activeStreams.get(sessionId);
    if (!active) return false;
    this.activeStreams.delete(sessionId);
    for (const timer of active.timers) {
      clearTimeout(timer);
      this.allTimers.delete(timer);
    }
    if (notify) {
      this.emit("transcript.stream", { provider: active.provider, sessionId: active.sessionId, streamId: active.streamId, phase: "abort", seq: active.seq + 1, updatedAt: this.now() });
    }
    return true;
  }

  private stopAllStreams() {
    for (const sessionId of [...this.activeStreams.keys()]) this.cancelStream(sessionId, false);
  }

  private handleInterrupt(params: Record<string, unknown>) {
    const provider = typeof params.provider === "string" ? params.provider : "cursor";
    const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
    const hadStream = this.cancelStream(sessionId, true);
    const session = this.sessions.find((item) => item.sessionId === sessionId);
    if (session?.light === "working" || hadStream) {
      this.append(provider, sessionId, "assistant", [{ kind: "approval", text: this.fixtures.stopNote }]);
      this.patchSession(sessionId, this.idlePatch(sessionId, this.fixtures.stopNote));
    }
    return { stopped: true, mode: "soft" };
  }

  private handleDecide(params: Record<string, unknown>) {
    const id = typeof params.id === "number" ? params.id : -1;
    const decision = typeof params.decision === "string" ? params.decision : "deny";
    const message = typeof params.message === "string" ? params.message : undefined;
    const index = this.approvals.findIndex((item) => item.id === id);
    if (index < 0) throw demoError("NOT_FOUND", "already handled");
    const item = this.approvals[index];
    if (!item.canDecide) throw demoError("DENIED", "cannot decide");
    if (decision === "allowSession") {
      const wanted = typeof params.sessionAllowId === "string" ? params.sessionAllowId : "";
      if (!item.sessionAllow || item.sessionAllow.id !== wanted) throw demoError("SCOPE_MISMATCH", "scope changed");
    }
    if (decision === "answer") {
      const answers = params.answers;
      if (item.kind !== "question" || !answers || typeof answers !== "object" || Array.isArray(answers) || Object.keys(answers).length === 0) {
        throw demoError("BAD_PARAMS", "missing answers");
      }
    }
    this.approvals.splice(index, 1);
    const answerSummary = decision === "answer" && params.answers && typeof params.answers === "object" ? Object.values(params.answers as Record<string, string>).join(" / ") : message;
    const note = this.fixtures.approvalNote(decision, item.toolName, answerSummary);
    this.append(item.agent, item.sessionId, "assistant", [{ kind: "approval", text: note }]);
    const remaining = this.approvals.filter((entry) => entry.sessionId === item.sessionId);
    if (remaining.length === 0) {
      this.patchSession(item.sessionId, { pendingApprovals: 0, light: "done", phase: "idle", lastReply: this.fixtures.afterApprovalsReply });
    } else {
      const nextLight = remaining.every((entry) => entry.kind === "question") ? "yourTurn" : "needs";
      this.patchSession(item.sessionId, { pendingApprovals: remaining.length, light: nextLight });
    }
    this.emit("approvals.closed", { id });
    return { ok: true };
  }
}

export function createDemoClient(options?: DemoClientOptions): DemoClient {
  return new DemoClient(options);
}
