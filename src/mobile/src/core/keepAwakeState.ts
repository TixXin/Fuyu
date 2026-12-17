import type { DesktopKeepAwakeEvent } from "./client.ts";
import type { PairedDesktop } from "./pairStore.ts";

export type KeepAwakeDisplaySource = "live" | "about" | "system" | "legacy" | "none";

export type KeepAwakeDisplayState = {
  active: boolean;
  source: KeepAwakeDisplaySource;
};

export function readKeepAwakeEvent(value: unknown): DesktopKeepAwakeEvent | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  if (typeof record.active !== "boolean") return null;
  return {
    active: record.active,
    ...(typeof record.agentActive === "boolean" ? { agentActive: record.agentActive } : {}),
    ...(typeof record.manualActive === "boolean" ? { manualActive: record.manualActive } : {}),
  };
}

export function resolveDesktopKeepAwake(input: {
  about?: { keepAwake?: boolean; keepAwakeActive?: boolean } | null;
  system?: { keepAwakeActive?: boolean; keepAwake?: boolean } | null;
  live?: DesktopKeepAwakeEvent | null;
}): KeepAwakeDisplayState {
  if (input.live) return { active: input.live.active, source: "live" };
  if (typeof input.about?.keepAwakeActive === "boolean") {
    return { active: input.about.keepAwakeActive, source: "about" };
  }
  if (typeof input.system?.keepAwakeActive === "boolean") {
    return { active: input.system.keepAwakeActive, source: "system" };
  }
  if (input.system?.keepAwake === true) {
    return { active: true, source: "system" };
  }
  if (input.about?.keepAwake === true) {
    return { active: true, source: "legacy" };
  }
  return { active: false, source: "none" };
}

export function hasWakeTargets(paired: PairedDesktop | null | undefined): boolean {
  return Array.isArray(paired?.wake) && paired.wake.length > 0;
}
