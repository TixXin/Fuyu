import type { SystemControlLevels, SystemControlSnapshot } from "@fuyu/plugin-services";
import { bool, integer, text } from "./model.ts";
import { surfaceError, type BuiltinSurface } from "./surfaces.ts";

export const SYSTEM_OWNER = "builtin:system";
export const SYSTEM_SURFACE = "system";

export interface SystemClient {
  snapshot(): Promise<SystemControlSnapshot>;
  setVolume(params: { level: number }): Promise<SystemControlLevels>;
  setMuted(params: { muted: boolean }): Promise<SystemControlLevels>;
  setBrightness(params: { level: number }): Promise<SystemControlLevels>;
  setAudioOutput(params: { id: string }): Promise<unknown>;
  setKeepAwake(params: { active: boolean; keepDisplay?: boolean }): Promise<unknown>;
  on(event: "changed", listener: (data: { kind: string; at: number }) => void): () => unknown;
}

const HOST_REFUSED = new Set(["forbidden", "permission-denied", "permission-undeclared", "not-granted"]);

const percent = (value: number | null) => (value === null ? null : Math.round(value * 100));

export function phoneLevels(levels: SystemControlLevels) {
  return { volume: percent(levels.volume), muted: levels.muted, brightness: percent(levels.brightness), brightnessSettable: levels.brightnessSettable };
}

export function phoneSystem(snapshot: SystemControlSnapshot) {
  const { active, manualActive, keepDisplay, manualExpiresAt } = snapshot.keepAwake;
  return {
    levels: phoneLevels(snapshot.levels),
    outputs: snapshot.audioOutputs.map(({ id, name, kind, isDefault }) => ({ id, name, kind, isDefault })),
    keepAwake: { active, manualActive, keepDisplay, manualExpiresAt },
    at: snapshot.at,
  };
}

async function guarded<T>(run: () => Promise<T>): Promise<T> {
  try {
    return await run();
  } catch (error) {
    const code = String((error as { code?: unknown })?.code);
    if (HOST_REFUSED.has(code)) throw surfaceError("SYSTEM_NOT_GRANTED", "turn on sound, display and power for Phone remote in its plugin details on the computer");
    throw error;
  }
}

export function systemSurface(system: SystemClient): BuiltinSurface {
  const levels = async (run: () => Promise<SystemControlLevels>) => phoneLevels(await guarded(run));
  const unit = (params: Record<string, unknown>) => (integer(params, "level", 0, 100) as number) / 100;
  const thenSnapshot = async (run: () => Promise<unknown>) => {
    await guarded(run);
    return phoneSystem(await system.snapshot());
  };
  return {
    plugin: SYSTEM_OWNER,
    surface: SYSTEM_SURFACE,
    title: { "zh-CN": "声音与屏幕", en: "Sound and screen" },
    card: null,
    events: ["changed"],
    methods: {
      snapshot: { level: "read", run: async () => phoneSystem(await system.snapshot()) },
      setVolume: { level: "control", bucket: "continuous", run: (params) => levels(() => system.setVolume({ level: unit(params) })) },
      setBrightness: { level: "control", bucket: "continuous", run: (params) => levels(() => system.setBrightness({ level: unit(params) })) },
      setMuted: { level: "control", bucket: "discrete", run: (params) => levels(() => system.setMuted({ muted: bool(params, "muted") === true })) },
      setAudioOutput: { level: "control", bucket: "discrete", run: (params) => thenSnapshot(() => system.setAudioOutput({ id: text(params, "id", 256) as string })) },
      setKeepAwake: { level: "control", bucket: "discrete", run: (params) => thenSnapshot(() => system.setKeepAwake({ active: bool(params, "active") === true })) },
    },
  };
}
