export type DevLogLevel = "error" | "warn" | "info" | "debug";

export interface DevLogLine {
  at: number;
  kind: string;
  level: DevLogLevel;
  window: string | null;
  text: string;
}

export interface DevPluginTools {
  read(plugin: string): Promise<DevLogLine[]>;
  clear(plugin: string): Promise<void>;
  reload(plugin: string): Promise<void>;
}

const LEVELS: readonly DevLogLevel[] = ["error", "warn", "info", "debug"];
const QUIET_STATES = new Set(["pending", "loading", "unloading", "stopped"]);

function record(value: unknown): Record<string, unknown> | null {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function bodyOf(item: Record<string, unknown>): string {
  const text = typeof item.text === "string" ? item.text : "";
  if (item.kind === "reload") return "reload";
  if (item.kind !== "status") return item.source === "logger" && typeof item.name === "string" && item.name ? `[${item.name}] ${text}` : text;
  const state = typeof item.state === "string" ? item.state : "";
  const detail = typeof item.error === "string" ? item.error : typeof item.reason === "string" ? item.reason : Array.isArray(item.waitingFor) ? item.waitingFor.filter((name) => typeof name === "string").join(", ") : "";
  return detail ? `${state}: ${detail}` : state;
}

export function normalizeDevLog(value: unknown): DevLogLine[] {
  const records = record(value)?.records;
  if (!Array.isArray(records)) return [];
  return records.flatMap((raw) => {
    const item = record(raw);
    if (!item || typeof item.at !== "number" || typeof item.kind !== "string") return [];
    if (item.kind === "status" && typeof item.state === "string" && QUIET_STATES.has(item.state)) return [];
    const level = LEVELS.includes(item.level as DevLogLevel) ? (item.level as DevLogLevel) : "info";
    return [{ at: item.at, kind: item.kind, level, window: typeof item.window === "string" && item.window ? item.window : null, text: bodyOf(item) }];
  });
}

export function devLogClock(at: number): string {
  const time = new Date(at);
  return [time.getHours(), time.getMinutes(), time.getSeconds()].map((part) => String(part).padStart(2, "0")).join(":");
}

export function devToolsOver(call: (method: string, params?: unknown) => Promise<unknown>): DevPluginTools {
  return {
    read: async (plugin) => normalizeDevLog(await call("devlog.read", { plugin })),
    clear: async (plugin) => {
      await call("devlog.clear", { plugin });
    },
    reload: async (plugin) => {
      await call("dev.reload", { plugin });
    },
  };
}
