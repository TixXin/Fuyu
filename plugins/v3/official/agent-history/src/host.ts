import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { agentsV1 } from "@fuyu/plugin-services";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { bindLocale, currentLocale } from "./locale.ts";
import {
  DEFAULT_SETTINGS,
  LOST_SETTINGS,
  METHODS,
  RETENTION_OPTIONS,
  TOPICS,
  cutoffDay,
  dayKey,
  normalizeSettings,
  type HistorySettings,
  type HistoryState,
} from "./model.ts";
import { HistoryStore } from "./store.ts";
import { text } from "./text.ts";

export const name = "@fuyu/agent-history";
export const inject = { clients: null, "agents/v1": null, settings: { required: false } };

const SYNC_DELAY_MS = 3000;
const UNSAVED_RETRY_MS = 15_000;

function settingsFrom(raw: unknown): HistorySettings {
  const source = storedObject(raw, "excludedProviders");
  if (source.retentionDays !== undefined && !RETENTION_OPTIONS.some((days) => days === source.retentionDays)) throw new Error("it has an unknown retentionDays");
  return normalizeSettings(source);
}

export interface HostDeps {
  now?: () => number;
}

export function apply(ctx: Context, deps: HostDeps = {}) {
  bindLocale(ctx);
  const now = typeof deps?.now === "function" ? deps.now : () => Date.now();
  const agents = ctx.services.get(agentsV1);
  const store = new HistoryStore(ctx.dataDir);
  let settingsLost = false;
  const settingsOf = ({ value, fresh }: LoadedFile<HistorySettings>): HistorySettings => {
    settingsLost = value === null && !fresh;
    return value ?? (fresh ? DEFAULT_SETTINGS : LOST_SETTINGS);
  };
  const file = openOwnFile<HistorySettings>(join(ctx.dataDir, "config.json"), {
    parse: settingsFrom,
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => {
      settings = settingsOf(loaded);
      syncSubscription();
      purgeIfNeeded(now());
      publish();
    },
  });
  let settings = settingsOf(file.load());
  let scrubDue = false;
  let retrying = false;
  let pending = false;
  let syncing = false;
  let again = false;
  let purgedDay = "";
  let hiddenProviders = new Set<string>();
  let hiddenKnown = false;
  let disposed = false;
  (ctx as unknown as { on?: (event: string, fn: () => void) => void }).on?.("dispose", () => {
    disposed = true;
    store.flush();
  });

  const rememberHidden = (answer: { hiddenProviders?: string[] }) => {
    const next = new Set(Array.isArray(answer.hiddenProviders) ? answer.hiddenProviders.filter((item) => typeof item === "string") : []);
    const same = next.size === hiddenProviders.size && [...next].every((item) => hiddenProviders.has(item));
    hiddenProviders = next;
    hiddenKnown = true;
    return !same;
  };

  const snapshot = (): HistoryState => {
    const records = store.readAll();
    return {
      settings,
      settingsLost,
      records: settings.followHidden ? records.filter((record) => !hiddenProviders.has(record.provider)) : records,
      at: now(),
    };
  };

  const publish = () => {
    if (disposed) return;
    try {
      ctx.clients.publish(TOPICS.changed, { at: now() });
    } catch {
      return;
    }
  };

  const purgeIfNeeded = (now: number) => {
    if (settingsLost) return;
    const today = dayKey(now);
    if (purgedDay === today) return;
    purgedDay = today;
    store.purge(settings.retentionDays, now);
  };

  async function sync() {
    if (disposed) return;
    if (syncing) {
      again = true;
      return;
    }
    syncing = true;
    try {
      const current = now();
      purgeIfNeeded(current);
      if (settingsLost || settings.retentionDays === 0) return;
      const answer = await agents.sessions();
      let changed = rememberHidden(answer);
      const limit = cutoffDay(current, settings.retentionDays);
      const skipped = new Set(settings.excludedProviders);
      for (const entry of answer.sessions) {
        if (skipped.has(entry.provider)) continue;
        if (settings.followHidden && hiddenProviders.has(entry.provider)) continue;
        if (entry.remoteHost && !settings.includeRemote) continue;
        if (!entry.updatedAt) continue;
        const day = dayKey(entry.updatedAt);
        if (day < limit) continue;
        const done = store.upsert({
          day,
          key: entry.key,
          provider: entry.provider,
          sessionId: entry.sessionId,
          title: settings.recordTitle ? entry.title : null,
          cwd: entry.cwd,
          phase: entry.phase,
          model: typeof entry.model === "string" && entry.model ? entry.model : null,
          remoteHost: entry.remoteHost,
          firstSeen: current,
          updatedAt: entry.updatedAt,
        });
        changed = changed || done;
      }
      if (changed) publish();
    } catch {
      return;
    } finally {
      if (scrubDue) scrubDue = !store.scrubTitles();
      if (!store.flush() || scrubDue) retryLater();
      syncing = false;
      if (again) {
        again = false;
        schedule();
      }
    }
  }

  function schedule() {
    if (pending || disposed) return;
    pending = true;
    ctx.setTimeout(() => {
      pending = false;
      void sync();
    }, SYNC_DELAY_MS);
  }

  function retryLater() {
    if (retrying || disposed) return;
    retrying = true;
    ctx.setTimeout(() => {
      retrying = false;
      void sync();
    }, UNSAVED_RETRY_MS);
  }

  let unsubscribe: (() => unknown) | null = null;
  const syncSubscription = () => {
    const recording = settings.retentionDays > 0 && !settingsLost;
    if (recording && !unsubscribe) {
      unsubscribe = agents.on("changed", schedule) as unknown as () => unknown;
      schedule();
    } else if (!recording && unsubscribe) {
      void unsubscribe();
      unsubscribe = null;
    }
  };
  syncSubscription();
  purgeIfNeeded(now());

  const knowHidden = async () => {
    if (!settings.followHidden || hiddenKnown) return;
    try {
      rememberHidden(await agents.sessions());
    } catch {
      hiddenKnown = false;
    }
  };

  ctx.clients.handle(METHODS.getState, async () => {
    await knowHidden();
    purgeIfNeeded(now());
    return snapshot();
  });

  file.editing(ctx.clients)(METHODS.setSettings, async (params?: unknown) => {
    if (settingsLost && !RETENTION_OPTIONS.some((days) => days === (params as Partial<HistorySettings> | null)?.retentionDays)) throw new Error(text.settingsLost);
    const before: HistorySettings = settings;
    const next = normalizeSettings(params, before);
    file.save(next);
    settings = next;
    const wasLost = settingsLost;
    settingsLost = false;
    scrubDue = !settings.recordTitle && (scrubDue || before.recordTitle);
    if (scrubDue) scrubDue = !store.scrubTitles();
    if (wasLost || settings.retentionDays !== before.retentionDays) {
      purgedDay = "";
      purgeIfNeeded(now());
    }
    syncSubscription();
    schedule();
    publish();
    await knowHidden();
    return snapshot();
  });

  ctx.clients.handle(METHODS.focus, async (params?: { provider?: unknown; sessionId?: unknown; cwd?: unknown; title?: unknown }) => {
    if (typeof params?.provider !== "string") return { found: false };
    const answer = await agents.focus({
      provider: params.provider,
      sessionId: typeof params.sessionId === "string" ? params.sessionId : undefined,
      cwd: typeof params.cwd === "string" ? params.cwd : undefined,
      title: typeof params.title === "string" ? params.title : undefined,
    });
    return { found: answer.found };
  });
}
