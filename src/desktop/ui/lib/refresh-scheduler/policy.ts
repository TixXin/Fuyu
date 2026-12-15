import type { PowerMode } from "../settings/types";

export type RefreshPolicyState = {
  userMode: PowerMode;
  systemLowPower: boolean;
  active: boolean;
  hidden: boolean;
};

export type RefreshScheduleSpec = {
  id: string;
  normalMs: number;
  collapsedNormalMs?: number | null;
  smartCollapsedMs?: number | null;
  saverActiveMs?: number | null;
  saverCollapsedMs?: number | null;
  critical?: boolean;
  runWhenHidden?: boolean;
  refreshOnWake?: boolean;
};

export const AGENT_SESSIONS_BUSY_INTERVAL_MS = 1_000;
export const AGENT_SESSIONS_SAVER_BUSY_INTERVAL_MS = 3_000;
export const AGENT_SESSIONS_IDLE_INTERVAL_MS = 3_000;

export const AGENT_SESSIONS_REFRESH_SPEC: RefreshScheduleSpec = {
  id: "agent-sessions",
  normalMs: AGENT_SESSIONS_BUSY_INTERVAL_MS,
  collapsedNormalMs: AGENT_SESSIONS_BUSY_INTERVAL_MS,
  smartCollapsedMs: AGENT_SESSIONS_BUSY_INTERVAL_MS,
  saverActiveMs: AGENT_SESSIONS_BUSY_INTERVAL_MS,
  saverCollapsedMs: AGENT_SESSIONS_SAVER_BUSY_INTERVAL_MS,
  refreshOnWake: true,
};

export function resolveEffectivePowerMode(userMode: PowerMode, systemLowPower: boolean): PowerMode {
  return systemLowPower ? "saver" : userMode;
}

export function resolveTaskInterval(spec: RefreshScheduleSpec, state: RefreshPolicyState): number | null {
  if (spec.critical) return spec.normalMs;
  if (state.hidden && !spec.runWhenHidden) return null;
  const effective = resolveEffectivePowerMode(state.userMode, state.systemLowPower);
  if (effective === "normal") {
    if (state.active) return spec.normalMs;
    return spec.collapsedNormalMs === undefined ? spec.normalMs : spec.collapsedNormalMs;
  }
  if (effective === "smart") {
    if (state.active) return spec.normalMs;
    return spec.smartCollapsedMs === undefined ? Math.round(spec.normalMs * 3) : spec.smartCollapsedMs;
  }
  if (state.active) {
    return spec.saverActiveMs === undefined ? Math.round(spec.normalMs * 2) : spec.saverActiveMs;
  }
  return spec.saverCollapsedMs === undefined ? null : spec.saverCollapsedMs;
}

export function shouldRefreshOnWake(
  spec: RefreshScheduleSpec,
  prevInterval: number | null,
  nextInterval: number | null,
  lastRunAt: number,
  now: number,
): boolean {
  if (nextInterval === null || spec.refreshOnWake === false) return false;
  const spedUp = prevInterval === null || nextInterval < prevInterval;
  if (!spedUp) return false;
  if (lastRunAt <= 0) return true;
  return now - lastRunAt >= nextInterval;
}
