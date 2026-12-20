import type { Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import type { BridgeServices } from "./handlers.ts";
import { assertPermissionModeAllowed, phoneCanAcceptEdits } from "./editApproval.ts";
import { integer, ParamError, text } from "./model.ts";

const ALLOWED_NEW_SESSION_FIELDS = new Set(["dirId", "provider", "text", "permissionMode", "effort", "clientId"]);
const ALLOWED_OPTIONS_FIELDS = new Set<string>();
const ALLOWED_LOG_FIELDS = new Set(["limit"]);
const PERMISSION_MODES = new Set(["default", "plan", "acceptEdits"]);
const MAX_TEXT_BYTES = 32 * 1024;

type Params = Record<string, unknown>;

function assertAllowedFields(params: unknown, allowed: ReadonlySet<string>, method: string): Params {
  if (params === undefined || params === null) return {};
  if (typeof params !== "object" || Array.isArray(params)) throw new ParamError(`${method} params must be an object`);
  const record = params as Params;
  for (const key of Object.keys(record)) {
    if (!allowed.has(key)) throw new ParamError(`unexpected field ${key} in ${method}`);
  }
  return record;
}

function pairedNameOf(gateway: { listDevices(): { id: string; name: string; pairedName?: string }[] }, deviceId: string): string {
  const device = gateway.listDevices().find((item) => item.id === deviceId);
  const raw = device?.pairedName?.trim() || device?.name?.trim() || "Phone";
  return raw.slice(0, 64);
}

export function forgetNewSessionDevice(control: BridgeServices["control"] | null | undefined, deviceId: string): Promise<void> {
  if (!deviceId || typeof control?.forgetDevice !== "function") return Promise.resolve();
  return control.forgetDevice({ deviceId }).then(() => undefined, () => undefined);
}

export function newSessionHandlers(services: Pick<BridgeServices, "control" | "approvals">): Record<string, Handler> {
  return {
    "agents.newSessionOptions": async (params: Params, { deviceId }) => {
      assertAllowedFields(params, ALLOWED_OPTIONS_FIELDS, "agents.newSessionOptions");
      if (typeof services.control?.newSessionOptions !== "function") return { allowed: false };
      let answer: {
        allowed?: unknown;
        dirs?: { id: string; label: string; path: string }[];
        agents?: { provider: string; permissionModes: string[]; effortOptions?: string[] }[];
        limits?: { minIntervalMs: number; perTenMinutes: number; perDay: number; maxRunning: number };
      } | null;
      try {
        answer = await services.control.newSessionOptions({ deviceId });
      } catch {
        return { allowed: false };
      }
      if (!answer || answer.allowed !== true || !Array.isArray(answer.dirs) || answer.dirs.length === 0 || !Array.isArray(answer.agents) || answer.agents.length === 0) {
        return { allowed: false };
      }
      const canEdit = await phoneCanAcceptEdits(services.approvals);
      const agents = answer.agents
        .map((agent) => ({
          provider: agent.provider,
          permissionModes: canEdit
            ? agent.permissionModes
            : agent.permissionModes.filter((mode) => mode !== "acceptEdits"),
          ...(Array.isArray(agent.effortOptions) && agent.effortOptions.length > 0 ? { effortOptions: agent.effortOptions } : {}),
        }))
        .filter((agent) => agent.permissionModes.length > 0);
      if (agents.length === 0) return { allowed: false };
      return {
        allowed: true,
        dirs: answer.dirs,
        agents,
        ...(answer.limits ? { limits: answer.limits } : {}),
      };
    },

    "agents.newSession": async (params: Params, { deviceId, gateway }) => {
      const record = assertAllowedFields(params, ALLOWED_NEW_SESSION_FIELDS, "agents.newSession");
      const dirId = text(record, "dirId", 64) as string;
      const provider = text(record, "provider", 32) as string;
      const clientId = text(record, "clientId", 64) as string;
      const rawText = record.text;
      if (typeof rawText !== "string" || !rawText.trim()) throw new ParamError("text must be non-empty");
      if (new TextEncoder().encode(rawText).byteLength > MAX_TEXT_BYTES) {
        throw new ParamError("text exceeds 32768 bytes");
      }
      const permissionMode = text(record, "permissionMode", 32, true);
      if (permissionMode !== undefined && !PERMISSION_MODES.has(permissionMode)) {
        throw new ParamError("permissionMode must be default, plan or acceptEdits");
      }
      const effort = text(record, "effort", 32, true);

      if (typeof services.control?.startSession !== "function") {
        return {
          accepted: false,
          errorCode: "DESKTOP_TOO_OLD",
          message: "Update Fuyu on the computer to start new sessions from a phone.",
        };
      }
      if (permissionMode === "acceptEdits") {
        await assertPermissionModeAllowed("acceptEdits", services.approvals);
      }

      const result = await services.control.startSession({
        deviceId,
        pairedName: pairedNameOf(gateway, deviceId),
        dirId,
        provider,
        text: rawText,
        ...(permissionMode ? { permissionMode: permissionMode as "default" | "plan" | "acceptEdits" } : {}),
        ...(effort ? { effort } : {}),
        clientId,
      });

      if (result?.accepted === true && typeof result.provider === "string" && typeof result.sessionId === "string") {
        return {
          accepted: true,
          provider: result.provider,
          sessionId: result.sessionId,
          ...(result.pending === true ? { pending: true } : {}),
        };
      }
      return {
        accepted: false,
        errorCode: typeof result?.errorCode === "string" && result.errorCode ? result.errorCode : "SPAWN_FAILED",
        ...(typeof result?.message === "string" && result.message ? { message: result.message } : {}),
        ...(typeof result?.retryAfterMs === "number" ? { retryAfterMs: result.retryAfterMs } : {}),
      };
    },

    "agents.newSessionLog": async (params: Params, { deviceId }) => {
      const record = assertAllowedFields(params, ALLOWED_LOG_FIELDS, "agents.newSessionLog");
      const limit = integer(record, "limit", 1, 50, true);
      if (typeof services.control?.newSessionLog !== "function") return { entries: [] };
      try {
        const result = await services.control.newSessionLog({ deviceId, ...(limit === undefined ? {} : { limit }) });
        return { entries: Array.isArray(result?.entries) ? result.entries : [] };
      } catch {
        return { entries: [] };
      }
    },
  };
}
