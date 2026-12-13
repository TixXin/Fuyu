import { folderName } from "../agents.ts";
import type { PrimaryAction } from "./primaryAction.ts";

export const STOP_GUARD_MS = 800;

export type AboutInfo = { methods?: string[] } | null | undefined;

export function supportsInterruptMethod(about: AboutInfo): boolean {
  if (!about || !Array.isArray(about.methods)) return true;
  return about.methods.includes("control.interrupt");
}

export function shouldHideStopForOldDesktop(input: {
  online: boolean;
  working: boolean;
  canInterrupt: boolean;
  about: AboutInfo;
}): boolean {
  if (!input.online || !input.working || !input.canInterrupt) return false;
  if (!input.about || !Array.isArray(input.about.methods)) return false;
  return !supportsInterruptMethod(input.about);
}

export function isOutdatedMethodError(error: unknown): boolean {
  const code = typeof (error as { code?: unknown })?.code === "string" ? String((error as { code?: unknown }).code) : "";
  if (code === "UNKNOWN_METHOD" || code === "METHOD_NOT_FOUND" || code === "NO_METHOD" || code === "no-method") return true;
  const message = error instanceof Error ? error.message : String(error ?? "");
  return /unknown method/i.test(message);
}

export function nextStopGuard(
  prevAction: PrimaryAction | null,
  nextAction: PrimaryAction,
  currentUntil: number,
  now: number,
): number {
  if (nextAction !== "stop") return 0;
  if (prevAction !== null && prevAction !== "stop") return now + STOP_GUARD_MS;
  return currentUntil > now ? currentUntil : 0;
}

export function stopGuardRemaining(guardUntil: number, now: number): number {
  return Math.max(0, guardUntil - now);
}

export function stopButtonState(input: {
  action: PrimaryAction;
  online: boolean;
  guarded: boolean;
  busy: boolean;
}): { disabled: boolean; muted: boolean } {
  if (input.action === "stop") {
    if (!input.online) return { disabled: true, muted: true };
    if (input.guarded || input.busy) return { disabled: true, muted: false };
    return { disabled: false, muted: false };
  }
  const idle = input.action === "idle";
  return { disabled: idle || input.busy, muted: idle };
}

export function formatSessionSubtitle(input: {
  agent: string;
  cwd?: string | null;
  remoteHost?: string | null;
  computerName?: string | null;
  showComputer: boolean;
}): string {
  const folder = folderName(input.cwd);
  return [input.agent, folder, input.remoteHost, input.showComputer ? input.computerName : null].filter(Boolean).join(" · ");
}
