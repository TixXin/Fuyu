import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Context, PluginSetupState } from "@fuyu/plugin-base";
import { messagesV1 } from "@fuyu/plugin-services";
import { fetchRepoInfo, fetchRepoIssues, type RateInfo } from "./github.ts";
import {
  DEFAULT_SETTINGS,
  MAX_REPOS,
  METHODS,
  SAMPLE_REPOS,
  SOFT_REFRESH_MS,
  TOPICS,
  effectiveMinutes,
  normalizeSettings,
  parseRepo,
  queryKey,
  sameRepo,
  visibleItems,
  type AddRepoResult,
  type IssueItem,
  type IssuesSettings,
  type IssuesState,
  type RepoError,
} from "./model.ts";
import { bindLocale } from "./locale.ts";
import { SETUP_HINT, hostText } from "./text.ts";

export const name = "@fuyu/github-issues";
export const inject = { clients: null, commands: null, "messages/v1": null, settings: { required: false } };

const CONFIG_FILE = "config.json";
const ANONYMOUS_BUDGET_PER_HOUR = 50;

interface CachedRepo {
  key: string;
  items: IssueItem[];
  more: boolean;
  etag: string | null;
  error: RepoError | null;
  loaded: boolean;
  maxNumber: number;
}

function loadSettings(dir: string): IssuesSettings {
  try {
    const file = join(dir, CONFIG_FILE);
    if (!existsSync(file)) return { ...DEFAULT_SETTINGS, repos: [...SAMPLE_REPOS], sample: true };
    return normalizeSettings(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

function saveSettings(dir: string, settings: IssuesSettings): void {
  mkdirSync(dir, { recursive: true });
  const body = { ...settings, reposText: settings.repos.join(", ") };
  writeFileSync(join(dir, CONFIG_FILE), `${JSON.stringify(body, null, 2)}\n`, "utf8");
}

function isRateLimited(status: number, rate: RateInfo | null): boolean {
  return (status === 403 || status === 429) && Boolean(rate && rate.remaining <= 0);
}

type SetupApi = { settings?: { setup?: (state: PluginSetupState) => Promise<void> | void } };

function reportSetup(ctx: Context, state: PluginSetupState): void {
  try {
    void Promise.resolve((ctx as unknown as SetupApi).settings?.setup?.(state)).catch(() => {});
  } catch {
    return;
  }
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const messages = ctx.services.get(messagesV1);

  let settings = loadSettings(ctx.dataDir);
  const cache = new Map<string, CachedRepo>();
  let rate: RateInfo | null = null;
  let loading = false;
  let running: Promise<IssuesState> | null = null;
  let lastRefresh = 0;
  let stopTimer: (() => Promise<void>) | null = null;
  let disposed = false;
  (ctx as unknown as { on?: (event: string, fn: () => void) => void }).on?.("dispose", () => {
    disposed = true;
  });

  const rateExhausted = (): boolean => Boolean(rate && rate.remaining <= 0 && rate.resetUnix * 1000 > Date.now());
  const cacheKey = (repo: string) => repo.toLowerCase();

  const snapshot = (): IssuesState => ({
    settings,
    groups: settings.repos.map((repo) => {
      const entry = cache.get(cacheKey(repo));
      return {
        repo,
        items: entry ? visibleItems(entry.items, settings) : [],
        more: entry ? entry.more : false,
        error: entry ? entry.error : null,
        loaded: entry ? entry.loaded : false,
      };
    }),
    loading,
    at: Date.now(),
  });

  const publish = () => {
    if (disposed) return;
    try {
      ctx.clients.publish(TOPICS.state, snapshot());
    } catch {
      return;
    }
  };

  const reportRepos = () => reportSetup(ctx, { needed: settings.repos.length === 0, hint: SETUP_HINT });

  const persist = () => {
    saveSettings(ctx.dataDir, settings);
    reportRepos();
  };

  function renameRepo(from: string, to: string): string {
    if (from === to) return from;
    const exists = settings.repos.some((repo) => repo !== from && sameRepo(repo, to));
    const repos = exists
      ? settings.repos.filter((repo) => repo !== from)
      : settings.repos.map((repo) => (repo === from ? to : repo));
    settings = { ...settings, repos };
    const entry = cache.get(cacheKey(from));
    cache.delete(cacheKey(from));
    if (entry && !exists) cache.set(cacheKey(to), entry);
    persist();
    return to;
  }

  async function notifyNew(repo: string, fresh: IssueItem[]) {
    if (!settings.notifyNew || fresh.length === 0) return;
    const text = hostText();
    const newest = fresh[0];
    await messages.notify({
      source: name,
      pluginId: name,
      title: text.newIssueTitle(repo),
      body: `#${newest.number} ${newest.title}`,
      durationMs: 8000,
    });
  }

  const onlyHidden = (entry: CachedRepo) => entry.more && visibleItems(entry.items, settings).length === 0;

  async function refreshRepo(repo: string): Promise<void> {
    const key = queryKey(settings);
    let entry = cache.get(cacheKey(repo));
    if (!entry || entry.key !== key) {
      entry = { key, items: [], more: false, etag: null, error: null, loaded: false, maxNumber: 0 };
      cache.set(cacheKey(repo), entry);
    }
    if (rateExhausted() && rate) {
      entry.error = { kind: "rate", resetUnix: rate.resetUnix };
      return;
    }
    try {
      const answer = await fetchRepoIssues(repo, settings.sort, settings.labels, onlyHidden(entry) ? null : entry.etag, settings.includePulls);
      if (answer.rate) rate = answer.rate;
      let current = repo;
      if (answer.moved) {
        let target = answer.movedTo;
        if (!target) {
          const info = await fetchRepoInfo(repo);
          if (info.rate) rate = info.rate;
          target = info.fullName;
        }
        if (target && parseRepo(target)) current = renameRepo(repo, target);
      }
      if (answer.status === 304) {
        entry.error = null;
        return;
      }
      if (answer.status === 200 && answer.items) {
        const shown = visibleItems(answer.items, settings);
        const fresh = entry.loaded ? shown.filter((item) => item.number > entry.maxNumber) : [];
        entry.items = answer.items;
        entry.more = answer.more;
        entry.etag = answer.etag;
        entry.error = null;
        entry.loaded = true;
        for (const item of answer.items) entry.maxNumber = Math.max(entry.maxNumber, item.number);
        await notifyNew(current, fresh);
        return;
      }
      if (answer.status === 404) {
        entry.items = [];
        entry.more = false;
        entry.etag = null;
        entry.error = { kind: "notFound" };
        return;
      }
      if (isRateLimited(answer.status, rate) && rate) {
        entry.error = { kind: "rate", resetUnix: rate.resetUnix };
        return;
      }
      entry.error = { kind: "failed", message: answer.errorMessage ?? `HTTP ${answer.status}` };
    } catch (error) {
      entry.error = { kind: "failed", message: error instanceof Error ? error.message : String(error) };
    }
  }

  async function refreshUntilCurrent(): Promise<IssuesState> {
    let state: IssuesState;
    let key: string;
    do {
      key = queryKey(settings);
      state = await runRefresh();
    } while (!disposed && (key !== queryKey(settings) || settings.repos.some((repo) => !cache.has(cacheKey(repo)))));
    return state;
  }

  async function runRefresh(): Promise<IssuesState> {
    const keep = new Set(settings.repos.map(cacheKey));
    for (const key of [...cache.keys()]) {
      if (!keep.has(key)) cache.delete(key);
    }
    if (settings.repos.length === 0) {
      loading = false;
      publish();
      return snapshot();
    }
    loading = true;
    publish();
    try {
      for (const repo of [...settings.repos]) {
        await refreshRepo(repo);
      }
      lastRefresh = Date.now();
    } finally {
      loading = false;
      publish();
    }
    return snapshot();
  }

  function refreshAll(soft = false): Promise<IssuesState> {
    if (running) return running;
    if (soft && Date.now() - lastRefresh < SOFT_REFRESH_MS) return Promise.resolve(snapshot());
    running = refreshUntilCurrent().finally(() => {
      running = null;
    });
    return running;
  }

  function syncSchedule() {
    if (stopTimer) {
      void stopTimer();
      stopTimer = null;
    }
    if (settings.repos.length === 0) return;
    stopTimer = ctx.setInterval(() => {
      void refreshAll();
    }, effectiveMinutes(settings, ANONYMOUS_BUDGET_PER_HOUR) * 60_000);
  }

  syncSchedule();
  reportRepos();
  if (settings.repos.length > 0) void refreshAll();

  ctx.clients.handle(METHODS.getState, async () => snapshot());

  ctx.clients.handle(METHODS.setSettings, async (params?: unknown) => {
    const patch = params && typeof params === "object" ? { ...(params as Record<string, unknown>) } : {};
    delete patch.repos;
    delete patch.reposText;
    const before = settings;
    settings = normalizeSettings({ ...settings, ...patch }, settings);
    persist();
    if (settings.refreshMinutes !== before.refreshMinutes) syncSchedule();
    const missing = before.includePulls && !settings.includePulls && [...cache.values()].some(onlyHidden);
    if (missing || queryKey(settings) !== queryKey(before)) return refreshAll();
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.addRepo, async (params?: { repo?: unknown }): Promise<AddRepoResult> => {
    const parsed = typeof params?.repo === "string" ? parseRepo(params.repo) : null;
    if (!parsed) return { ok: false, reason: "format" };
    const refusal = (candidate: string): AddRepoResult | null => {
      const listed = settings.sample ? [] : settings.repos;
      if (listed.some((repo) => sameRepo(repo, candidate))) return { ok: false, reason: "duplicate" };
      return listed.length >= MAX_REPOS ? { ok: false, reason: "full" } : null;
    };
    const early = refusal(parsed);
    if (early) return early;
    let info;
    try {
      info = await fetchRepoInfo(parsed);
    } catch (error) {
      return { ok: false, reason: "failed", message: error instanceof Error ? error.message : String(error) };
    }
    if (info.rate) rate = info.rate;
    if (info.status === 404) return { ok: false, reason: "notFound" };
    if (isRateLimited(info.status, rate)) return { ok: false, reason: "rate" };
    if (info.status !== 200) return { ok: false, reason: "failed", message: info.errorMessage ?? `HTTP ${info.status}` };
    const repo = info.fullName && parseRepo(info.fullName) ? info.fullName : parsed;
    const late = refusal(repo);
    if (late) return late;
    settings = { ...settings, repos: [...(settings.sample ? [] : settings.repos), repo], sample: false };
    persist();
    syncSchedule();
    publish();
    void (async () => {
      await refreshRepo(repo);
      publish();
    })();
    return { ok: true, repo };
  });

  ctx.clients.handle(METHODS.removeRepo, async (params?: { repo?: unknown }) => {
    const target = typeof params?.repo === "string" ? params.repo : "";
    settings = { ...settings, repos: settings.repos.filter((repo) => repo !== target), sample: false };
    cache.delete(cacheKey(target));
    persist();
    syncSchedule();
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.restoreSample, async () => {
    settings = { ...settings, repos: [...SAMPLE_REPOS], sample: true };
    persist();
    syncSchedule();
    return refreshAll();
  });

  ctx.clients.handle(METHODS.refresh, async (params?: { soft?: unknown }) => refreshAll(params?.soft === true));

  ctx.commands.register("refresh", () => refreshAll(), {
    title: { "zh-CN": "立即刷新", en: "Refresh now" },
  });
}
