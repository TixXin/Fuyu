import type { Context } from "@fuyu/plugin-base";
import { agentsControlV1, agentsTranscriptV1, agentsV1, appearanceV1, approvalsV1, systemContextV1, systemControlV1, todosV1 } from "@fuyu/plugin-services";
import type { DesktopGateway, Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import { readUsageForPhone, type PhoneUsageAnswer } from "./agentUsage.ts";
import { arrivedApprovalForPhone, decideApprovalForPhone, listApprovalsForPhone } from "./approvalScope.ts";
import { assertPermissionModeAllowed, phoneCanAcceptEdits, withoutAcceptEdits } from "./editApproval.ts";
import { forwardKeepAwake, readKeepAwakeStatus } from "./keepAwakeBridge.ts";
import { bool, integer, ParamError, sessionRef, text, type BridgeConfig } from "./model.ts";
import { newSessionHandlers } from "./newSession.ts";
import { withPendingApprovals } from "./sessionCounts.ts";
import { createSendOnce } from "./sendOnce.ts";
import { ATTACHMENT_MAX_PER_PROMPT, composePromptWithAttachments, validateAttachmentSessionRef, type SessionAttachmentStore } from "./sessionAttachments.ts";
import { attachmentError } from "./sessionAttachmentRules.ts";
import { listSlashCommandsForPhone } from "./slashCommands.ts";
import { toolOutputLimit } from "./toolOutput.ts";
import type { BridgeVersions } from "./versionInfo.ts";

export const BRIDGE_VERSION = 1;
export const BRIDGE_FEATURES = ["transcript.before", "transcript.stream", "control.attachments", "agents.newSession"] as const;

export function bridgeServices(ctx: Context) {
  return {
    agents: ctx.services.get(agentsV1),
    transcript: ctx.services.get(agentsTranscriptV1),
    control: ctx.services.get(agentsControlV1),
    approvals: ctx.services.get(approvalsV1),
    todos: ctx.services.get(todosV1),
    context: ctx.services.get(systemContextV1),
    system: ctx.services.get(systemControlV1),
    appearance: ctx.services.get(appearanceV1),
  };
}

export type BridgeServices = ReturnType<typeof bridgeServices>;

type Params = Record<string, unknown>;
type Ref = { provider: string; sessionId: string };

const DATE = /^\d{4}-\d{2}-\d{2}$/;

function date(params: Params, key: string): string | undefined {
  const value = text(params, key, 10, true);
  if (value !== undefined && !DATE.test(value)) throw Object.assign(new Error(`${key} must be YYYY-MM-DD`), { code: "BAD_PARAMS" });
  return value;
}

const PERMISSION_MODES = ["default", "acceptEdits", "plan"] as const;

function permissionModeOf(params: Params): (typeof PERMISSION_MODES)[number] | undefined {
  const value = text(params, "permissionMode", 32, true);
  if (value === undefined) return undefined;
  const mode = PERMISSION_MODES.find((item) => item === value);
  if (!mode) throw Object.assign(new Error("permissionMode must be default, acceptEdits or plan"), { code: "BAD_PARAMS" });
  return mode;
}

function attachmentRefsOf(params: Params): { id: string }[] {
  const value = params.attachments;
  if (value === undefined) return [];
  if (!Array.isArray(value)) throw new ParamError("attachments must be an array");
  if (value.length > ATTACHMENT_MAX_PER_PROMPT) throw new ParamError(`at most ${ATTACHMENT_MAX_PER_PROMPT} attachments per prompt`);
  const out: { id: string }[] = [];
  for (const item of value) {
    if (!item || typeof item !== "object" || Array.isArray(item)) throw new ParamError("each attachment must be an object");
    const id = text(item as Params, "id", 128) as string;
    out.push({ id });
  }
  return out;
}

function promptTextOf(params: Params, hasAttachments: boolean): string {
  const value = params.text;
  if (typeof value !== "string") throw new ParamError("text must be a string");
  if (value.length > 32_768) throw new ParamError("text must be at most 32768 characters");
  if (!hasAttachments && value.trim().length === 0) throw new ParamError("text must be non-empty");
  return value;
}

function keyOf(ref: Ref): string {
  return `${ref.provider}\u0000${ref.sessionId}`;
}

export const MAX_SUBSCRIPTIONS_PER_PHONE = 8;

export class TranscriptFanout {
  readonly watchers = new Map<string, { ref: Ref; devices: Set<string> }>();
  private readonly held = new Map<string, Set<string>>();
  readonly services: Pick<BridgeServices, "transcript">;

  constructor(services: Pick<BridgeServices, "transcript">) {
    this.services = services;
  }

  async subscribe(deviceId: string, ref: Ref, cursor?: string): Promise<{ watching: boolean }> {
    const key = keyOf(ref);
    const mine = this.held.get(deviceId) ?? new Set<string>();
    mine.delete(key);
    while (mine.size >= MAX_SUBSCRIPTIONS_PER_PHONE) {
      const oldest = mine.values().next().value as string;
      const old = this.watchers.get(oldest);
      mine.delete(oldest);
      if (old) await this.unsubscribe(deviceId, old.ref);
    }
    const entry = this.watchers.get(key);
    if (entry) {
      entry.devices.add(deviceId);
    } else {
      await this.services.transcript.subscribe(cursor ? { ...ref, cursor } : ref);
      this.watchers.set(key, { ref, devices: new Set([deviceId]) });
    }
    mine.add(key);
    this.held.set(deviceId, mine);
    return { watching: true };
  }

  async unsubscribe(deviceId: string, ref: Ref): Promise<{ watching: boolean }> {
    const key = keyOf(ref);
    this.held.get(deviceId)?.delete(key);
    if (this.held.get(deviceId)?.size === 0) this.held.delete(deviceId);
    const entry = this.watchers.get(key);
    if (!entry) return { watching: false };
    entry.devices.delete(deviceId);
    if (entry.devices.size === 0) {
      this.watchers.delete(key);
      await this.services.transcript.unsubscribe(ref).catch(() => undefined);
    }
    return { watching: false };
  }

  async keepOnly(active: Set<string>): Promise<void> {
    for (const entry of [...this.watchers.values()]) {
      for (const deviceId of [...entry.devices]) if (!active.has(deviceId)) await this.unsubscribe(deviceId, entry.ref);
    }
  }

  devicesFor(ref: Ref): Set<string> {
    return this.watchers.get(keyOf(ref))?.devices ?? new Set();
  }

  async clear(): Promise<void> {
    await this.keepOnly(new Set());
  }
}

export function capabilitiesForPhone<T>(caps: T, controlAllowed: boolean): T {
  const value = caps as { bringsToFront?: unknown; canSendPrompt?: unknown } | null;
  if (controlAllowed || value?.bringsToFront !== true || value.canSendPrompt !== true) return caps;
  return { ...caps, canSendPrompt: false, needsDesktopControl: true, reasonCode: "DESKTOP_CONTROL_NOT_GRANTED" };
}

export async function foregroundAllowed(asked: boolean, controlAllowed: boolean, bringsToFront: () => Promise<boolean>): Promise<boolean> {
  if (!controlAllowed) return false;
  if (asked) return true;
  return bringsToFront().catch(() => false);
}

export function createHandlers(
  services: BridgeServices,
  fanout: TranscriptFanout,
  config: () => BridgeConfig,
  desktopName: () => string,
  extra: Record<string, Handler> = {},
  versions: BridgeVersions = {},
  attachments?: SessionAttachmentStore,
  onUsage?: (answer: PhoneUsageAnswer) => void,
): Record<string, Handler> {
  const sendOnce = createSendOnce();
  const assertUploadControlAllowed = () => {
    if (!config().allowDesktopControl) {
      throw attachmentError("DESKTOP_CONTROL_NOT_GRANTED", "turn on Allow remote control of the desktop in Phone remote settings on the computer");
    }
    if (!services.control) {
      throw attachmentError("DESKTOP_TOO_OLD", "desktop does not support session control");
    }
  };
  const assertKnownUploadSession = async (ref: Ref) => {
    const listed = await services.agents?.sessions().catch(() => null);
    const known = Array.isArray(listed?.sessions)
      && listed.sessions.some((item) => item.provider === ref.provider && item.sessionId === ref.sessionId);
    if (!known) {
      throw attachmentError("NOT_FOUND", "session not found on this computer");
    }
  };
  const attachmentHandlers: Record<string, Handler> = attachments
    ? {
        "control.uploadStart": async (params: Params, caller) => {
          assertUploadControlAllowed();
          const ref = validateAttachmentSessionRef(params);
          await assertKnownUploadSession(ref);
          const caps = capabilitiesForPhone(await services.control.capabilities(ref), config().allowDesktopControl) as {
            reasonCode?: unknown;
            needsDesktopControl?: unknown;
          } | null;
          if (caps?.reasonCode === "DESKTOP_CONTROL_NOT_GRANTED" || caps?.needsDesktopControl === true) {
            throw attachmentError("DESKTOP_CONTROL_NOT_GRANTED", "turn on Allow remote control of the desktop in Phone remote settings on the computer");
          }
          return attachments.start(params, caller);
        },
        "control.uploadChunk": (params: Params, caller) => {
          assertUploadControlAllowed();
          return attachments.chunk(params, caller);
        },
        "control.uploadDone": (params: Params, caller) => {
          assertUploadControlAllowed();
          return attachments.done(params, caller);
        },
        "control.uploadCancel": (params: Params, caller) => {
          assertUploadControlAllowed();
          return attachments.cancel(params, caller);
        },
      }
    : {};
  const handlers: Record<string, Handler> = {
    ...extra,
    ...attachmentHandlers,
    ...newSessionHandlers(services),
    "desktop.about": async () => {
      const keepAwakeStatus = await readKeepAwakeStatus(services.system);
      return {
        name: desktopName(),
        protocol: BRIDGE_VERSION,
        ...(versions.desktopVersion ? { desktopVersion: versions.desktopVersion } : {}),
        ...(versions.bridgeVersion ? { bridgeVersion: versions.bridgeVersion } : {}),
        controlAllowed: config().allowDesktopControl,
        keepAwake: config().keepAwake,
        ...(keepAwakeStatus ? { keepAwakeActive: keepAwakeStatus.active } : {}),
        methods: Object.keys(handlers).sort(),
        features: attachments ? [...BRIDGE_FEATURES] : BRIDGE_FEATURES.filter((item) => item !== "control.attachments"),
      };
    },
    "agents.sessions": async () => {
      const [answer, pending] = await Promise.all([services.agents.sessions(), services.approvals.list().catch(() => null)]);
      return withPendingApprovals(answer, pending?.approvals ?? []);
    },
    "agents.usage": async (params: Params) => {
      const refresh = params?.refresh === true;
      const answer = await readUsageForPhone(services.agents, Date.now, { refresh });
      onUsage?.(answer);
      return answer;
    },
    "appearance.get": () => services.appearance.get(),
    "transcript.tail": (params: Params) => {
      const ref = sessionRef(params);
      const limit = integer(params, "limit", 1, 200, true);
      const cursor = text(params, "cursor", 512, true);
      const before = text(params, "before", 32, true);
      const page = { ...ref, ...(limit === undefined ? {} : { limit }) };
      if (before === undefined) return services.transcript.tail({ ...page, ...(cursor === undefined ? {} : { cursor }) });
      if (cursor !== undefined) throw Object.assign(new Error("cursor and before cannot be used together"), { code: "BAD_PARAMS" });
      if (!/^\d+$/.test(before)) throw Object.assign(new Error("before must be a non-negative integer string"), { code: "BAD_PARAMS" });
      return services.transcript.tail({ ...page, before }).catch((failure: unknown) => {
        if ((failure as { code?: string } | null)?.code !== "bad-params") throw failure;
        return services.transcript.tail(page);
      });
    },
    "transcript.toolOutput": (params: Params, { session }) => {
      const callId = text(params, "callId", 200) as string;
      const maxBytes = toolOutputLimit(session.link.kind, integer(params, "maxBytes", 1, 1024 * 1024, true));
      return services.transcript.toolOutput({ ...sessionRef(params), callId, maxBytes });
    },
    "transcript.subscribe": (params: Params, { deviceId }) => fanout.subscribe(deviceId, sessionRef(params), text(params, "cursor", 512, true)),
    "transcript.unsubscribe": (params: Params, { deviceId }) => fanout.unsubscribe(deviceId, sessionRef(params)),
    "control.capabilities": async (params: Params) => {
      const ref = sessionRef(params);
      if (!services.control) {
        return {
          provider: ref.provider,
          sessionId: ref.sessionId,
          controlTier: "L3",
          canReadHistory: false,
          canApprove: false,
          canSendPrompt: false,
          canSwitchEffort: false,
          needsUnlock: false,
          reasonCode: "DESKTOP_TOO_OLD",
        };
      }
      const caps = capabilitiesForPhone(await services.control.capabilities(ref), config().allowDesktopControl);
      return (await phoneCanAcceptEdits(services.approvals)) ? caps : withoutAcceptEdits(caps);
    },
    "control.sendPrompt": (params: Params, { deviceId }) => {
      const ref = sessionRef(params);
      const attachmentRefs = attachmentRefsOf(params);
      const rawPrompt = promptTextOf(params, attachmentRefs.length > 0);
      const effort = text(params, "effort", 32, true);
      const model = text(params, "model", 128, true);
      const permissionMode = permissionModeOf(params);
      const clientId = text(params, "clientId", 64, true);
      const asked = bool(params, "allowForegroundFallback") === true;
      const steer = bool(params, "steer") === true;
      let prompt = rawPrompt;
      if (attachmentRefs.length > 0) {
        if (!attachments) throw Object.assign(new Error("attachments are not enabled on this desktop"), { code: "UNSUPPORTED" });
        const resolved = attachments.resolveForPrompt(deviceId, ref, attachmentRefs);
        prompt = composePromptWithAttachments(rawPrompt, resolved.map((item) => item.path));
        if (new TextEncoder().encode(prompt).byteLength > 32_768) {
          throw new ParamError("prompt with attachment paths exceeds 32768 bytes");
        }
      }
      return assertPermissionModeAllowed(permissionMode, services.approvals).then(() => sendOnce(deviceId, clientId, async () => {
        const foreground = await foregroundAllowed(asked, config().allowDesktopControl, async () => (await services.control.capabilities(ref))?.bringsToFront === true);
        return services.control.sendPrompt({ ...ref, text: prompt, allowForegroundFallback: foreground, ...(steer ? { steer: true } : {}), ...(effort ? { effort } : {}), ...(model ? { model } : {}), ...(permissionMode ? { permissionMode } : {}) });
      }));
    },
    "control.interrupt": (params: Params) => services.control.interrupt(sessionRef(params)),
    "control.slashCommands": (params: Params) => listSlashCommandsForPhone(services.control, sessionRef(params)),
    "approvals.list": () => listApprovalsForPhone(services.approvals),
    "approvals.decide": (params: Params) => decideApprovalForPhone(services.approvals, params),
    "todos.list": (params: Params) => {
      const day = date(params, "date");
      return services.todos.list(day ? { date: day } : {});
    },
    "todos.add": (params: Params) => {
      const day = date(params, "date");
      return services.todos.add({ title: text(params, "title", 500) as string, ...(day ? { date: day } : {}) });
    },
    "todos.update": (params: Params) => {
      const title = text(params, "title", 500, true);
      const completed = bool(params, "completed");
      return services.todos.update({ id: text(params, "id", 128) as string, ...(title ? { title } : {}), ...(completed === undefined ? {} : { completed }) });
    },
    "todos.remove": (params: Params) => services.todos.remove({ id: text(params, "id", 128) as string }),
  };
  return handlers;
}

export function forwardEvents(services: BridgeServices, gateway: DesktopGateway, fanout: TranscriptFanout): (() => unknown)[] {
  const send = (event: string) => (data: unknown) => void gateway.emit(event, data);
  return [
    services.agents.on("changed", send("agents.changed")),
    services.approvals.on("arrived", (data) => {
      void arrivedApprovalForPhone(services.approvals, data).then((filtered) => gateway.emit("approvals.arrived", filtered));
      void gateway.emit("agents.changed", { approvals: true });
    }),
    services.approvals.on("closed", (data) => {
      void gateway.emit("approvals.closed", data);
      void gateway.emit("agents.changed", { approvals: true });
    }),
    services.todos.on("changed", send("todos.changed")),
    services.appearance.on("changed", send("appearance.changed")),
    services.transcript.on("appended", (data) => {
      const watchers = fanout.devicesFor({ provider: data.provider, sessionId: data.sessionId });
      if (watchers.size) void gateway.emit("transcript.appended", data, (session) => watchers.has(session.deviceId));
    }),
    onStream(services, gateway, fanout),
    onLock(services, gateway),
    forwardKeepAwake(services.system, gateway),
  ];
}

function onLock(services: BridgeServices, gateway: DesktopGateway): () => unknown {
  try {
    if (!services.context) return () => undefined;
    return services.context.on("lock", (data) => {
      void gateway.emit("desktop.lock", { locked: data?.locked === true });
    });
  } catch {
    return () => undefined;
  }
}

function onStream(services: BridgeServices, gateway: DesktopGateway, fanout: TranscriptFanout): () => unknown {
  try {
    return services.transcript.on("stream", (data) => {
      const watchers = fanout.devicesFor({ provider: data.provider, sessionId: data.sessionId });
      if (watchers.size) void gateway.emit("transcript.stream", data, (session) => watchers.has(session.deviceId));
    });
  } catch {
    return () => undefined;
  }
}
