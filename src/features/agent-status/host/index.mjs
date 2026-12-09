import { agentsV1 } from "@fuyu/plugin-services";
import { CHANGE_SETTLE_MS, changeKey, changedEvent, createAgentsFeed } from "./agentsFeed.mjs";
import { provideApprovalsService } from "./approvalsHost.mjs";
import { provideControlService } from "./controlHost.mjs";
import { createAgentSourceRegistry, normalizeReportEntry, normalizeSessionEntry, normalizeUsageReport } from "./sources.mjs";
import { provideTranscriptService } from "./transcriptHost.mjs";

export { CHANGE_SETTLE_MS, changeKey, changedEvent, createAgentsFeed };

export const name = "agents";
export const inject = { commands: null };

export const NEXT_WAITING_COMMAND = "next-waiting";
export const NEXT_WAITING_KEYBINDING = "Alt+Shift+W";
const NEXT_WAITING_TITLE = Object.freeze({ "zh-CN": "跳到下一个等你的 Agent 会话", en: "Jump to the next agent session waiting on you" });

const PASSED = new Set(["bad-params", "timeout", "peer-gone"]);
const FOCUS_FIELDS = new Set(["provider", "sessionId", "cwd", "title"]);

let lastWatchSeq = 0;
const nextWatchSeq = () => (lastWatchSeq = Math.max(lastWatchSeq + 1, Math.floor((performance.timeOrigin + performance.now()) * 1000)));

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value) => (typeof value === "string" && value.length > 0 ? value : null);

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

export function apply(ctx) {
  const registry = createAgentSourceRegistry();
  const call = (method, params) =>
    ctx.rust.call(`agents.${method}`, params).catch((error) => {
      throw fromRust(error);
    });
  const readSessions = async () => registry.mergeSessions(await call("sessions", null));

  const provider = ctx.services.provide(agentsV1, {
    sessions: () => readSessions(),
    usage: async () => {
      const base = await call("usage", null);
      return registry.mergeUsage(base);
    },
    focus: async (params) => {
      const normalized = focusParams(params);
      const custom = await registry.tryFocus(normalized);
      if (custom) return custom;
      return call("focus", normalized);
    },
    remoteHosts: () => call("remoteHosts", null),
  });

  const feed = createAgentsFeed({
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

  const unsub = registry.subscribe(() => feed.signal());
  ctx.effect(() => unsub, "agents.sources.watch");
  const stopAccessor = ctx.reflect.accessor("agentSources", {
    get() {
      const caller = this;
      return Object.freeze({
        register: (spec) => {
          const off = registry.register(spec);
          caller.effect(() => off, `agentSources.register(${spec?.provider ?? ""})`);
          return off;
        },
      });
    },
  });
  ctx.effect(() => stopAccessor, "agentSources.accessor");
  ctx.provide("agents.sources", Object.freeze({ register: (spec) => registry.register(spec) }));
  provideApprovalsService(ctx);
  provideTranscriptService(ctx);
  provideControlService(ctx);
}
