import type { Timer } from "@fuyu/plugin-services";
import { integer, text } from "./model.ts";
import { surfaceError, type BuiltinSurface } from "./surfaces.ts";

export const TIMERS_OWNER = "builtin:timers";
export const TIMERS_SURFACE = "timers";

export interface TimersClient {
  list(): Promise<{ timers: Timer[]; at: number }>;
  start(params: { kind: "countdown"; durationMs: number } | { kind: "stopwatch" }): Promise<{ timer: Timer }>;
  pause(params: { id: string }): Promise<{ timer: Timer }>;
  resume(params: { id: string }): Promise<{ timer: Timer }>;
  extend(params: { id: string; byMs?: number }): Promise<{ timer: Timer }>;
  remove(params: { id: string }): Promise<{ removed: boolean }>;
  dismissRinging(): Promise<{ removed: number }>;
  on(event: "changed", listener: (data: { timers: Timer[]; at: number }) => void): () => unknown;
}

const TIMER_ERRORS: Record<string, string> = { "not-found": "NOT_FOUND", limit: "LIMIT", "bad-duration": "BAD_PARAMS" };

export function phoneTimers(timers: Timer[], at: number) {
  const shown = timers.filter((timer) => timer.hidden !== true);
  return { timers: shown.map(({ id, kind, durationMs, elapsedMs, runningSince, alerted }) => ({ id, kind, durationMs, elapsedMs, runningSince, alerted })), at };
}

async function mapped<T>(run: () => Promise<T>): Promise<T> {
  try {
    return await run();
  } catch (error) {
    const code = TIMER_ERRORS[String((error as { code?: unknown })?.code)];
    if (!code) throw error;
    throw surfaceError(code, (error as Error)?.message ?? code);
  }
}

export function timersSurface(timers: TimersClient): BuiltinSurface {
  const listed = async () => {
    const { timers: all, at } = await timers.list();
    return phoneTimers(all, at);
  };
  const then = async (run: () => Promise<unknown>) => {
    await mapped(run);
    return listed();
  };
  const byId = (run: (id: string) => Promise<unknown>) => (params: Record<string, unknown>) => then(() => run(text(params, "id", 128) as string));
  return {
    plugin: TIMERS_OWNER,
    surface: TIMERS_SURFACE,
    title: { "zh-CN": "计时器", en: "Timers" },
    card: null,
    events: ["changed"],
    methods: {
      list: { level: "read", run: listed },
      start: {
        level: "write",
        bucket: "discrete",
        run: (params) => {
          const minutes = integer(params, "minutes", 1, 1440, true);
          return then(() => timers.start(minutes === undefined ? { kind: "stopwatch" } : { kind: "countdown", durationMs: minutes * 60_000 }));
        },
      },
      pause: { level: "write", bucket: "discrete", run: byId((id) => timers.pause({ id })) },
      resume: { level: "write", bucket: "discrete", run: byId((id) => timers.resume({ id })) },
      extend: { level: "write", bucket: "discrete", run: byId((id) => timers.extend({ id })) },
      remove: { level: "write", bucket: "discrete", run: byId((id) => timers.remove({ id })) },
      dismissRinging: { level: "write", bucket: "discrete", run: () => then(() => timers.dismissRinging()) },
    },
  };
}
