export type Track = { available: boolean; playing: boolean; title: string | null; artist: string | null; sourceApp: string | null; canNext: boolean; canPrevious: boolean };
export type SystemState = { volume: number | null; muted: boolean; brightness: number | null; brightnessSettable: boolean; keepAwake: boolean; keepAwakeActive?: boolean };
export type TimerInfo = { id: string; kind: "countdown" | "stopwatch"; durationMs: number; elapsedMs: number; runningSince: number | null; alerted: boolean };
export type ShelfFile = { id: string; name: string; isDir: boolean; size: number; missing: boolean };
export type ActionInfo = { id: string; title: { "zh-CN"?: string; en?: string }; risk: string };
export type RunResult = { state: string; output: string | null; error: string | null };

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const text = (value: unknown) => (typeof value === "string" && value ? value : null);
const count = (value: unknown) => (typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : 0);
const percent = (value: unknown) => (typeof value === "number" && Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : null);
const list = (value: unknown, key: string) => (isObject(value) && Array.isArray(value[key]) ? (value[key] as unknown[]) : []);

export function readTrack(value: unknown): Track | null {
  if (!isObject(value)) return null;
  return { available: value.available === true, playing: value.playing === true, title: text(value.title), artist: text(value.artist), sourceApp: text(value.sourceApp), canNext: value.canNext === true, canPrevious: value.canPrevious === true };
}

export function readSystem(value: unknown): SystemState | null {
  if (!isObject(value)) return null;
  const levels = isObject(value.levels) ? value.levels : value;
  const keep = isObject(value.keepAwake) ? value.keepAwake : null;
  const keepAwakeActive = typeof keep?.active === "boolean" ? keep.active : undefined;
  return {
    volume: percent(levels.volume),
    muted: levels.muted === true,
    brightness: percent(levels.brightness),
    brightnessSettable: levels.brightnessSettable === true,
    keepAwake: keep?.manualActive === true,
    ...(keepAwakeActive === undefined ? {} : { keepAwakeActive }),
  };
}

export function mergeSystem(current: SystemState | null, value: unknown): SystemState | null {
  const next = readSystem(value);
  if (!next) return current;
  if (isObject(value) && !isObject(value.keepAwake) && current) {
    return {
      ...next,
      keepAwake: current.keepAwake,
      ...(current.keepAwakeActive === undefined ? {} : { keepAwakeActive: current.keepAwakeActive }),
    };
  }
  return next;
}

export function readTimers(value: unknown): TimerInfo[] {
  return list(value, "timers").flatMap((item): TimerInfo[] => {
    if (!isObject(item) || typeof item.id !== "string" || (item.kind !== "countdown" && item.kind !== "stopwatch")) return [];
    return [{ id: item.id, kind: item.kind, durationMs: count(item.durationMs), elapsedMs: count(item.elapsedMs), runningSince: typeof item.runningSince === "number" ? item.runningSince : null, alerted: item.alerted === true }];
  });
}

export function elapsedOf(timer: TimerInfo, now: number): number {
  return timer.elapsedMs + (timer.runningSince === null ? 0 : Math.max(0, now - timer.runningSince));
}

export function shownMs(timer: TimerInfo, now: number): number {
  const elapsed = elapsedOf(timer, now);
  return timer.kind === "countdown" ? Math.max(0, timer.durationMs - elapsed) : elapsed;
}

export function clockText(ms: number): string {
  const total = Math.floor(ms / 1000);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return hours ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`;
}

export function leadTimer(timers: TimerInfo[]): TimerInfo | null {
  return timers.find((timer) => timer.alerted) ?? timers.find((timer) => timer.runningSince !== null) ?? timers[0] ?? null;
}

export function readShelf(value: unknown): ShelfFile[] {
  return list(value, "items").flatMap((item): ShelfFile[] => (isObject(item) && typeof item.id === "string" && typeof item.name === "string" ? [{ id: item.id, name: item.name, isDir: item.isDir === true, size: count(item.size), missing: item.missing === true }] : []));
}

export function readActions(value: unknown): ActionInfo[] {
  return list(value, "actions").flatMap((item): ActionInfo[] => {
    if (!isObject(item) || typeof item.id !== "string") return [];
    const title = isObject(item.title) ? { ...(typeof item.title["zh-CN"] === "string" ? { "zh-CN": item.title["zh-CN"] } : {}), ...(typeof item.title.en === "string" ? { en: item.title.en } : {}) } : {};
    return [{ id: item.id, title, risk: typeof item.risk === "string" ? item.risk : "low" }];
  });
}

export function readRun(value: unknown): RunResult {
  if (!isObject(value)) return { state: "failed", output: null, error: null };
  const error = isObject(value.error) && typeof value.error.message === "string" ? value.error.message : null;
  return { state: typeof value.state === "string" ? value.state : "failed", output: text(value.output), error };
}

export function stepLevel(value: number | null, by: number): number {
  return Math.min(100, Math.max(0, Math.round(((value ?? 50) + by) / 10) * 10));
}
