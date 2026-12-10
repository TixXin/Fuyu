export type IntegrationHealthStatus =
  | "ok"
  | "authFailed"
  | "networkFailed"
  | "rateLimited"
  | "configError";

export type IntegrationHealth = {
  status: IntegrationHealthStatus;
  lastSuccessAt?: number | null;
  firstFailureAt?: number | null;
  consecutiveFailures: number;
  errorCode?: string | null;
};

export type IntegrationHealthTone = "ok" | "warn" | "error";

export const FAILURE_COUNT_THRESHOLD = 3;
export const FAILURE_DURATION_MS = 30 * 60_000;

export const OK_HEALTH: IntegrationHealth = {
  status: "ok",
  lastSuccessAt: null,
  firstFailureAt: null,
  consecutiveFailures: 0,
  errorCode: null,
};

export function isFailureHealth(health: IntegrationHealth | null | undefined): health is IntegrationHealth {
  return Boolean(health && health.status !== "ok");
}

export function healthTone(status: IntegrationHealthStatus): IntegrationHealthTone {
  if (status === "ok") return "ok";
  if (status === "rateLimited") return "warn";
  return "error";
}

export function exceedsFailureThreshold(
  health: IntegrationHealth | null | undefined,
  nowMs: number,
  options?: { countThreshold?: number; durationMs?: number },
): boolean {
  if (!isFailureHealth(health)) return false;
  const countThreshold = options?.countThreshold ?? FAILURE_COUNT_THRESHOLD;
  const durationMs = options?.durationMs ?? FAILURE_DURATION_MS;
  if (health.consecutiveFailures >= countThreshold) return true;
  if (typeof health.firstFailureAt === "number" && nowMs - health.firstFailureAt >= durationMs) return true;
  return false;
}

export function failureNoticeSignature(sourceKey: string, health: IntegrationHealth): string {
  return `${sourceKey}|${health.status}|${health.errorCode ?? ""}|${health.firstFailureAt ?? 0}`;
}

export type IntegrationHealthEntry = {
  sourceKey: string;
  label: string;
  health: IntegrationHealth | null | undefined;
};

export type IntegrationNoticeCandidate = {
  sourceKey: string;
  label: string;
  health: IntegrationHealth;
  signature: string;
};

export function evaluateIntegrationNotices(
  entries: readonly IntegrationHealthEntry[],
  nowMs: number,
  dismissed: Readonly<Record<string, string>>,
  options?: { countThreshold?: number; durationMs?: number },
): {
  toNotify: IntegrationNoticeCandidate[];
  nextDismissed: Record<string, string>;
  changed: boolean;
} {
  const nextDismissed: Record<string, string> = { ...dismissed };
  let changed = false;
  const toNotify: IntegrationNoticeCandidate[] = [];

  for (const entry of entries) {
    const health = entry.health;
    if (!health || health.status === "ok") {
      if (entry.sourceKey in nextDismissed) {
        delete nextDismissed[entry.sourceKey];
        changed = true;
      }
      continue;
    }
    if (!exceedsFailureThreshold(health, nowMs, options)) {
      continue;
    }
    const signature = failureNoticeSignature(entry.sourceKey, health);
    if (nextDismissed[entry.sourceKey] === signature) {
      continue;
    }
    nextDismissed[entry.sourceKey] = signature;
    changed = true;
    toNotify.push({
      sourceKey: entry.sourceKey,
      label: entry.label,
      health,
      signature,
    });
  }

  return { toNotify, nextDismissed, changed };
}

export function formatHealthTime(ms: number, nowMs: number): string {
  const date = new Date(ms);
  const today = new Date(nowMs);
  const clock = `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  const sameDay =
    date.getFullYear() === today.getFullYear() &&
    date.getMonth() === today.getMonth() &&
    date.getDate() === today.getDate();
  return sameDay ? clock : `${date.getMonth() + 1}/${date.getDate()} ${clock}`;
}
