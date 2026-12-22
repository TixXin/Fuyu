import type { Context } from "@fuyu/plugin-base";
import { agentsV1 } from "@fuyu/plugin-services";
import { bindLocale } from "./locale.ts";
import {
  DEFAULT_SETTINGS,
  METHODS,
  TOPICS,
  cutoffDay,
  dayKey,
  normalizeSettings,
  type HistorySettings,
  type HistoryState,
} from "./model.ts";
import { HistoryStore, readSettingsFile, writeSettingsFile } from "./store.ts";

export const name = "@fuyu/agent-history";
export const inject = { clients: null, "agents/v1": null, settings: { required: false } };

const SYNC_DELAY_MS = 3000;

export interface HostDeps {
  now?: () => number;
}

export function apply(ctx: Context, deps: HostDeps = {}) {
  bindLocale(ctx);
  const now = typeof deps?.now === "function" ? deps.now : () => Date.now();
  const agents = ctx.services.get(agentsV1);
  const store = new HistoryStore(ctx.dataDir);
  let settings = normalizeSettings(readSettingsFile(ctx.dataDir), DEFAULT_SETTINGS);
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
      if (settings.retentionDays === 0) return;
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
      store.flush();
      if (changed) {
        publish();
      }
    } catch {
      return;
    } finally {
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

  let unsubscribe: (() => unknown) | null = null;
  const syncSubscription = () => {
    if (settings.retentionDays > 0 && !unsubscribe) {
      unsubscribe = agents.on("changed", schedule) as unknown as () => unknown;
      schedule();
    } else if (settings.retentionDays === 0 && unsubscribe) {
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

  ctx.clients.handle(METHODS.setSettings, async (params?: unknown) => {
    const before: HistorySettings = settings;
    settings = normalizeSettings(params, settings);
    writeSettingsFile(ctx.dataDir, settings);
    if (before.recordTitle && !settings.recordTitle) store.scrubTitles();
    if (settings.retentionDays !== before.retentionDays) {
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
