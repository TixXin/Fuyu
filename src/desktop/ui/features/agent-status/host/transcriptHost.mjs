import { agentsTranscriptV1 } from "@fuyu/plugin-services";

const TAIL_FIELDS = new Set(["provider", "sessionId", "limit", "cursor", "before"]);
const SUB_FIELDS = new Set(["provider", "sessionId", "cursor"]);
const UNSUB_FIELDS = new Set(["provider", "sessionId"]);
const OUTPUT_FIELDS = new Set(["provider", "sessionId", "callId", "maxBytes"]);
const MAX_OUTPUT_BYTES = 1024 * 1024;
const PASSED = new Set(["bad-params", "timeout", "peer-gone"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const nonEmpty = (value) => (typeof value === "string" && value.trim().length > 0 ? value.trim() : null);

function transcriptError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "peer-gone" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return transcriptError(code, String(error?.message ?? error), data);
}

function validSessionId(id) {
  return Boolean(id && id.length <= 200 && !id.includes("/") && !id.includes("\\") && !id.includes("..") && !id.includes("\0"));
}

export function normalizeTailParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => TAIL_FIELDS.has(key))) {
    throw transcriptError("bad-params", "agents.transcript/v1 tail takes { provider, sessionId, limit?, cursor?, before? }");
  }
  const provider = nonEmpty(params.provider);
  const sessionId = nonEmpty(params.sessionId);
  if (!provider || !validSessionId(sessionId)) {
    throw transcriptError("bad-params", "agents.transcript/v1 tail requires valid provider and sessionId strings");
  }
  let limit = null;
  if (params.limit !== undefined && params.limit !== null) {
    if (!Number.isInteger(params.limit) || params.limit < 1 || params.limit > 200) {
      throw transcriptError("bad-params", "agents.transcript/v1 tail limit must be an integer between 1 and 200");
    }
    limit = params.limit;
  }
  let cursor = null;
  if (params.cursor !== undefined && params.cursor !== null) {
    if (typeof params.cursor !== "string" || (params.cursor.length > 0 && !/^\d+$/.test(params.cursor))) {
      throw transcriptError("bad-params", "agents.transcript/v1 tail cursor must be a non-negative integer string");
    }
    cursor = params.cursor.length > 0 ? params.cursor : null;
  }
  let before = null;
  if (params.before !== undefined && params.before !== null) {
    if (typeof params.before !== "string" || (params.before.length > 0 && !/^\d+$/.test(params.before))) {
      throw transcriptError("bad-params", "agents.transcript/v1 tail before must be a non-negative integer string");
    }
    before = params.before.length > 0 ? params.before : null;
  }
  if (before && cursor) {
    throw transcriptError("bad-params", "agents.transcript/v1 tail takes either cursor or before, not both");
  }
  return { provider, sessionId, limit, cursor, ...(before ? { before } : {}) };
}

export function normalizeSubscribeParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => SUB_FIELDS.has(key))) {
    throw transcriptError("bad-params", "agents.transcript/v1 subscribe takes { provider, sessionId, cursor? }");
  }
  const provider = nonEmpty(params.provider);
  const sessionId = nonEmpty(params.sessionId);
  if (!provider || !validSessionId(sessionId)) {
    throw transcriptError("bad-params", "agents.transcript/v1 subscribe requires valid provider and sessionId strings");
  }
  let cursor = null;
  if (params.cursor !== undefined && params.cursor !== null) {
    if (typeof params.cursor !== "string" || (params.cursor.length > 0 && !/^\d+$/.test(params.cursor))) {
      throw transcriptError("bad-params", "agents.transcript/v1 subscribe cursor must be a non-negative integer string");
    }
    cursor = params.cursor.length > 0 ? params.cursor : null;
  }
  return { provider, sessionId, cursor };
}

export function normalizeUnsubscribeParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => UNSUB_FIELDS.has(key))) {
    throw transcriptError("bad-params", "agents.transcript/v1 unsubscribe takes { provider, sessionId }");
  }
  const provider = nonEmpty(params.provider);
  const sessionId = nonEmpty(params.sessionId);
  if (!provider || !validSessionId(sessionId)) {
    throw transcriptError("bad-params", "agents.transcript/v1 unsubscribe requires valid provider and sessionId strings");
  }
  return { provider, sessionId };
}

export function normalizeToolOutputParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => OUTPUT_FIELDS.has(key))) {
    throw transcriptError("bad-params", "agents.transcript/v1 toolOutput takes { provider, sessionId, callId, maxBytes? }");
  }
  const provider = nonEmpty(params.provider);
  const sessionId = nonEmpty(params.sessionId);
  const callId = nonEmpty(params.callId);
  if (!provider || !validSessionId(sessionId) || !callId || callId.length > 200) {
    throw transcriptError("bad-params", "agents.transcript/v1 toolOutput requires valid provider, sessionId and callId strings");
  }
  if (params.maxBytes !== undefined && (!Number.isInteger(params.maxBytes) || params.maxBytes < 1 || params.maxBytes > MAX_OUTPUT_BYTES)) {
    throw transcriptError("bad-params", "agents.transcript/v1 toolOutput maxBytes must be an integer between 1 and 1048576");
  }
  return { provider, sessionId, callId, ...(params.maxBytes === undefined ? {} : { maxBytes: params.maxBytes }) };
}

function callerKey(caller) {
  const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : "";
  const win = typeof caller?.window === "string" && caller.window ? caller.window : "";
  return `${win}::${plugin}`;
}

export function provideTranscriptService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`agents.transcript.${method}`, params).catch((error) => {
      throw fromRust(error);
    });

  const byCaller = new Map();
  let hasInterest = true;

  const mergedSubscriptions = () => {
    const merged = new Map();
    for (const entries of byCaller.values()) {
      for (const [key, entry] of entries) {
        const existing = merged.get(key);
        if (!existing) {
          merged.set(key, entry);
        } else if (entry.cursor && (!existing.cursor || BigInt(entry.cursor) < BigInt(existing.cursor))) {
          merged.set(key, entry);
        }
      }
    }
    return [...merged.values()];
  };

  const syncRust = () => {
    const subscriptions = hasInterest ? mergedSubscriptions() : [];
    return call("watch", { subscriptions });
  };

  const provider = ctx.services.provide(agentsTranscriptV1, {
    tail: (params) => call("tail", normalizeTailParams(params)),
    toolOutput: (params) => call("toolOutput", normalizeToolOutputParams(params)),
    subscribe: (params, caller) => {
      const normalized = normalizeSubscribeParams(params);
      const cKey = callerKey(caller);
      const sKey = `${normalized.provider}\0${normalized.sessionId}`;
      let map = byCaller.get(cKey);
      if (!map) {
        map = new Map();
        byCaller.set(cKey, map);
      }
      map.set(sKey, {
        provider: normalized.provider,
        sessionId: normalized.sessionId,
        ...(normalized.cursor ? { cursor: normalized.cursor } : {}),
      });
      return syncRust();
    },
    unsubscribe: (params, caller) => {
      const normalized = normalizeUnsubscribeParams(params);
      const cKey = callerKey(caller);
      const sKey = `${normalized.provider}\0${normalized.sessionId}`;
      const map = byCaller.get(cKey);
      if (map) {
        map.delete(sKey);
        if (map.size === 0) byCaller.delete(cKey);
      }
      return syncRust();
    },
  });

  provider.onInterest?.((events) => {
    const next = events.includes("appended") || events.includes("stream");
    if (next === hasInterest) return;
    hasInterest = next;
    if (!hasInterest && byCaller.size === 0) return;
    void syncRust().catch(() => {});
  });

  ctx.rust.on("agents.transcript.appended", (payload) => {
    if (!isObject(payload)) return;
    provider.emit("appended", payload);
  });

  ctx.rust.on("agents.transcript.stream", (payload) => {
    if (!isObject(payload)) return;
    provider.emit("stream", payload);
  });

  ctx.effect(
    () => async () => {
      const hadAny = byCaller.size > 0;
      byCaller.clear();
      if (hadAny) {
        await call("watch", { subscriptions: [] }).catch(() => {});
      }
    },
    "agents.transcript.watch",
  );
}
