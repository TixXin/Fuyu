import { approvalsV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const MAX_MESSAGE_CHARS = 500;
const PASSED = new Set([
  "permission-undeclared",
  "permission-denied",
  "not-permitted",
  "rate-limited",
  "forbidden",
  "bad-params",
  "not-found",
  "already-decided",
  "unsupported-kind",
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

export function normalizeDecideParams(params) {
  if (!isObject(params)) {
    throw approvalsError("bad-params", 'approvals/v1 decide takes { id, decision: "allow" | "deny", message? }');
  }
  const { id, decision, message } = params;
  if (!Number.isInteger(id) || id <= 0) {
    throw approvalsError("bad-params", "approvals/v1 decide requires a positive integer id");
  }
  if (decision !== "allow" && decision !== "deny") {
    throw approvalsError("bad-params", 'approvals/v1 decide only accepts "allow" or "deny"');
  }
  if (message !== undefined) {
    if (typeof message !== "string" || [...message].length > MAX_MESSAGE_CHARS) {
      throw approvalsError("bad-params", `approvals/v1 decide message must be a string of at most ${MAX_MESSAGE_CHARS} characters`);
    }
  }
  return { id, decision, message: message ?? null };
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

function lookupCaller(ctx, caller) {
  if (caller?.window === PEER_WINDOW) {
    throw approvalsError("forbidden", "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page");
  }
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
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
    displayName: pickDisplayName(meta?.displayName, locale, pluginId ?? ""),
  };
}

export function provideApprovalsService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`approvals.${method}`, params).catch((error) => {
      throw fromApprovalRust(error);
    });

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
      const grant = status?.grant === "deny-only" || status?.grant === "allow-and-deny" ? status.grant : "none";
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
      });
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
