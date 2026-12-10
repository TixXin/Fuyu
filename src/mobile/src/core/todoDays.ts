export type DayKind = "past" | "today" | "future";

const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;

function toUtc(date: string): number | null {
  const match = DATE.exec(date);
  if (!match) return null;
  return Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
}

export function shiftDate(date: string, days: number): string {
  const base = toUtc(date);
  if (base === null) return date;
  return new Date(base + days * 86_400_000).toISOString().slice(0, 10);
}

export function dayKind(offset: number): DayKind {
  return offset < 0 ? "past" : offset > 0 ? "future" : "today";
}

export function monthDay(date: string): { m: number; d: number } | null {
  const match = DATE.exec(date);
  return match ? { m: Number(match[2]), d: Number(match[3]) } : null;
}
