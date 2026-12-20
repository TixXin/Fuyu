import {
  balanceDigest,
  cleanBalance,
  cleanUsageError,
  cleanUsagePrefs,
  type PhoneUsageBalance,
  type PhoneUsageCredits,
  type PhoneUsagePrefs,
  type PhoneUsageWallet,
} from "./agentUsageBalance.ts";
import type { Schedule } from "./pushQueue.ts";

export type { PhoneUsageBalance, PhoneUsageCredits, PhoneUsagePrefs, PhoneUsageWallet };

export const USAGE_STALE_MS = 15 * 60_000;
export const QUOTA_WARN_PERCENT = 80;
export const QUOTA_EXHAUSTED_PERCENT = 100;
export const QUOTA_REARM_PERCENT = 75;
export const USAGE_POLL_MS = 60_000;
export const USAGE_MIN_GAP_MS = 30_000;

const PROVIDER_ID = /^[a-zA-Z][a-zA-Z0-9._-]{0,62}$/;
const RESET_DRIFT_MS = 60_000;
const FALLBACK_CODES = new Set(["unknown-method", "unsupported", "inactive", "not-ready"]);

export interface PhoneUsageWindow {
  name: string;
  used: number;
  resetsAt: number | null;
}

export interface PhoneAgentUsage {
  provider: string;
  updatedAt: number | null;
  fiveHour: PhoneUsageWindow | null;
  sevenDay: PhoneUsageWindow | null;
  models?: PhoneUsageWindow[];
  balance?: PhoneUsageBalance;
  plan?: string;
  stale?: boolean;
  staleReason?: string;
  error?: string;
}

export interface PhoneUsageAnswer {
  agents: PhoneAgentUsage[];
  readAt: number;
  prefs?: PhoneUsagePrefs;
}

export type QuotaAlertLevel = "low" | "exhausted";
export type QuotaWindowKind = "fiveHour" | "sevenDay" | "model";

export interface QuotaAlertEvent {
  provider: string;
  level: QuotaAlertLevel;
  window: QuotaWindowKind;
  windowName?: string;
  used: number;
  resetsAt: number | null;
  at: number;
}

type UsageServiceLike = {
  usage?: (params?: { refresh?: boolean }) => Promise<unknown>;
} | null | undefined;

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

function finiteNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function clampUsed(value: number): number {
  const clamped = Math.min(100, Math.max(0, value));
  return Math.round(clamped * 10) / 10;
}

function cleanWindow(raw: unknown, updatedAt: number | null, now: number): PhoneUsageWindow | null {
  if (!isRecord(raw)) return null;
  const used = finiteNumber(raw.used);
  if (used === null) return null;
  const resetsAt = finiteNumber(raw.resetsAt);
  if (updatedAt !== null && resetsAt !== null && updatedAt < resetsAt && resetsAt <= now) return null;
  const name = typeof raw.name === "string" ? raw.name.trim().slice(0, 64) : "";
  return { name, used: clampUsed(used), resetsAt };
}

function normalizeProvider(raw: string): string | null {
  const clean = raw.trim();
  if (!clean || !PROVIDER_ID.test(clean)) return null;
  if (clean === "claude" || clean === "claudeCode") return "claudeCode";
  if (clean === "kimi" || clean === "kimiCode") return "kimiCode";
  return clean;
}

function resolveStaleReason(provider: string, raw: Record<string, unknown>, codexOfficialUsage?: boolean): string | undefined {
  const source = typeof raw.source === "string" ? raw.source.trim().toLowerCase() : "";
  if (provider === "codex") {
    return codexOfficialUsage === false ? "codexLocalOnly" : "codex";
  }
  if (provider === "claudeCode") {
    if (source === "hud") return "hud";
    if (source === "statusline") return "statusline";
  }
  return undefined;
}

function cleanAgentReport(provider: string, raw: unknown, now: number, codexOfficialUsage?: boolean): PhoneAgentUsage | null {
  if (!isRecord(raw)) return null;
  const updatedAt = finiteNumber(raw.updatedAt);
  const fiveHour = cleanWindow(raw.fiveHour, updatedAt, now);
  const sevenDay = cleanWindow(raw.sevenDay, updatedAt, now);
  const models = Array.isArray(raw.models)
    ? raw.models.map((item) => cleanWindow(item, updatedAt, now)).filter((item): item is PhoneUsageWindow => item !== null)
    : [];
  const balance = cleanBalance(raw.balance);
  const error = cleanUsageError(raw.error);
  if (!fiveHour && !sevenDay && models.length === 0 && !balance && !error) return null;
  const plan = typeof raw.plan === "string" && raw.plan.trim() ? raw.plan.trim().slice(0, 48) : undefined;
  const stale = updatedAt !== null && now - updatedAt > USAGE_STALE_MS;
  const staleReason = stale ? resolveStaleReason(provider, raw, codexOfficialUsage) : undefined;
  return {
    provider,
    updatedAt,
    fiveHour,
    sevenDay,
    ...(models.length > 0 ? { models } : {}),
    ...(balance ? { balance } : {}),
    ...(plan ? { plan } : {}),
    ...(stale ? { stale: true } : {}),
    ...(staleReason ? { staleReason } : {}),
    ...(error ? { error } : {}),
  };
}

export function normalizeUsageForPhone(raw: unknown, now = Date.now()): PhoneUsageAnswer {
  if (!isRecord(raw)) return { agents: [], readAt: now };
  const prefs = cleanUsagePrefs(raw.prefs, normalizeProvider, QUOTA_WARN_PERCENT);
  const byProvider = new Map<string, PhoneAgentUsage>();
  const add = (key: string, report: unknown) => {
    const provider = normalizeProvider(key);
    if (!provider) return;
    const cleaned = cleanAgentReport(provider, report, now, prefs?.codexOfficialUsage);
    if (cleaned) byProvider.set(provider, cleaned);
  };
  add("claudeCode", raw.claude);
  add("codex", raw.codex);
  if (isRecord(raw.extra)) {
    for (const [key, report] of Object.entries(raw.extra)) add(key, report);
  }
  return { agents: [...byProvider.values()], readAt: now, ...(prefs ? { prefs } : {}) };
}

export async function readUsageForPhone(
  agentsService: UsageServiceLike,
  now: () => number = Date.now,
  options?: { refresh?: boolean },
): Promise<PhoneUsageAnswer> {
  if (!agentsService || typeof agentsService.usage !== "function") {
    return { agents: [], readAt: now() };
  }
  try {
    const raw = options?.refresh === true ? await agentsService.usage({ refresh: true }) : await agentsService.usage();
    return normalizeUsageForPhone(raw, now());
  } catch (failure) {
    const code = String((failure as { code?: unknown } | null)?.code ?? "").toLowerCase();
    if (FALLBACK_CODES.has(code)) return { agents: [], readAt: now() };
    throw failure;
  }
}

export function usageDigest(answer: PhoneUsageAnswer): string {
  return JSON.stringify([
    answer.agents.map((item) => [
      item.provider,
      item.updatedAt,
      item.plan ?? null,
      item.stale === true,
      item.staleReason ?? null,
      item.error ?? null,
      item.fiveHour ? [item.fiveHour.name, item.fiveHour.used, item.fiveHour.resetsAt] : null,
      item.sevenDay ? [item.sevenDay.name, item.sevenDay.used, item.sevenDay.resetsAt] : null,
      (item.models ?? []).map((model) => [model.name, model.used, model.resetsAt]),
      balanceDigest(item.balance),
    ]),
    answer.prefs ? [answer.prefs.warnPercent, answer.prefs.show, answer.prefs.hidden ?? [], answer.prefs.codexOfficialUsage ?? null] : null,
  ]);
}

type TrackedLevel = "none" | QuotaAlertLevel;

const LEVEL_RANK: Record<TrackedLevel, number> = { none: 0, low: 1, exhausted: 2 };

function levelOf(used: number, warnPercent = QUOTA_WARN_PERCENT): TrackedLevel {
  if (used >= QUOTA_EXHAUSTED_PERCENT) return "exhausted";
  if (used >= warnPercent) return "low";
  return "none";
}

function resetChanged(before: number | null, after: number | null): boolean {
  if (before === null && after === null) return false;
  if (before === null || after === null) return true;
  return Math.abs(before - after) > RESET_DRIFT_MS;
}

export function createQuotaAlertTracker() {
  const seen = new Map<string, { level: TrackedLevel; resetsAt: number | null }>();

  return {
    evaluate(answer: PhoneUsageAnswer, options?: { seedOnly?: boolean }): QuotaAlertEvent[] {
      const seedOnly = options?.seedOnly === true;
      const warnPercent = answer.prefs?.warnPercent ?? QUOTA_WARN_PERCENT;
      const rearmPercent = Math.max(0, warnPercent - 5);
      const events: QuotaAlertEvent[] = [];
      const activeKeys = new Set<string>();

      const inspect = (provider: string, kind: QuotaWindowKind, window: PhoneUsageWindow, windowName?: string) => {
        const key = `${provider}\u0000${kind}\u0000${windowName ?? ""}`;
        activeKeys.add(key);
        const current = levelOf(window.used, warnPercent);
        const prev = seen.get(key);
        let prevLevel: TrackedLevel = prev?.level ?? "none";
        if (prev && (resetChanged(prev.resetsAt, window.resetsAt) || window.used < rearmPercent)) {
          prevLevel = "none";
        }
        const nextLevel: TrackedLevel = LEVEL_RANK[current] >= LEVEL_RANK[prevLevel] ? current : prevLevel;
        seen.set(key, { level: nextLevel, resetsAt: window.resetsAt });
        if (!seedOnly && current !== "none" && LEVEL_RANK[current] > LEVEL_RANK[prevLevel]) {
          events.push({
            provider,
            level: current,
            window: kind,
            ...(windowName ? { windowName } : {}),
            used: window.used,
            resetsAt: window.resetsAt,
            at: answer.readAt,
          });
        }
      };

      for (const agent of answer.agents) {
        if (agent.fiveHour) inspect(agent.provider, "fiveHour", agent.fiveHour, agent.fiveHour.name || undefined);
        if (agent.sevenDay) inspect(agent.provider, "sevenDay", agent.sevenDay, agent.sevenDay.name || undefined);
        for (const model of agent.models ?? []) {
          inspect(agent.provider, "model", model, model.name || undefined);
        }
      }

      for (const key of [...seen.keys()]) {
        if (!activeKeys.has(key)) seen.delete(key);
      }

      return events;
    },

    reset() {
      seen.clear();
    },
  };
}

export interface UsageMonitorOptions {
  read: () => Promise<PhoneUsageAnswer>;
  emitUsageChanged: (data: { readAt: number }) => void;
  emitQuotaAlert: (event: QuotaAlertEvent) => void;
  active: () => boolean;
  schedule: Schedule;
  now?: () => number;
  pollMs?: number;
  minGapMs?: number;
}

export function createUsageMonitor(options: UsageMonitorOptions) {
  const now = options.now ?? (() => Date.now());
  const pollMs = options.pollMs ?? USAGE_POLL_MS;
  const minGapMs = options.minGapMs ?? USAGE_MIN_GAP_MS;
  const tracker = createQuotaAlertTracker();
  const listeners = new Set<(event: QuotaAlertEvent) => void>();
  let cancelTimer: (() => unknown) | null = null;
  let lastDigest: string | null = null;
  let lastReadAt = 0;
  let seeded = false;
  let inFlight = false;
  let stopped = false;

  const isNeeded = () => !stopped && (options.active() || listeners.size > 0);

  const clearTimer = () => {
    if (!cancelTimer) return;
    const cancel = cancelTimer;
    cancelTimer = null;
    void cancel();
  };

  const arm = () => {
    clearTimer();
    if (!isNeeded()) return;
    cancelTimer = options.schedule(() => {
      cancelTimer = null;
      void poll(false);
    }, pollMs);
  };

  const applyAnswer = (answer: PhoneUsageAnswer, fromPoll: boolean) => {
    lastReadAt = now();
    const first = !seeded;
    seeded = true;
    const alerts = tracker.evaluate(answer, { seedOnly: first });
    const nextDigest = usageDigest(answer);
    const changed = lastDigest !== null && nextDigest !== lastDigest;
    lastDigest = nextDigest;
    if (changed && fromPoll) {
      options.emitUsageChanged({ readAt: answer.readAt });
    }
    for (const alert of alerts) {
      options.emitQuotaAlert(alert);
      for (const listener of [...listeners]) {
        try {
          listener(alert);
        } catch {}
      }
    }
  };

  async function poll(force: boolean): Promise<void> {
    if (!isNeeded()) return;
    if (inFlight) return;
    if (!force && lastReadAt > 0 && now() - lastReadAt < minGapMs) {
      arm();
      return;
    }
    inFlight = true;
    try {
      const answer = await options.read();
      if (!stopped) applyAnswer(answer, true);
    } catch {
      return;
    } finally {
      inFlight = false;
      if (isNeeded()) arm();
    }
  }

  return {
    sync() {
      if (!isNeeded()) {
        clearTimer();
        return;
      }
      if (!seeded) {
        void poll(true);
      } else if (!cancelTimer) {
        arm();
      }
    },

    nudge() {
      if (!isNeeded()) return;
      if (now() - lastReadAt >= minGapMs) void poll(false);
    },

    observe(answer: PhoneUsageAnswer) {
      if (stopped) return;
      applyAnswer(answer, false);
    },

    onQuotaAlert(listener: (event: QuotaAlertEvent) => void): () => void {
      listeners.add(listener);
      this.sync();
      return () => {
        listeners.delete(listener);
        if (!isNeeded()) clearTimer();
      };
    },

    stop() {
      stopped = true;
      clearTimer();
      listeners.clear();
      tracker.reset();
    },
  };
}
