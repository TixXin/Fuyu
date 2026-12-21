import { agentsControlV1 } from "@fuyu/plugin-services";
import { createAntigravityDesktopAdapter } from "./antigravityDesktopAdapter.mjs";
import { builtinBlockedError, createClaudeDesktopAdapter, matchBuiltinAdapter } from "./claudeDesktopAdapter.mjs";
import { createControlAdapterRegistry } from "./controlAdapters.mjs";
import { DESKTOP_CONTROL_NOT_GRANTED, desktopControlAllowed } from "./desktopControlGate.mjs";
import { createExtensionControlRegistry } from "./controlSeam.mjs";
import { createNewSessionControlMethods } from "./newSessionHost.mjs";
import { isClaudeProvider, readClaudeSlashCommands } from "./slashCommands.mjs";
import { createTerminalAdapter } from "./terminalAdapter.mjs";

export { createControlAdapterRegistry };

const MAX_PROMPT_BYTES = 32 * 1024;
const EFFORT_PATTERN = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,31}$/;
const MODEL_PATTERN = /^[a-zA-Z0-9][a-zA-Z0-9._:/-]{0,127}$/;
const CAPABILITIES_FIELDS = new Set(["provider", "sessionId"]);
const SEND_FIELDS = new Set(["provider", "sessionId", "text", "effort", "model", "permissionMode", "allowForegroundFallback", "steer"]);
const STEER_CHANNELS = new Set(["tmux", "wezterm", "vscode"]);
const STEER_PROVIDERS = new Set(["claudeCode", "codex"]);
const PERMISSION_MODES = new Set(["default", "acceptEdits", "plan"]);
const NO_FALLBACK_L1_ERRORS = new Set([
  "BAD_TEXT",
  "PERMISSION_MODE_NOT_ALLOWED",
  "NEW_SESSION_NOT_ALLOWED",
  "DEVICE_NOT_ALLOWED",
  "TOO_MANY_RUNNING",
]);
const PASSED = new Set(["bad-params", "timeout", "peer-gone", "not-ready"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function controlError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "peer-gone" : "failed";
  return controlError(code, String(error?.message ?? error), { reason });
}

function validSessionId(value) {
  return (
    typeof value === "string"
    && value.length > 0
    && value.length <= 160
    && !value.includes("..")
    && !value.includes("/")
    && !value.includes("\\")
    && !value.includes("\0")
  );
}

export function normalizeCapabilitiesParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => CAPABILITIES_FIELDS.has(key))) {
    throw controlError("bad-params", "agents.control/v1 capabilities takes { provider, sessionId }");
  }
  const provider = typeof params.provider === "string" ? params.provider.trim() : "";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId.trim() : "";
  if (!provider || !validSessionId(sessionId)) {
    throw controlError("bad-params", "agents.control/v1 capabilities requires valid provider and sessionId");
  }
  return { provider, sessionId };
}

export function normalizeSendPromptParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => SEND_FIELDS.has(key))) {
    throw controlError("bad-params", "agents.control/v1 sendPrompt takes { provider, sessionId, text, effort?, model?, permissionMode?, allowForegroundFallback?, steer? }");
  }
  const provider = typeof params.provider === "string" ? params.provider.trim() : "";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId.trim() : "";
  const text = typeof params.text === "string" ? params.text : "";
  if (!provider || !validSessionId(sessionId)) {
    throw controlError("bad-params", "agents.control/v1 sendPrompt requires valid provider and sessionId");
  }
  if (!text.trim() || Buffer.byteLength(text, "utf8") > MAX_PROMPT_BYTES) {
    throw controlError("bad-params", "agents.control/v1 sendPrompt text must be non-empty and at most 32 KB");
  }
  let effort = null;
  if (params.effort !== undefined && params.effort !== null) {
    if (typeof params.effort !== "string" || !EFFORT_PATTERN.test(params.effort.trim())) {
      throw controlError("bad-params", "agents.control/v1 sendPrompt effort must be an ASCII identifier");
    }
    effort = params.effort.trim();
  }
  let model = null;
  if (params.model !== undefined && params.model !== null) {
    if (typeof params.model !== "string" || !MODEL_PATTERN.test(params.model.trim())) {
      throw controlError("bad-params", "agents.control/v1 sendPrompt model must be a safe model identifier");
    }
    model = params.model.trim();
  }
  let permissionMode = null;
  if (params.permissionMode !== undefined && params.permissionMode !== null) {
    if (!PERMISSION_MODES.has(params.permissionMode)) {
      throw controlError("bad-params", "agents.control/v1 sendPrompt permissionMode must be default, acceptEdits or plan");
    }
    permissionMode = params.permissionMode;
  }
  if (params.allowForegroundFallback !== undefined && typeof params.allowForegroundFallback !== "boolean") {
    throw controlError("bad-params", "agents.control/v1 sendPrompt allowForegroundFallback must be a boolean");
  }
  if (params.steer !== undefined && typeof params.steer !== "boolean") {
    throw controlError("bad-params", "agents.control/v1 sendPrompt steer must be a boolean");
  }
  return {
    provider,
    sessionId,
    text,
    effort,
    model,
    permissionMode,
    allowForegroundFallback: params.allowForegroundFallback === true,
    steer: params.steer === true,
  };
}

function publicCapabilities(probe, matched) {
  const interrupt = probe.canInterrupt === true ? { canInterrupt: true } : {};
  if (probe.controlTier === "L1" && probe.canSendPrompt) {
    return {
      provider: probe.provider,
      sessionId: probe.sessionId,
      controlTier: "L1",
      canReadHistory: probe.canReadHistory === true,
      canApprove: probe.canApprove === true,
      canSendPrompt: true,
      canSwitchEffort: probe.canSwitchEffort === true,
      ...(Array.isArray(probe.effortOptions) && probe.effortOptions.length > 0 ? { effortOptions: [...probe.effortOptions] } : {}),
      ...(Array.isArray(probe.permissionModes) && probe.permissionModes.length > 0 ? { permissionModes: [...probe.permissionModes] } : {}),
      ...interrupt,
      needsUnlock: false,
      ...(probe.channel ? { channel: probe.channel } : {}),
      ...(STEER_CHANNELS.has(probe.channel) && STEER_PROVIDERS.has(probe.provider) ? { canSteer: true } : {}),
    };
  }
  if (matched) {
    const reasonCode = typeof matched.reasonCode === "string" && matched.reasonCode
      ? matched.reasonCode
      : matched.needsUnlock === true && probe.screenLocked === true
        ? "SCREEN_LOCKED"
        : null;
    return {
      provider: probe.provider,
      sessionId: probe.sessionId,
      controlTier: "L2",
      canReadHistory: probe.canReadHistory === true,
      canApprove: probe.canApprove === true,
      canSendPrompt: true,
      canSwitchEffort: matched.canSwitchEffort === true,
      ...(matched.effortOptions ? { effortOptions: matched.effortOptions } : {}),
      ...interrupt,
      needsUnlock: matched.needsUnlock === true,
      adapterId: matched.adapter.id,
      ...(matched.bringsToFront === true ? { bringsToFront: true } : {}),
      ...(matched.canSteer === true ? { canSteer: true } : {}),
      ...(reasonCode ? { reasonCode } : {}),
    };
  }
  const fallbackReason = typeof probe.reasonCode === "string" && probe.reasonCode
    ? probe.reasonCode
    : probe.desktopApp === "terminal"
      ? "NO_CONTROL_CHANNEL"
      : probe.desktopApp
        ? "UNSUPPORTED"
        : null;
  return {
    provider: probe.provider,
    sessionId: probe.sessionId,
    controlTier: "L3",
    canReadHistory: probe.canReadHistory === true,
    canApprove: probe.canApprove === true,
    canSendPrompt: false,
    canSwitchEffort: false,
    ...interrupt,
    needsUnlock: probe.needsUnlock === true,
    ...(fallbackReason ? { reasonCode: fallbackReason } : {}),
  };
}

const NOT_GRANTED_MESSAGE = "only the phone remote, or a plugin granted computer control, may prompt or stop AI sessions";

function lockedCapabilities(probe) {
  return publicCapabilities({
    ...probe,
    controlTier: "L3",
    canSendPrompt: false,
    canInterrupt: false,
    needsUnlock: false,
    reasonCode: DESKTOP_CONTROL_NOT_GRANTED,
  }, null);
}

export function provideControlService(ctx, explicitRegistry = null) {
  let provider = null;
  const useExternalRegistry = Boolean(explicitRegistry);
  const registry = explicitRegistry ?? createExtensionControlRegistry(ctx, (adapters) => provider?.emit("changed", { adapters }));
  const callRust = (method, params) =>
    ctx.rust.call(method, params).catch((error) => {
      throw fromRust(error);
    });
  const builtinAdapters = [createClaudeDesktopAdapter(callRust), createAntigravityDesktopAdapter(callRust), createTerminalAdapter(callRust)];
  const callerAllowed = (caller) => desktopControlAllowed(ctx, caller);
  const ownerAllowed = (plugin) => desktopControlAllowed(ctx, { plugin });
  const matchAdapter = async (sessionCtx) => (await matchBuiltinAdapter(builtinAdapters, sessionCtx)) ?? registry.matchAdapter(sessionCtx, ownerAllowed);

  const probeSession = async (provider, sessionId) => {
    const probe = await callRust("agents.control.probe", { provider, sessionId });
    return {
      probe,
      sessionCtx: {
        provider: probe.provider,
        sessionId: probe.sessionId,
        cwd: probe.cwd ?? null,
        title: probe.title ?? null,
        hostApp: probe.hostApp ?? null,
        running: probe.running === true,
        desktopApp: probe.desktopApp ?? null,
        screenLocked: probe.screenLocked === true,
        ...(typeof probe.reasonCode === "string" && probe.reasonCode ? { reasonCode: probe.reasonCode } : {}),
      },
    };
  };

  provider = ctx.services.provide(agentsControlV1, {
    capabilities: async (params, caller) => {
      const normalized = normalizeCapabilitiesParams(params);
      const { probe, sessionCtx } = await probeSession(normalized.provider, normalized.sessionId);
      if (!(await callerAllowed(caller))) return lockedCapabilities(probe);
      if (probe.controlTier === "L1" && probe.canSendPrompt) {
        return publicCapabilities(probe, null);
      }
      return publicCapabilities(probe, await matchAdapter(sessionCtx));
    },

    sendPrompt: async (params, caller) => {
      const normalized = normalizeSendPromptParams(params);
      if (!(await callerAllowed(caller))) {
        return { accepted: false, tierUsed: null, errorCode: DESKTOP_CONTROL_NOT_GRANTED, message: NOT_GRANTED_MESSAGE };
      }
      const { probe, sessionCtx } = await probeSession(normalized.provider, normalized.sessionId);
      if (probe.controlTier === "L1" && probe.canSendPrompt) {
        const l1Result = await callRust("agents.control.sendL1", {
          provider: normalized.provider,
          sessionId: normalized.sessionId,
          text: normalized.text,
          effort: normalized.effort,
          model: normalized.model,
          permissionMode: normalized.permissionMode,
        });
        if (l1Result?.accepted === true) {
          return {
            accepted: true,
            tierUsed: "L1",
            ...(l1Result.mode ? { mode: l1Result.mode } : {}),
          };
        }
        if (NO_FALLBACK_L1_ERRORS.has(l1Result?.errorCode) || !normalized.allowForegroundFallback) {
          return {
            accepted: false,
            tierUsed: null,
            errorCode: l1Result?.errorCode ?? "DELIVERY_FAILED",
            ...(l1Result?.message ? { message: l1Result.message } : {}),
          };
        }
      }

      const matched = await matchAdapter(sessionCtx);
      if (!matched) {
        return builtinBlockedError(sessionCtx) ?? {
          accepted: false,
          tierUsed: null,
          errorCode: "NO_CONTROL_CHANNEL",
          message: "no L1 terminal/CLI channel or L2 adapter is available for this session",
        };
      }
      if (normalized.effort && matched.adapter.switchEffort) {
        try {
          const switched = await matched.adapter.switchEffort({
            ...sessionCtx,
            effort: normalized.effort,
          });
          if (switched === false || (isObject(switched) && switched.ok === false)) {
            return {
              accepted: false,
              tierUsed: null,
              errorCode: (isObject(switched) && typeof switched.errorCode === "string" && switched.errorCode) || "EFFORT_SWITCH_FAILED",
              ...(isObject(switched) && typeof switched.message === "string" ? { message: switched.message } : {}),
            };
          }
        } catch (error) {
          return {
            accepted: false,
            tierUsed: null,
            errorCode: typeof error?.code === "string" ? error.code : "EFFORT_SWITCH_FAILED",
            message: String(error?.message ?? error),
          };
        }
      }

      try {
        const outcome = await matched.adapter.sendPrompt({
          ...sessionCtx,
          text: normalized.text,
          effort: normalized.effort,
          model: normalized.model,
          allowForegroundFallback: normalized.allowForegroundFallback,
          steer: normalized.steer,
        });
        if (outcome?.accepted === true) {
          return {
            accepted: true,
            tierUsed: "L2",
            mode: typeof outcome.mode === "string" && outcome.mode ? outcome.mode : matched.adapter.id,
          };
        }
        return {
          accepted: false,
          tierUsed: null,
          errorCode: typeof outcome?.errorCode === "string" && outcome.errorCode ? outcome.errorCode : "ADAPTER_REJECTED",
          ...(typeof outcome?.message === "string" && outcome.message ? { message: outcome.message } : {}),
        };
      } catch (error) {
        return {
          accepted: false,
          tierUsed: null,
          errorCode: typeof error?.code === "string" ? error.code : "ADAPTER_ERROR",
          message: String(error?.message ?? error),
        };
      }
    },

    interrupt: async (params, caller) => {
      const normalized = normalizeCapabilitiesParams(params);
      if (!(await callerAllowed(caller))) return { stopped: false, errorCode: DESKTOP_CONTROL_NOT_GRANTED, message: NOT_GRANTED_MESSAGE };
      const result = await callRust("agents.control.interrupt", normalized);
      return {
        stopped: result?.stopped === true,
        ...(typeof result?.mode === "string" ? { mode: result.mode } : {}),
        ...(typeof result?.errorCode === "string" ? { errorCode: result.errorCode } : {}),
        ...(typeof result?.message === "string" ? { message: result.message } : {}),
      };
    },

    slashCommands: async (params, caller) => {
      const normalized = normalizeCapabilitiesParams(params);
      if (!(await callerAllowed(caller))) {
        throw controlError("forbidden", NOT_GRANTED_MESSAGE);
      }
      if (!isClaudeProvider(normalized.provider)) {
        return { provider: normalized.provider, sessionId: normalized.sessionId, commands: [] };
      }
      const probed = await probeSession(normalized.provider, normalized.sessionId).catch(() => null);
      const cwd = typeof probed?.probe?.cwd === "string" ? probed.probe.cwd : null;
      return {
        provider: normalized.provider,
        sessionId: normalized.sessionId,
        commands: readClaudeSlashCommands({ cwd }),
      };
    },

    listAdapters: () => ({ adapters: registry.list() }),
    ...createNewSessionControlMethods(ctx, callRust),
  });

  if (useExternalRegistry) {
    const unsub = registry.subscribe((adapters) => {
      provider.emit("changed", { adapters });
    });
    ctx.effect(() => () => {
      unsub();
      registry.clear();
    }, "agents.controls.registry");

    if (ctx.reflect?.accessor) {
      const stopAccessor = ctx.reflect.accessor("agentControls", {
        get() {
          const caller = this;
          const bind = (spec) => {
            const off = registry.register(spec);
            caller.effect(() => off, `agentControls.register(${spec?.id ?? spec?.provider ?? ""})`);
            return off;
          };
          return Object.freeze({ register: bind, registerAdapter: bind });
        },
      });
      ctx.effect(() => stopAccessor, "agentControls.accessor");
    }
    if (typeof ctx.provide === "function") {
      const api = Object.freeze({
        register: (spec) => registry.register(spec),
        registerAdapter: (spec) => registry.register(spec),
      });
      ctx.provide("agents.controls", api);
    }
  }
  return { provider, registry };
}
