import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type KeepAwakeSnapshot = {
  active: boolean;
  agentActive: boolean;
  manualActive: boolean;
  keepDisplay: boolean;
  manualExpiresAt: number | null;
};

export const EMPTY_KEEP_AWAKE: KeepAwakeSnapshot = {
  active: false,
  agentActive: false,
  manualActive: false,
  keepDisplay: false,
  manualExpiresAt: null,
};

export const KEEP_AWAKE_EVENT = "keep-awake-changed";

function normalizeSnapshot(value: unknown): KeepAwakeSnapshot {
  if (!value || typeof value !== "object") return EMPTY_KEEP_AWAKE;
  const raw = value as Partial<KeepAwakeSnapshot>;
  return {
    active: raw.active === true,
    agentActive: raw.agentActive === true,
    manualActive: raw.manualActive === true,
    keepDisplay: raw.keepDisplay === true,
    manualExpiresAt: typeof raw.manualExpiresAt === "number" && Number.isFinite(raw.manualExpiresAt) ? raw.manualExpiresAt : null,
  };
}

export async function getKeepAwakeState(): Promise<KeepAwakeSnapshot> {
  if (!isTauri()) return EMPTY_KEEP_AWAKE;
  return normalizeSnapshot(await invoke<KeepAwakeSnapshot>("get_keep_awake_state"));
}

export async function setKeepAwakeManual(enabled: boolean, durationMinutes: number | null): Promise<KeepAwakeSnapshot> {
  if (!isTauri()) {
    return {
      ...EMPTY_KEEP_AWAKE,
      active: enabled,
      manualActive: enabled,
      manualExpiresAt: enabled && durationMinutes ? Date.now() + durationMinutes * 60_000 : null,
    };
  }
  return normalizeSnapshot(await invoke<KeepAwakeSnapshot>("set_keep_awake_manual", { enabled, durationMinutes }));
}

export async function setKeepAwakePolicy(agentActive: boolean, keepDisplay: boolean): Promise<KeepAwakeSnapshot> {
  if (!isTauri()) {
    return { ...EMPTY_KEEP_AWAKE, active: agentActive, agentActive, keepDisplay };
  }
  return normalizeSnapshot(await invoke<KeepAwakeSnapshot>("set_keep_awake_policy", { agentActive, keepDisplay }));
}

export async function listenKeepAwakeChanged(handler: (snapshot: KeepAwakeSnapshot) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  return listen<KeepAwakeSnapshot>(KEEP_AWAKE_EVENT, (event) => {
    handler(normalizeSnapshot(event.payload));
  });
}
