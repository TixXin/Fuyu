import { agentsV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";
import { activityKey, CHANGE_SETTLE_MS, changeKey, changedEvent, createAgentsFeed } from "./agentsFeed.mjs";
import { agentsError, focusParams, fromRust, reportEntry, sessionEntry, usageReport } from "./answers.mjs";
import { provideApprovalsService } from "./approvalsHost.mjs";
import { provideControlService } from "./controlHost.mjs";
import { normalizeReportEntry, normalizeSessionEntry, normalizeUsageReport } from "./sources.mjs";
import { erasesRecordedSessions, isRestrictedCaller, transcriptAccess } from "./transcriptGate.mjs";
import { provideTranscriptService } from "./transcriptHost.mjs";

export { activityKey, CHANGE_SETTLE_MS, changeKey, changedEvent, createAgentsFeed, focusParams, fromRust, reportEntry, sessionEntry, usageReport };

export const name = "agents";
export const inject = { commands: null };

export const NEXT_WAITING_COMMAND = "next-waiting";
export const NEXT_WAITING_KEYBINDING = "Alt+Shift+W";
const NEXT_WAITING_TITLE = Object.freeze({ "zh-CN": "跳到下一个等你的 Agent 会话", en: "Jump to the next agent session waiting on you" });

const PROVIDER_ID = /^[a-zA-Z][a-zA-Z0-9._-]{0,62}$/;

let lastWatchSeq = 0;
const nextWatchSeq = () => (lastWatchSeq = Math.max(lastWatchSeq + 1, Math.floor((performance.timeOrigin + performance.now()) * 1000)));

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const withoutContent = (session) => ({ ...session, title: null, cwd: null, ...("lastReply" in session ? { lastReply: null } : {}) });
const withoutContents = (result) => ({ ...result, sessions: result.sessions.map(withoutContent) });
const providerOf = (entry) => (typeof entry?.data?.provider === "string" && entry.data.provider ? entry.data.provider : entry.id);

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
    const hidden = Array.isArray(base?.hiddenProviders) ? { hiddenProviders: base.hiddenProviders } : {};
    if (!entries.length) return { sessions: baseSessions, others: baseOthers, ...hidden };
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
    return { sessions: mergedSessions, others: [...baseOthers, ...extraOthers], ...hidden };
  };

  const mergeUsage = async (base) => {
    const entries = seam.list().filter((entry) => entry.invoke && entry.data?.hasUsage === true);
    let nextClaude = base?.claude ?? null;
    let nextCodex = base?.codex ?? null;
    const extra = {};
    if (isObject(base?.extra)) {
      for (const [key, value] of Object.entries(base.extra)) {
        const report = normalizeUsageReport(value);
        if (report) extra[key] = report;
      }
    }
    if (entries.length) {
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
    }
    const prefs = isObject(base?.prefs) ? base.prefs : undefined;
    return {
      claude: nextClaude,
      codex: nextCodex,
      ...(Object.keys(extra).length > 0 ? { extra } : {}),
      ...(prefs ? { prefs } : {}),
    };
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
      if (erasesRecordedSessions(ctx, caller)) return { ...result, sessions: [], others: [] };
      return (await transcriptAccess(ctx, caller)) === "allowed" ? result : withoutContents(result);
    },
    usage: async (params, caller) => {
      const rustParams = isObject(params) && params.refresh === true && !isRestrictedCaller(ctx, caller) ? { refresh: true } : null;
      return mergeUsage(await call("usage", rustParams));
    },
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
    emitActivity: (event) => provider.emit("activity", event),
  });
  ctx.effect(() => feed.stop, "agents.changed.feed");

  let lastWatching = false;
  let lastActivity = false;
  let watchSeq = 0;
  let inFlight = 0;
  const tellRust = (watching, activity) => {
    const seq = nextWatchSeq();
    watchSeq = seq;
    inFlight += 1;
    return ctx.rust
      .call("agents.watch", { watching, seq, activity })
      .catch(() => {
        if (watchSeq === seq) {
          lastWatching = null;
          lastActivity = null;
        }
      })
      .finally(() => {
        inFlight -= 1;
      });
  };
  provider.onInterest?.((events) => {
    const changed = events.includes("changed");
    const activity = events.includes("activity");
    const watching = changed || activity;
    feed.setActive(changed);
    feed.setActivityActive(activity);
    if (watching === lastWatching && activity === lastActivity) return;
    lastWatching = watching;
    lastActivity = activity;
    void tellRust(watching, activity);
  });
  ctx.effect(
    () => async () => {
      const shouldStop = lastWatching !== false || lastActivity !== false || inFlight > 0;
      lastWatching = false;
      lastActivity = false;
      feed.stop();
      if (shouldStop) await tellRust(false, false);
    },
    "agents.watch",
  );
  ctx.rust.on("agents.changed", () => feed.signal());

  ctx.commands.register(NEXT_WAITING_COMMAND, () => void provider.emit("nextWaiting", {}), { title: NEXT_WAITING_TITLE, keybinding: NEXT_WAITING_KEYBINDING });

  provideApprovalsService(ctx);
  provideTranscriptService(ctx);
  provideControlService(ctx);
}
