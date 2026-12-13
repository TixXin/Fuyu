export const NOTICE_PAUSE_CHOICES = ["hour", "morning", "always"] as const;

export type NoticePauseChoice = (typeof NOTICE_PAUSE_CHOICES)[number];
export type NoticePause = { choice: NoticePauseChoice; until: number | null };

export const MORNING_HOUR = 8;
const HOUR_MS = 3_600_000;

function nextMorning(now: number): number {
  const morning = new Date(now);
  morning.setHours(MORNING_HOUR, 0, 0, 0);
  if (morning.getTime() <= now) morning.setDate(morning.getDate() + 1);
  return morning.getTime();
}

export function startPause(choice: NoticePauseChoice, now: number): NoticePause {
  if (choice === "always") return { choice, until: null };
  return { choice, until: choice === "hour" ? now + HOUR_MS : nextMorning(now) };
}

export function normalizeNoticePause(value: unknown): NoticePause | null {
  if (typeof value !== "object" || value === null) return null;
  const { choice, until } = value as Record<string, unknown>;
  const known = NOTICE_PAUSE_CHOICES.find((option) => option === choice);
  if (!known) return null;
  if (known === "always") return { choice: known, until: null };
  return typeof until === "number" && Number.isFinite(until) ? { choice: known, until } : null;
}

export function activePause(pause: NoticePause | null, now: number): NoticePause | null {
  return pause && (pause.until === null || pause.until > now) ? pause : null;
}
