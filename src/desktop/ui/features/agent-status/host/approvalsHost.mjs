import { approvalsV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const MAX_MESSAGE_CHARS = 500;
const MAX_SCOPE_ID_CHARS = 256;
const MAX_QUESTIONS = 32;
const MAX_QUESTION_CHARS = 4000;
const MAX_ANSWER_CHARS = 2000;
const SUBMIT_WAIT_MS = 130_000;
const MAX_EARLY = 32;
const ACTIVE = 2;
const OWN_HOST_TIERS = new Set(["worker", "process"]);
const CLOSE_REASONS = new Set(["decided", "timeout", "disconnected", "handedBack", "shutdown", "answeredElsewhere"]);
const PASSED = new Set([
  "permission-undeclared",
  "permission-denied",
  "not-permitted",
  "rate-limited",
  "forbidden",
  "bad-params",
  "scope-mismatch",
  "not-found",
  "already-decided",
  "unsupported-kind",
  "unsupported-agent",
  "not-ready",
  "timeout",
  "peer-gone",
]);

let lastWatchSeq = 0;
const nextWatchSeq = () => (lastWatchSeq = Math.max(lastWatchSeq + 1, Math.floor((performance.timeOrigin + performance.now()) * 1000)));
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function approvalsError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromApprovalRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "not-ready" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return approvalsError(code, String(error?.message ?? error), data);
}

function normalizeAnswers(raw) {
  if (!isObject(raw)) {
    throw approvalsError("bad-params", "approvals/v1 decide with answer requires an answers object");
  }
  const entries = Object.entries(raw);
  if (entries.length === 0 || entries.length > MAX_QUESTIONS) {
    throw approvalsError("bad-params", `approvals/v1 decide answers must contain 1 to ${MAX_QUESTIONS} entries`);
  }
  const out = {};
  for (const [key, value] of entries) {
    if (typeof key !== "string" || !key.trim() || [...key].length > MAX_QUESTION_CHARS) {
      throw approvalsError("bad-params", "approvals/v1 decide answers keys must be non-empty question strings");
    }
    if (typeof value !== "string" || !value.trim() || [...value].length > MAX_ANSWER_CHARS) {
      throw approvalsError("bad-params", `approvals/v1 decide answer values must be non-empty strings of at most ${MAX_ANSWER_CHARS} characters`);
    }
    out[key] = value;
  }
  return out;
}

export function normalizeDecideParams(params) {
  if (!isObject(params)) {
    throw approvalsError("bad-params", 'approvals/v1 decide takes { id, decision: "allow" | "deny" | "allowSession" | "answer", message?, sessionAllowId?, answers? }');
  }
  const { id, decision, message, sessionAllowId, answers } = params;
  if (!Number.isInteger(id) || id <= 0) {
    throw approvalsError("bad-params", "approvals/v1 decide requires a positive integer id");
  }
  if (decision !== "allow" && decision !== "deny" && decision !== "allowSession" && decision !== "answer") {
    throw approvalsError("bad-params", 'approvals/v1 decide only accepts "allow", "deny", "allowSession" or "answer"');
  }
  if (decision === "answer") {
    if (message !== undefined) {
      throw approvalsError("bad-params", "approvals/v1 decide message is not accepted when decision is answer");
    }
    if (sessionAllowId !== undefined) {
      throw approvalsError("bad-params", "approvals/v1 decide sessionAllowId is only accepted when decision is allowSession");
    }
    return { id, decision, message: null, answers: normalizeAnswers(answers) };
  }
  if (answers !== undefined) {
    throw approvalsError("bad-params", "approvals/v1 decide answers is only accepted when decision is answer");
  }
  if (message !== undefined) {
    if (typeof message !== "string" || [...message].length > MAX_MESSAGE_CHARS) {
      throw approvalsError("bad-params", `approvals/v1 decide message must be a string of at most ${MAX_MESSAGE_CHARS} characters`);
    }
  }
  if (decision === "allowSession") {
    if (typeof sessionAllowId !== "string") {
      throw approvalsError("bad-params", "approvals/v1 decide with allowSession requires a non-empty string sessionAllowId");
    }
    const cleanScopeId = sessionAllowId.trim();
    if (!cleanScopeId || [...cleanScopeId].length > MAX_SCOPE_ID_CHARS || /[\u0000-\u001f\u007f]/.test(cleanScopeId)) {
      throw approvalsError("bad-params", `approvals/v1 decide sessionAllowId must be 1 to ${MAX_SCOPE_ID_CHARS} printable characters`);
    }
    return { id, decision, message: message ?? null, sessionAllowId: cleanScopeId };
  }
  if (sessionAllowId !== undefined) {
    throw approvalsError("bad-params", "approvals/v1 decide sessionAllowId is only accepted when decision is allowSession");
  }
  return { id, decision, message: message ?? null };
}

export function normalizeSubmitParams(params) {
  if (!isObject(params)) {
    throw approvalsError("bad-params", "approvals/v1 submit takes { agent, sessionId, cwd?, toolName, toolInput }");
  }
  const { agent, sessionId, cwd, toolName, toolInput } = params;
  for (const [name, value] of [["agent", agent], ["sessionId", sessionId], ["toolName", toolName]]) {
    if (typeof value !== "string" || !value.trim()) {
      throw approvalsError("bad-params", `approvals/v1 submit requires a non-empty string ${name}`);
    }
  }
  if (cwd !== undefined && cwd !== null && typeof cwd !== "string") {
    throw approvalsError("bad-params", "approvals/v1 submit cwd must be a string");
  }
  return { agent, sessionId, cwd: cwd || null, toolName, toolInput: toolInput === undefined ? null : toolInput };
}

export function toSubmitResult(payload) {
  const decision = payload?.decision === "allow" || payload?.decision === "deny" ? payload.decision : "ask";
  const reason = CLOSE_REASONS.has(payload?.reason) ? payload.reason : "timeout";
  const result = { id: payload?.id, decision, reason };
  if (decision === "deny" && typeof payload?.message === "string" && payload.message) result.message = payload.message;
  return result;
}

function pickDisplayName(displayName, locale, fallback) {
  if (typeof displayName === "string" && displayName.trim()) return displayName.trim();
  if (isObject(displayName)) {
    const preferred = locale === "en" ? [displayName.en, displayName["zh-CN"]] : [displayName["zh-CN"], displayName.en];
    for (const candidate of preferred) {
      if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
    }
    for (const candidate of Object.values(displayName)) {
      if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
    }
  }
  return fallback;
}

function entryFor(ctx, pluginId) {
  return pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) ?? null : null;
}

function provideAttendance(ctx, call) {
  const attending = new Set();
  const tell = () => call("attend", { plugins: [...attending].sort(), seq: nextWatchSeq() });
  const drop = (stopped) => {
    const gone = stopped.filter((id) => attending.delete(id));
    if (gone.length) void tell().catch(() => undefined);
  };
  const stillRuns = (id) => {
    const options = entryFor(ctx, id)?.options;
    if (!options || options.disabled === true) return false;
    return OWN_HOST_TIERS.has(options[TIER]) || entryFor(ctx, id).innerFiber?.state === ACTIVE;
  };
  for (const event of ["internal/status", "internal/plugin"]) ctx.on(event, () => drop([...attending].filter((id) => !stillRuns(id))));
  ctx.on("plugin-base/remote-plugin-gone", (id) => drop([id]));
  ctx.effect(
    () => async () => {
      if (!attending.size) return;
      attending.clear();
      await tell().catch(() => undefined);
    },
    "approvals.attend",
  );
  return async (pluginId, on) => {
    if (on && !stillRuns(pluginId)) return false;
    if (attending.has(pluginId) === on) return on;
    if (on) attending.add(pluginId);
    else attending.delete(pluginId);
    try {
      await tell();
    } catch (error) {
      attending.delete(pluginId);
      throw error;
    }
    return attending.has(pluginId);
  };
}

function lookupCaller(ctx, caller) {
  if (caller?.window === PEER_WINDOW) {
    throw approvalsError("forbidden", "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page");
  }
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = entryFor(ctx, pluginId);
  if (entry?.options?.[TIER] === "restricted") {
    throw approvalsError("forbidden", "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page");
  }
  const meta = entry?.options?.[SOURCE] ?? null;
  const isBuiltin = meta?.source === "builtin";
  const isAppWindow = Boolean(caller?.window && !pluginId);
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  const locale = typeof ctx.locale?.current === "function" ? ctx.locale.current() : "zh-CN";
  return {
    pluginId,
    isAppWindow,
    readDeclared: isBuiltin || isAppWindow || declared.includes("approvals:read"),
    decideDeclared: isBuiltin || declared.includes("approvals:decide"),
    submitDeclared: declared.includes("approvals:submit"),
    displayName: pickDisplayName(meta?.displayName, locale, pluginId ?? ""),
  };
}

export function provideApprovalsService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`approvals.${method}`, params).catch((error) => {
      throw fromApprovalRust(error);
    });

  const waiting = new Map();
  const early = new Map();
  ctx.rust.on("approvals.submitted", (payload) => {
    const id = payload?.id;
    if (!Number.isInteger(id)) return;
    const resolve = waiting.get(id);
    if (resolve) {
      waiting.delete(id);
      resolve(payload);
      return;
    }
    early.set(id, payload);
    if (early.size > MAX_EARLY) early.delete(early.keys().next().value);
  });
  ctx.effect(
    () => () => {
      for (const [id, resolve] of waiting) resolve({ id, decision: "ask", reason: "shutdown" });
      waiting.clear();
      early.clear();
    },
    "approvals.submitted",
  );
  const settled = (id) => {
    if (early.has(id)) {
      const payload = early.get(id);
      early.delete(id);
      return Promise.resolve(payload);
    }
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        if (waiting.delete(id)) resolve({ id, decision: "ask", reason: "timeout" });
      }, SUBMIT_WAIT_MS);
      waiting.set(id, (payload) => {
        clearTimeout(timer);
        resolve(payload);
      });
    });
  };

  const attend = provideAttendance(ctx, call);
  const provider = ctx.services.provide(approvalsV1, {
    list: (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.readDeclared) {
        throw approvalsError("permission-undeclared", 'approvals/v1 list requires "approvals:read" in fuyu.permissions');
      }
      return call("list", null);
    },
    permission: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId) {
        return { readDeclared: info.readDeclared, decideDeclared: false, decideGrant: "none" };
      }
      const status = await call("grantStatus", { pluginId: info.pluginId });
      const grant =
        status?.grant === "deny-only" || status?.grant === "allow-and-deny" || status?.grant === "allow-session-and-deny"
          ? status.grant
          : "none";
      return {
        readDeclared: info.readDeclared,
        decideDeclared: info.decideDeclared,
        decideGrant: info.decideDeclared ? grant : "none",
      };
    },
    decide: (params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (caller?.window || !info.pluginId) {
        throw approvalsError("forbidden", "approvals/v1 decide is only available to a plugin's host part; its window asks its own host part instead");
      }
      if (!info.decideDeclared) {
        throw approvalsError("permission-undeclared", 'approvals/v1 decide requires "approvals:decide" in fuyu.permissions');
      }
      const normalized = normalizeDecideParams(params);
      return call("decide", {
        pluginId: info.pluginId,
        displayName: info.displayName,
        id: normalized.id,
        decision: normalized.decision,
        message: normalized.message,
        ...(normalized.sessionAllowId ? { sessionAllowId: normalized.sessionAllowId } : {}),
        ...(normalized.answers ? { answers: normalized.answers } : {}),
      });
    },
    attend: async (params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (caller?.window || !info.pluginId) {
        throw approvalsError("forbidden", "approvals/v1 attend is only available to a plugin's host part; its window asks its own host part instead");
      }
      if (!info.decideDeclared) {
        throw approvalsError("permission-undeclared", 'approvals/v1 attend requires "approvals:decide" in fuyu.permissions');
      }
      if (!isObject(params) || typeof params.attending !== "boolean") {
        throw approvalsError("bad-params", "approvals/v1 attend takes { attending: boolean }");
      }
      return { attending: await attend(info.pluginId, params.attending) };
    },
    submit: async (params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (caller?.window || !info.pluginId) {
        throw approvalsError("forbidden", "approvals/v1 submit is only available to a plugin's host part; its window asks its own host part instead");
      }
      if (!info.submitDeclared) {
        throw approvalsError("permission-undeclared", 'approvals/v1 submit requires "approvals:submit" in fuyu.permissions');
      }
      const normalized = normalizeSubmitParams(params);
      const { id } = await call("submit", { pluginId: info.pluginId, displayName: info.displayName, ...normalized });
      return toSubmitResult(await settled(id));
    },
  });

  let lastWatching = false;
  let watchSeq = 0;
  let inFlight = 0;
  const tellRust = (watching) => {
    const seq = nextWatchSeq();
    watchSeq = seq;
    inFlight += 1;
    return ctx.rust
      .call("approvals.watch", { watching, seq })
      .catch(() => {
        if (watchSeq === seq) lastWatching = null;
      })
      .finally(() => {
        inFlight -= 1;
      });
  };
  provider.onInterest?.((events) => {
    const watching = events.includes("arrived") || events.includes("closed");
    if (watching === lastWatching) return;
    lastWatching = watching;
    void tellRust(watching);
  });
  ctx.effect(
    () => async () => {
      const shouldStop = lastWatching !== false || inFlight > 0;
      lastWatching = false;
      if (shouldStop) await tellRust(false);
    },
    "approvals.watch",
  );
  ctx.rust.on("approvals.arrived", (payload) => {
    if (lastWatching) provider.emit("arrived", payload);
  });
  ctx.rust.on("approvals.closed", (payload) => {
    if (lastWatching) provider.emit("closed", payload);
  });
  return provider;
}
