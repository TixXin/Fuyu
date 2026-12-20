import { agentsTranscriptV1 } from "@fuyu/plugin-services";
import { TRANSCRIPT_PERMISSION, transcriptAccess } from "./transcriptGate.mjs";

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

function callerPlugin(caller) {
  return typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : "";
}

function callerKey(caller) {
  const win = typeof caller?.window === "string" && caller.window ? caller.window : "";
  return `${win}::${callerPlugin(caller)}`;
}

const sessionKey = (provider, sessionId) => `${provider}\0${sessionId}`;

async function requireAccess(ctx, caller) {
  const access = await transcriptAccess(ctx, caller);
  if (access === "undeclared") {
    throw transcriptError("permission-undeclared", `agents.transcript/v1 requires "${TRANSCRIPT_PERMISSION}" in fuyu.permissions`, { permission: TRANSCRIPT_PERMISSION });
  }
  if (access !== "allowed") {
    throw transcriptError("forbidden", "the user has not allowed this plugin to read AI agent conversations; it can be turned on in the plugin's details", { permission: TRANSCRIPT_PERMISSION });
  }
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
    tail: async (params, caller) => {
      await requireAccess(ctx, caller);
      return call("tail", normalizeTailParams(params));
    },
    toolOutput: async (params, caller) => {
      await requireAccess(ctx, caller);
      return call("toolOutput", normalizeToolOutputParams(params));
    },
    subscribe: async (params, caller) => {
      await requireAccess(ctx, caller);
      const normalized = normalizeSubscribeParams(params);
      const cKey = callerKey(caller);
      const sKey = sessionKey(normalized.provider, normalized.sessionId);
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
      const sKey = sessionKey(normalized.provider, normalized.sessionId);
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

  const deliverNow = async (event, payload) => {
    const sKey = sessionKey(payload.provider, payload.sessionId);
    const owners = new Set();
    for (const [cKey, entries] of byCaller) {
      const owner = cKey.slice(cKey.indexOf("::") + 2);
      if (owner && entries.has(sKey)) owners.add(owner);
    }
    let dropped = false;
    for (const owner of owners) {
      if ((await transcriptAccess(ctx, { plugin: owner })) === "allowed") {
        provider.emitOwn(event, payload, owner);
        continue;
      }
      for (const cKey of [...byCaller.keys()]) {
        if (cKey.endsWith(`::${owner}`)) dropped = byCaller.delete(cKey) || dropped;
      }
    }
    if (dropped) await syncRust().catch(() => {});
  };

  let delivering = Promise.resolve();
  const deliver = (event, payload) => {
    if (!isObject(payload) || typeof payload.provider !== "string" || typeof payload.sessionId !== "string") return;
    delivering = delivering.then(() => deliverNow(event, payload)).catch(() => {});
  };

  ctx.rust.on("agents.transcript.appended", (payload) => deliver("appended", payload));
  ctx.rust.on("agents.transcript.stream", (payload) => deliver("stream", payload));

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
