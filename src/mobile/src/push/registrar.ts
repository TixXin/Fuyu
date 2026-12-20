import type { LiveActivityPrefs, MutedSessionRef, PushKindName } from "./prefs.ts";

export type RegState = "off" | "registering" | "registered" | "offline" | "no-gateway" | "unsupported" | "failed" | "rejected";
export type RegStatus = { state: RegState; expiresAt?: number; code?: string };
export type RegConfig = {
  platform: "apns" | "fcm";
  token: string;
  environment: "production" | "sandbox";
  language: "zh" | "en";
  kinds: (id: string) => PushKindName[];
  mutedSessions?: (id: string) => MutedSessionRef[];
  live?: (id: string) => LiveActivityPrefs & { supported?: boolean };
  prefsVersion?: number;
};

export type RegDeps = {
  now: () => number;
  schedule: (run: () => void, ms: number) => () => void;
  request: (id: string, method: string, params: Record<string, unknown>) => Promise<unknown>;
  online: (id: string) => boolean;
};

export const RENEW_BEFORE_MS = 7 * 24 * 60 * 60 * 1000;
export const RETRY_MS = [30_000, 120_000, 600_000];

function codeOf(error: unknown): string {
  const code = (error as { code?: unknown } | null)?.code;
  return typeof code === "string" && code ? code : "FAILED";
}

export function createRegistrar(deps: RegDeps) {
  let config: RegConfig | null = null;
  const statuses = new Map<string, RegStatus>();
  const signatures = new Map<string, string>();
  const attempts = new Map<string, number>();
  const timers = new Map<string, () => void>();
  const running = new Map<string, Promise<void>>();
  const listeners = new Set<() => void>();
  const emit = () => {
    for (const listener of listeners) listener();
  };

  const set = (id: string, status: RegStatus) => {
    statuses.set(id, status);
    emit();
  };
  const stopRetry = (id: string) => {
    timers.get(id)?.();
    timers.delete(id);
  };
  const signatureOf = (id: string, current: RegConfig) => {
    const live = current.live?.(id);
    const livePart = live ? `${live.enabled ? 1 : 0}:${live.level}:${live.supported ? 1 : 0}` : "";
    return [current.platform, current.token, current.environment, current.language, current.kinds(id).join(","), livePart].join("|");
  };

  function retryLater(id: string) {
    const attempt = attempts.get(id) ?? 0;
    if (attempt >= RETRY_MS.length) return;
    attempts.set(id, attempt + 1);
    stopRetry(id);
    timers.set(id, deps.schedule(() => void sync(id, true, true), RETRY_MS[attempt]));
  }

  async function attempt(id: string, current: RegConfig): Promise<void> {
    set(id, { state: "registering", ...(statuses.get(id)?.expiresAt ? { expiresAt: statuses.get(id)?.expiresAt } : {}) });
    try {
      const params: Record<string, unknown> = {
        platform: current.platform,
        token: current.token,
        environment: current.environment,
        language: current.language,
        kinds: current.kinds(id),
        ...(current.mutedSessions ? { mutedSessions: current.mutedSessions(id) } : {}),
        ...(current.live ? { live: current.live(id) } : {}),
        ...(current.prefsVersion !== undefined ? { prefsVersion: current.prefsVersion } : {}),
      };
      const answer = (await deps.request(id, "push.register", params)) as { registered?: boolean; reason?: string; expiresAt?: number } | null;
      if (config !== current) return;
      if (answer?.registered) {
        attempts.delete(id);
        signatures.set(id, signatureOf(id, current));
        set(id, { state: "registered", expiresAt: typeof answer.expiresAt === "number" ? answer.expiresAt : undefined });
        return;
      }
      signatures.delete(id);
      set(id, { state: answer?.reason === "NO_GATEWAY" ? "no-gateway" : "failed", code: answer?.reason });
    } catch (error) {
      if (config !== current) return;
      signatures.delete(id);
      const code = codeOf(error);
      if (code === "UNKNOWN_METHOD") return set(id, { state: "unsupported", code });
      if (code === "GATEWAY_REJECTED") return set(id, { state: "rejected", code });
      set(id, { state: "failed", code });
      if (deps.online(id)) retryLater(id);
    }
  }

  function sync(id: string, force = false, retry = false): Promise<void> {
    const current = config;
    if (!current) {
      statuses.delete(id);
      emit();
      return Promise.resolve();
    }
    if (!deps.online(id)) {
      stopRetry(id);
      const before = statuses.get(id);
      if (before?.state !== "offline") set(id, { state: "offline", ...(before?.expiresAt ? { expiresAt: before.expiresAt } : {}) });
      return Promise.resolve();
    }
    const before = statuses.get(id);
    const fresh = before?.state === "registered" && signatures.get(id) === signatureOf(id, current) && (before.expiresAt ?? 0) - deps.now() > RENEW_BEFORE_MS;
    if (!force && (fresh || before?.state === "unsupported" || before?.state === "no-gateway" || before?.state === "rejected")) return Promise.resolve();
    if (force && !retry) attempts.delete(id);
    stopRetry(id);
    const previous = running.get(id) ?? Promise.resolve();
    const next = previous.then(() => (config === current ? attempt(id, current) : undefined));
    running.set(id, next);
    void next.finally(() => {
      if (running.get(id) === next) running.delete(id);
    });
    return next;
  }

  async function unregister(id: string): Promise<void> {
    stopRetry(id);
    signatures.delete(id);
    attempts.delete(id);
    if (deps.online(id)) await deps.request(id, "push.unregister", {}).catch(() => undefined);
    statuses.delete(id);
    emit();
  }

  return {
    statuses: () => new Map(statuses),
    statusOf: (id: string) => statuses.get(id),
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    configure(next: RegConfig | null) {
      config = next;
      for (const id of [...timers.keys()]) stopRetry(id);
      signatures.clear();
      attempts.clear();
      if (!next) {
        statuses.clear();
        emit();
      }
    },
    isConfigured: () => config !== null,
    sync,
    syncAll(ids: Iterable<string>, force = false) {
      return Promise.all([...ids].map((id) => sync(id, force))).then(() => undefined);
    },
    unregister,
    async unregisterAll(ids: Iterable<string>) {
      await Promise.all([...ids].map((id) => unregister(id)));
    },
    drop(id: string) {
      stopRetry(id);
      signatures.delete(id);
      attempts.delete(id);
      statuses.delete(id);
      emit();
    },
  };
}

export type Registrar = ReturnType<typeof createRegistrar>;
