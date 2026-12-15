import type { Context } from "@fuyu/plugin-base";
import { agentsControlV1, agentsTranscriptV1, agentsV1, appearanceV1, approvalsV1, systemContextV1, systemControlV1, todosV1 } from "@fuyu/plugin-services";
import type { DesktopGateway, Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import { arrivedApprovalForPhone, decideApprovalForPhone, listApprovalsForPhone } from "./approvalScope.ts";
import { bool, integer, sessionRef, text, type BridgeConfig } from "./model.ts";
import { withPendingApprovals } from "./sessionCounts.ts";
import { createSendOnce } from "./sendOnce.ts";
import { toolOutputLimit } from "./toolOutput.ts";
import type { BridgeVersions } from "./versionInfo.ts";

export const BRIDGE_VERSION = 1;
export const BRIDGE_FEATURES = ["transcript.before", "transcript.stream"] as const;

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

function keyOf(ref: Ref): string {
  return `${ref.provider}\u0000${ref.sessionId}`;
}

export class TranscriptFanout {
  readonly watchers = new Map<string, { ref: Ref; devices: Set<string> }>();
  readonly services: Pick<BridgeServices, "transcript">;

  constructor(services: Pick<BridgeServices, "transcript">) {
    this.services = services;
  }

  async subscribe(deviceId: string, ref: Ref, cursor?: string): Promise<{ watching: boolean }> {
    const key = keyOf(ref);
    const entry = this.watchers.get(key);
    if (entry) {
      entry.devices.add(deviceId);
      return { watching: true };
    }
    await this.services.transcript.subscribe(cursor ? { ...ref, cursor } : ref);
    this.watchers.set(key, { ref, devices: new Set([deviceId]) });
    return { watching: true };
  }

  async unsubscribe(deviceId: string, ref: Ref): Promise<{ watching: boolean }> {
    const key = keyOf(ref);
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

export function createHandlers(services: BridgeServices, fanout: TranscriptFanout, config: () => BridgeConfig, desktopName: () => string, extra: Record<string, Handler> = {}, versions: BridgeVersions = {}): Record<string, Handler> {
  const sendOnce = createSendOnce();
  const handlers: Record<string, Handler> = {
    ...extra,
    "desktop.about": () => ({
      name: desktopName(),
      protocol: BRIDGE_VERSION,
      ...(versions.desktopVersion ? { desktopVersion: versions.desktopVersion } : {}),
      ...(versions.bridgeVersion ? { bridgeVersion: versions.bridgeVersion } : {}),
      controlAllowed: config().allowDesktopControl,
      keepAwake: config().keepAwake,
      methods: Object.keys(handlers).sort(),
      features: [...BRIDGE_FEATURES],
    }),
    "agents.sessions": async () => {
      const [answer, pending] = await Promise.all([services.agents.sessions(), services.approvals.list().catch(() => null)]);
      return withPendingApprovals(answer, pending?.approvals ?? []);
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
      return capabilitiesForPhone(await services.control.capabilities(ref), config().allowDesktopControl);
    },
    "control.sendPrompt": (params: Params, { deviceId }) => {
      const ref = sessionRef(params);
      const prompt = text(params, "text", 32_768) as string;
      const effort = text(params, "effort", 32, true);
      const model = text(params, "model", 128, true);
      const permissionMode = permissionModeOf(params);
      const clientId = text(params, "clientId", 64, true);
      const asked = bool(params, "allowForegroundFallback") === true;
      return sendOnce(deviceId, clientId, async () => {
        const foreground = await foregroundAllowed(asked, config().allowDesktopControl, async () => (await services.control.capabilities(ref))?.bringsToFront === true);
        return services.control.sendPrompt({ ...ref, text: prompt, allowForegroundFallback: foreground, ...(effort ? { effort } : {}), ...(model ? { model } : {}), ...(permissionMode ? { permissionMode } : {}) });
      });
    },
    "control.interrupt": (params: Params) => services.control.interrupt(sessionRef(params)),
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
