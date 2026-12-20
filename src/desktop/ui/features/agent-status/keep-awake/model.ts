import type { AgentKeepAwakeScope } from "../agentSettings";
import type { KeepAwakeSnapshot } from "./api";

export const KEEP_AWAKE_PRESET_MINUTES = [30, 60, 120] as const;

export type KeepAwakeManualOption = "off" | "30" | "60" | "120" | "indefinite";

export type KeepAwakeStatusLabels = {
  off: string;
  agentOnly: string;
  manualIndefinite: string;
  manualTimed: (remaining: string) => string;
  bothIndefinite: string;
  bothTimed: (remaining: string) => string;
  lessThanMinute: string;
  minutes: (minutes: number) => string;
  hours: (hours: number) => string;
  hoursMinutes: (hours: number, minutes: number) => string;
};

export function shouldKeepAwakeForAgents(
  sessions: readonly { phase: string }[],
  enabled: boolean,
  approvalPending = false,
): boolean {
  if (!enabled) return false;
  if (approvalPending) return true;
  return sessions.some((session) => session.phase === "running" || session.phase === "waiting");
}

export function shouldKeepAwakeForAgentsPolicy(input: {
  sessions: readonly { phase: string }[];
  enabled: boolean;
  scope: AgentKeepAwakeScope;
  allowOnBattery: boolean;
  phoneConnected: boolean;
  onBattery: boolean;
  approvalPending?: boolean;
}): boolean {
  if (!shouldKeepAwakeForAgents(input.sessions, input.enabled, input.approvalPending)) return false;
  if (input.onBattery && !input.allowOnBattery) return false;
  return input.scope === "always" || input.phoneConnected;
}

export function remainingMinutes(expiresAt: number | null, nowMs: number): number | null {
  if (expiresAt === null) return null;
  return Math.max(0, Math.ceil((expiresAt - nowMs) / 60_000));
}

export function formatRemainingMinutes(
  minutes: number,
  labels: Pick<KeepAwakeStatusLabels, "lessThanMinute" | "minutes" | "hours" | "hoursMinutes">,
): string {
  if (minutes <= 1) return labels.lessThanMinute;
  if (minutes < 60) return labels.minutes(minutes);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? labels.hours(hours) : labels.hoursMinutes(hours, rest);
}

export function keepAwakeStatusText(
  snapshot: KeepAwakeSnapshot,
  nowMs: number,
  labels: KeepAwakeStatusLabels,
): string {
  const manualLive = snapshot.manualActive && (snapshot.manualExpiresAt === null || snapshot.manualExpiresAt > nowMs);
  if (!manualLive && !snapshot.agentActive) return labels.off;
  if (!manualLive) return labels.agentOnly;
  const mins = remainingMinutes(snapshot.manualExpiresAt, nowMs);
  if (mins === null) {
    return snapshot.agentActive ? labels.bothIndefinite : labels.manualIndefinite;
  }
  const formatted = formatRemainingMinutes(mins, labels);
  return snapshot.agentActive ? labels.bothTimed(formatted) : labels.manualTimed(formatted);
}

export function manualOptionPayload(option: KeepAwakeManualOption): { enabled: boolean; durationMinutes: number | null } {
  if (option === "off") return { enabled: false, durationMinutes: null };
  if (option === "indefinite") return { enabled: true, durationMinutes: null };
  return { enabled: true, durationMinutes: Number(option) };
}

export function selectedManualOption(snapshot: KeepAwakeSnapshot, nowMs: number): KeepAwakeManualOption {
  const manualLive = snapshot.manualActive && (snapshot.manualExpiresAt === null || snapshot.manualExpiresAt > nowMs);
  if (!manualLive) return "off";
  if (snapshot.manualExpiresAt === null) return "indefinite";
  const mins = remainingMinutes(snapshot.manualExpiresAt, nowMs) ?? 0;
  if (mins <= 30) return "30";
  if (mins <= 60) return "60";
  return "120";
}
