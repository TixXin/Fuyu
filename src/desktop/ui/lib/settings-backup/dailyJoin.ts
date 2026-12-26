type Fields = Record<string, unknown>;

const isRecord = (value: unknown): value is Fields => typeof value === "object" && value !== null && !Array.isArray(value);

function daily(raw: string | null): Fields | null {
  if (raw === null) return null;
  try {
    const value: unknown = JSON.parse(raw);
    return isRecord(value) && value.version === 1 ? value : null;
  } catch {
    return null;
  }
}

function days(page: unknown, file: unknown, both: (own: unknown, other: unknown) => unknown): Fields {
  const [own, other] = [isRecord(page) ? page : {}, isRecord(file) ? file : {}];
  const merged: Fields = { ...own, ...other };
  for (const day of Object.keys(own)) if (day in other) merged[day] = both(own[day], other[day]);
  return merged;
}

const larger = (own: unknown, other: unknown) => (Number(own) > Number(other) ? own : other);
const listed = (value: unknown): unknown[] => (Array.isArray(value) ? value : []);
const union = (own: unknown, other: unknown) => [...new Set([...listed(own), ...listed(other)])].sort();
const unset = (value: unknown) => value === undefined || value === "" || (Array.isArray(value) && value.length === 0);

export function joinDaily(pageRaw: string | null, fileRaw: string | null): string | null {
  const [page, file] = [daily(pageRaw), daily(fileRaw)];
  if (!page || !file) return null;
  const merged: Fields = { ...page, ...Object.fromEntries(Object.entries(file).filter(([, value]) => !unset(value))) };
  merged.water = days(page.water, file.water, larger);
  merged.focus = days(page.focus, file.focus, larger);
  merged.habits = days(page.habits, file.habits, union);
  merged.checkins = union(page.checkins, file.checkins);
  for (const own of ["pomodoro", "countdownAt"]) if (page[own] !== undefined) merged[own] = page[own];
  return JSON.stringify(merged);
}
