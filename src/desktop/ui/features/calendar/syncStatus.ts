import type { CalendarProblem, CalendarSnapshot, CalendarSource } from "./api";
import type { IntegrationHealth, IntegrationHealthStatus } from "../../lib/integration-health/health";

export const SYNCING_CODE = "calendar.syncing";

export function isSyncing(problem: CalendarProblem): boolean {
  return typeof problem.message === "object" && problem.message.code === SYNCING_CODE;
}

export function failedProblems(snapshot: Pick<CalendarSnapshot, "problems">): CalendarProblem[] {
  return snapshot.problems.filter((problem) => !isSyncing(problem));
}

export function onlySyncing(snapshot: Pick<CalendarSnapshot, "problems" | "events">): boolean {
  return snapshot.events.length === 0 && snapshot.problems.length > 0 && snapshot.problems.every(isSyncing);
}

export type SourceSync =
  | { state: "failed"; problem: CalendarProblem; syncedAt: number | null }
  | { state: "syncing"; syncedAt: number | null }
  | { state: "synced"; syncedAt: number }
  | { state: "waiting" };

export function sourceSync(snapshot: Pick<CalendarSnapshot, "problems" | "synced"> | null, sourceId: string): SourceSync {
  if (!snapshot) return { state: "waiting" };
  const syncedAt = snapshot.synced?.[sourceId] ?? null;
  const problem = snapshot.problems.find((item) => item.sourceId === sourceId);
  if (problem) return isSyncing(problem) ? { state: "syncing", syncedAt } : { state: "failed", problem, syncedAt };
  return syncedAt === null ? { state: "waiting" } : { state: "synced", syncedAt };
}

function fallbackCalendarStatus(code: string | null): IntegrationHealthStatus {
  if (!code) return "networkFailed";
  if (code === "calendar.rateLimited") return "rateLimited";
  if (code === "calendar.login" || code === "calendar.linkExpired" || code === "calendar.secretMissing" || code === "calendar.graphReauth" || code === "calendar.graphConsentRequired") return "authFailed";
  if (
    code === "calendar.address" ||
    code === "calendar.https" ||
    code === "calendar.link" ||
    code === "calendar.linkScheme" ||
    code === "calendar.notCalendar" ||
    code === "calendar.notIcs" ||
    code === "calendar.noCalendars" ||
    code === "calendar.graphNotConfigured"
  ) {
    return "configError";
  }
  return "networkFailed";
}

export function sourceHealth(
  snapshot: Pick<CalendarSnapshot, "problems" | "synced" | "health"> | null,
  sourceId: string,
): IntegrationHealth | null {
  if (!snapshot) return null;
  const reported = snapshot.health?.[sourceId];
  if (reported) return reported;
  const sync = sourceSync(snapshot, sourceId);
  if (sync.state === "synced") {
    return { status: "ok", lastSuccessAt: sync.syncedAt, consecutiveFailures: 0 };
  }
  if (sync.state === "failed") {
    const code = typeof sync.problem.message === "object" ? sync.problem.message.code : null;
    return {
      status: fallbackCalendarStatus(code),
      lastSuccessAt: sync.syncedAt,
      consecutiveFailures: 1,
      errorCode: code,
    };
  }
  return null;
}

export const GRAPH_REAUTH_CODE = "calendar.graphReauth";

export function needsReauth(source: Pick<CalendarSource, "id" | "kind">, snapshot: Pick<CalendarSnapshot, "problems" | "synced"> | null): boolean {
  if (source.kind !== "microsoftGraph") return false;
  const sync = sourceSync(snapshot, source.id);
  return sync.state === "failed" && typeof sync.problem.message === "object" && sync.problem.message.code === GRAPH_REAUTH_CODE;
}

export function refreshMinutes(snapshot: Pick<CalendarSnapshot, "refreshEveryMs"> | null): number {
  const every = snapshot?.refreshEveryMs;
  return typeof every === "number" && every > 0 ? Math.round(every / 60_000) : 15;
}

export function syncTime(ms: number, now: number): string {
  const date = new Date(ms);
  const today = new Date(now);
  const clock = `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  const sameDay = date.getFullYear() === today.getFullYear() && date.getMonth() === today.getMonth() && date.getDate() === today.getDate();
  return sameDay ? clock : `${date.getMonth() + 1}/${date.getDate()} ${clock}`;
}
