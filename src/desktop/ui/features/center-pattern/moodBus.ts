import { dozeHour } from "../../components/jellyfish/jellyLively.ts";
import { PET_DONE_HOLD_MS, type AgentActivity } from "./centerSettings.ts";
import type { CenterMood } from "./patterns.ts";

export const EXTENDED_MOODS = [
  "idle",
  "running",
  "waiting",
  "failed",
  "done",
  "sleep",
  "stale",
  "compacting",
  "playing",
  "focus",
] as const;

export type ExtendedMood = (typeof EXTENDED_MOODS)[number];

export const MOOD_PRIORITY = Object.freeze({
  agentWaiting: 100,
  agentRunning: 90,
  agentCompacting: 85,
  agentFailed: 82,
  agentStale: 78,
  agentDone: 75,
  focus: 60,
  music: 45,
  pluginMax: 40,
  pluginDefault: 30,
  sleep: 10,
  idle: 0,
});

export type MoodSignalKind = "agent" | "focus" | "music" | "plugin" | "system";

export interface MoodSignal {
  id: string;
  source: string;
  kind: MoodSignalKind;
  mood: string;
  priority?: number;
  updatedAt: number;
  expiresAt?: number | null;
}

export function normalizeExtendedMood(value: unknown): ExtendedMood {
  return typeof value === "string" && (EXTENDED_MOODS as readonly string[]).includes(value) ? (value as ExtendedMood) : "idle";
}

export function toCenterMood(mood: ExtendedMood): CenterMood {
  if (mood === "playing" || mood === "focus") return "running";
  return mood;
}

function isFreshDone(agent: AgentActivity, now: number): boolean {
  return now - agent.updatedAt < PET_DONE_HOLD_MS && now >= agent.updatedAt;
}

export function agentMoodSignal(agents: readonly AgentActivity[], now: number): MoodSignal | null {
  const phases = new Set(agents.map((agent) => agent.phase));
  if (phases.has("waiting")) {
    return { id: "builtin:agent", source: "agent", kind: "agent", mood: "waiting", priority: MOOD_PRIORITY.agentWaiting, updatedAt: now };
  }
  if (agents.some((agent) => agent.phase === "running" && !agent.compacting)) {
    return { id: "builtin:agent", source: "agent", kind: "agent", mood: "running", priority: MOOD_PRIORITY.agentRunning, updatedAt: now };
  }
  if (agents.some((agent) => agent.compacting)) {
    return { id: "builtin:agent", source: "agent", kind: "agent", mood: "compacting", priority: MOOD_PRIORITY.agentCompacting, updatedAt: now };
  }
  if (phases.has("failed")) {
    return { id: "builtin:agent", source: "agent", kind: "agent", mood: "failed", priority: MOOD_PRIORITY.agentFailed, updatedAt: now };
  }
  if (phases.has("stale")) {
    return { id: "builtin:agent", source: "agent", kind: "agent", mood: "stale", priority: MOOD_PRIORITY.agentStale, updatedAt: now };
  }
  if (agents.some((agent) => agent.phase === "completed" && isFreshDone(agent, now))) {
    return { id: "builtin:agent", source: "agent", kind: "agent", mood: "done", priority: MOOD_PRIORITY.agentDone, updatedAt: now };
  }
  return null;
}

function defaultPriorityFor(kind: MoodSignalKind, mood: ExtendedMood): number {
  if (mood === "idle") return MOOD_PRIORITY.idle;
  if (mood === "sleep") return MOOD_PRIORITY.sleep;
  if (kind === "focus") return MOOD_PRIORITY.focus;
  if (kind === "music") return MOOD_PRIORITY.music;
  if (kind === "plugin") return MOOD_PRIORITY.pluginDefault;
  if (kind === "agent") {
    if (mood === "waiting") return MOOD_PRIORITY.agentWaiting;
    if (mood === "running") return MOOD_PRIORITY.agentRunning;
    if (mood === "compacting") return MOOD_PRIORITY.agentCompacting;
    if (mood === "failed") return MOOD_PRIORITY.agentFailed;
    if (mood === "stale") return MOOD_PRIORITY.agentStale;
    if (mood === "done") return MOOD_PRIORITY.agentDone;
  }
  return MOOD_PRIORITY.idle;
}

function effectivePriority(signal: MoodSignal, mood: ExtendedMood): number {
  if (mood === "idle") return MOOD_PRIORITY.idle;
  const base = typeof signal.priority === "number" && Number.isFinite(signal.priority)
    ? Math.max(0, Math.round(signal.priority))
    : defaultPriorityFor(signal.kind, mood);
  if (signal.kind === "plugin") return Math.min(MOOD_PRIORITY.pluginMax, base);
  return base;
}

export function arbitrateMood(
  signals: readonly MoodSignal[],
  options: { now?: number; doze?: boolean } = {},
): ExtendedMood {
  const now = options.now ?? Date.now();
  const doze = options.doze === true;
  let winner: { mood: ExtendedMood; priority: number; updatedAt: number } | null = null;

  for (const signal of signals) {
    if (signal.expiresAt !== undefined && signal.expiresAt !== null && signal.expiresAt <= now) continue;
    const mood = normalizeExtendedMood(signal.mood);
    if (mood === "idle") continue;
    const priority = effectivePriority(signal, mood);
    if (
      !winner ||
      priority > winner.priority ||
      (priority === winner.priority && signal.updatedAt > winner.updatedAt)
    ) {
      winner = { mood, priority, updatedAt: signal.updatedAt };
    }
  }

  if (doze && dozeHour(new Date(now).getHours())) {
    if (!winner || MOOD_PRIORITY.sleep > winner.priority) {
      return "sleep";
    }
  }

  return winner ? winner.mood : "idle";
}

export function nextMoodExpiry(signals: readonly MoodSignal[], now: number): number | null {
  let earliest: number | null = null;
  for (const signal of signals) {
    if (signal.expiresAt !== undefined && signal.expiresAt !== null && signal.expiresAt > now) {
      earliest = earliest === null ? signal.expiresAt : Math.min(earliest, signal.expiresAt);
    }
  }
  return earliest;
}

const busSignals = new Map<string, MoodSignal>();
const listeners = new Set<() => void>();
let snapshotCache: readonly MoodSignal[] = [];

function notify() {
  snapshotCache = [...busSignals.values()];
  for (const listener of [...listeners]) listener();
}

export function publishMoodSignal(signal: MoodSignal): void {
  busSignals.set(signal.id, { ...signal });
  notify();
}

export function clearMoodSignal(id: string): void {
  if (!busSignals.delete(id)) return;
  notify();
}

export function clearAllMoodSignals(): void {
  if (busSignals.size === 0) return;
  busSignals.clear();
  notify();
}

export function getMoodSignals(): readonly MoodSignal[] {
  return snapshotCache;
}

export function subscribeMoodSignals(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
