import { agentsV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";
import { CHANGE_SETTLE_MS, changeKey, changedEvent, createAgentsFeed } from "./agentsFeed.mjs";
import { provideApprovalsService } from "./approvalsHost.mjs";
import { provideControlService } from "./controlHost.mjs";
import { normalizeReportEntry, normalizeSessionEntry, normalizeUsageReport } from "./sources.mjs";
import { isRestrictedCaller } from "./transcriptGate.mjs";
import { provideTranscriptService } from "./transcriptHost.mjs";

export { CHANGE_SETTLE_MS, changeKey, changedEvent, createAgentsFeed };

export const name = "agents";
export const inject = { commands: null };

export const NEXT_WAITING_COMMAND = "next-waiting";
export const NEXT_WAITING_KEYBINDING = "Alt+Shift+W";
const NEXT_WAITING_TITLE = Object.freeze({ "zh-CN": "跳到下一个等你的 Agent 会话", en: "Jump to the next agent session waiting on you" });

const PASSED = new Set(["bad-params", "timeout", "peer-gone"]);
const FOCUS_FIELDS = new Set(["provider", "sessionId", "cwd", "title"]);
const PROVIDER_ID = /^[a-zA-Z][a-zA-Z0-9._-]{0,62}$/;

let lastWatchSeq = 0;
const nextWatchSeq = () => (lastWatchSeq = Math.max(lastWatchSeq + 1, Math.floor((performance.timeOrigin + performance.now()) * 1000)));

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value) => (typeof value === "string" && value.length > 0 ? value : null);
const withoutContent = (session) => ({ ...session, title: null, cwd: null, ...("lastReply" in session ? { lastReply: null } : {}) });
const withoutTitles = (result) => ({ ...result, sessions: result.sessions.map(withoutContent) });
const providerOf = (entry) => (typeof entry?.data?.provider === "string" && entry.data.provider ? entry.data.provider : entry.id);

function agentsError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export function fromRust(error) {
  const reason = typeof error?.code === "string" ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "peer-gone" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return agentsError(code, String(error?.message ?? error), data);
}

export function focusParams(params) {
  const read = isObject(params) ? params : {};
  const fields = Object.keys(read);
  const strings = fields.every((field) => FOCUS_FIELDS.has(field) && (read[field] === undefined || typeof read[field] === "string"));
  if (!strings || !text(read.provider)) {
    throw agentsError("bad-params", "agents/v1 focus takes { provider, sessionId?, cwd?, title? }, all strings");
  }
  return { provider: read.provider, sessionId: text(read.sessionId), cwd: text(read.cwd), title: text(read.title) };
}

export function sessionEntry(session, { listed, unseen, light }) {
  return normalizeSessionEntry({ ...session, listed: listed === true, unseen: unseen === true, light: text(light) ?? "done" });
}

export function reportEntry(report) {
  return normalizeReportEntry(report);
}

export function usageReport(usage) {
  return normalizeUsageReport(usage);
}

function toAgentSourceContribution(spec, _caller, handle) {
  if (!isObject(spec) || typeof spec.provider !== "string" || !PROVIDER_ID.test(spec.provider)) {
    throw agentsError("bad-params", "an agent source needs a provider matching /^[a-zA-Z][a-zA-Z0-9._-]{0,62}$/");
  }
  if (handle.list().some((entry) => providerOf(entry) === spec.provider)) {
    throw agentsError("conflict", `agent source ${spec.provider} is already registered`, { provider: spec.provider });
  }
  if (spec.sessions !== undefined && typeof spec.sessions !== "function") {
    throw agentsError("bad-params", `agent source ${spec.provider}: sessions must be a function when given`);
  }
  if (spec.others !== undefined && typeof spec.others !== "function") {
    throw agentsError("bad-params", `agent source ${spec.provider}: others must be a function when given`);
  }
  if (spec.focus !== undefined && typeof spec.focus !== "function") {
    throw agentsError("bad-params", `agent source ${spec.provider}: focus must be a function when given`);
  }
  if (spec.usage !== undefined && typeof spec.usage !== "function") {
    throw agentsError("bad-params", `agent source ${spec.provider}: usage must be a function when given`);
  }
  return {
    id: spec.provider,
    data: {
      provider: spec.provider,
      hasSessions: Boolean(spec.sessions),
      hasOthers: Boolean(spec.others),
      hasFocus: Boolean(spec.focus),
      hasUsage: Boolean(spec.usage),
    },
    handler: async (payload) => {
      if (payload?.op === "sessions") return spec.sessions ? await spec.sessions() : [];
      if (payload?.op === "others") return spec.others ? await spec.others() : [];
      if (payload?.op === "focus") return spec.focus ? await spec.focus(payload.params) : null;
      if (payload?.op === "usage") return spec.usage ? await spec.usage() : null;
      const [sessions, others] = await Promise.all([
        spec.sessions ? spec.sessions() : [],
        spec.others ? spec.others() : [],
      ]);
      return { sessions, others };
    },
  };
}

export function apply(ctx) {
  let feed = null;
  const seam = defineBuiltinSeam(ctx, {
    point: "agents.sources/v1",
    legacySeam: "agents.sources",
    accessor: "agentSources",
    service: "agents/v1",
    onChange: () => feed?.signal(),
    toContribution: toAgentSourceContribution,
  });

  const mergeSessions = async (base) => {
    const entries = seam.list();
    const baseSessions = Array.isArray(base?.sessions) ? base.sessions : [];
    const baseOthers = Array.isArray(base?.others) ? base.others : [];
    if (!entries.length) return { sessions: baseSessions, others: baseOthers };
    const extraSessions = [];
    const extraOthers = [];
    await Promise.all(
      entries.map(async (entry) => {
        if (!entry.invoke) return;
        const prov = providerOf(entry);
        if (entry.data?.hasSessions !== false) {
          try {
            const raw = await entry.invoke({ op: "sessions" });
            const list = Array.isArray(raw) ? raw : Array.isArray(raw?.sessions) ? raw.sessions : [];
            for (const item of list) {
              if (isObject(item) && typeof item.sessionId === "string" && item.sessionId) {
                extraSessions.push(normalizeSessionEntry(item, prov));
              }
            }
          } catch {}
        }
        if (entry.data?.hasOthers === true) {
          try {
            const list = await entry.invoke({ op: "others" });
            if (Array.isArray(list)) {
              for (const item of list) {
                if (isObject(item)) extraOthers.push(normalizeReportEntry(item, prov));
              }
            }
          } catch {}
        }
      }),
    );
    const seenKeys = new Set(baseSessions.map((item) => item.key));
    const mergedSessions = [...baseSessions];
    for (const item of extraSessions) {
      if (!seenKeys.has(item.key)) {
        seenKeys.add(item.key);
        mergedSessions.push(item);
      }
    }
    return { sessions: mergedSessions, others: [...baseOthers, ...extraOthers] };
  };

  const mergeUsage = async (base) => {
    const entries = seam.list().filter((entry) => entry.invoke && entry.data?.hasUsage === true);
    const claude = base?.claude ?? null;
    const codex = base?.codex ?? null;
    if (!entries.length) return { claude, codex };
    let nextClaude = claude;
    let nextCodex = codex;
    const extra = {};
    await Promise.all(
      entries.map(async (entry) => {
        const prov = providerOf(entry);
        try {
          const report = normalizeUsageReport(await entry.invoke({ op: "usage" }));
          if (prov === "claude" || prov === "claudeCode") {
            if (report) nextClaude = report;
          } else if (prov === "codex") {
            if (report) nextCodex = report;
          } else {
            extra[prov] = report;
          }
        } catch {
          if (prov !== "claude" && prov !== "claudeCode" && prov !== "codex") {
            extra[prov] = null;
          }
        }
      }),
    );
    return Object.keys(extra).length > 0 ? { claude: nextClaude, codex: nextCodex, extra } : { claude: nextClaude, codex: nextCodex };
  };

  const tryFocus = async (params) => {
    const entry = seam.list().find((item) => providerOf(item) === params.provider);
    if (!entry?.invoke || entry.data?.hasFocus === false) return null;
    const result = await entry.invoke({ op: "focus", params });
    if (result === null || result === undefined) return null;
    if (typeof result === "boolean") return { found: result };
    if (isObject(result) && typeof result.found === "boolean") return { found: result.found };
    return { found: false };
  };

  const call = (method, params) =>
    ctx.rust.call(`agents.${method}`, params).catch((error) => {
      throw fromRust(error);
    });
  const readSessions = async () => mergeSessions(await call("sessions", null));

  const provider = ctx.services.provide(agentsV1, {
    sessions: async (_params, caller) => {
      const result = await readSessions();
      return isRestrictedCaller(ctx, caller) ? withoutTitles(result) : result;
    },
    usage: async () => mergeUsage(await call("usage", null)),
    focus: async (params) => {
      const normalized = focusParams(params);
      const custom = await tryFocus(normalized);
      if (custom) return custom;
      return call("focus", normalized);
    },
    remoteHosts: () => call("remoteHosts", null),
  });

  feed = createAgentsFeed({
    read: readSessions,
    emit: (event) => provider.emit("changed", event),
  });
  ctx.effect(() => feed.stop, "agents.changed.feed");

  let lastWatching = false;
  let watchSeq = 0;
  let inFlight = 0;
  const tellRust = (watching) => {
    const seq = nextWatchSeq();
    watchSeq = seq;
    inFlight += 1;
    return ctx.rust
      .call("agents.watch", { watching, seq })
      .catch(() => {
        if (watchSeq === seq) lastWatching = null;
      })
      .finally(() => {
        inFlight -= 1;
      });
  };
  provider.onInterest?.((events) => {
    const watching = events.includes("changed");
    feed.setActive(watching);
    if (watching === lastWatching) return;
    lastWatching = watching;
    void tellRust(watching);
  });
  ctx.effect(
    () => async () => {
      const shouldStop = lastWatching !== false || inFlight > 0;
      lastWatching = false;
      feed.stop();
      if (shouldStop) await tellRust(false);
    },
    "agents.watch",
  );
  ctx.rust.on("agents.changed", () => feed.signal());

  ctx.commands.register(NEXT_WAITING_COMMAND, () => void provider.emit("nextWaiting", {}), { title: NEXT_WAITING_TITLE, keybinding: NEXT_WAITING_KEYBINDING });

  provideApprovalsService(ctx);
  provideTranscriptService(ctx);
  provideControlService(ctx);
}
