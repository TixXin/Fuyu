import { firstParam } from "../../core/routeParams.ts";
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

export function resolveSessionTitle(
  paramTitle: unknown,
  liveTitle: string | null | undefined,
  fallback: string,
): string {
  const live = typeof liveTitle === "string" ? liveTitle.trim() : "";
  if (live) return live;
  const param = firstParam(paramTitle, 200);
  return param || fallback;
}

export function formatSessionSubtitle(input: {
  agent: string;
  cwd?: unknown;
  remoteHost?: string | null;
  computerName?: string | null;
  showComputer: boolean;
}): string {
  const folder = folderName(input.cwd);
  return [input.agent, folder, input.remoteHost, input.showComputer ? input.computerName : null].filter(Boolean).join(" · ");
}

export function latestMessageSeq(messages: readonly { seq: number }[] | null | undefined): number | null {
  if (!messages || messages.length === 0) return null;
  let max = messages[0].seq;
  for (let i = 1; i < messages.length; i += 1) {
    if (messages[i].seq > max) max = messages[i].seq;
  }
  return max;
}

export function hasFreshTailMessage(
  prevLatestSeq: number | null,
  nextLatestSeq: number | null,
  away: boolean,
): boolean {
  if (!away || prevLatestSeq === null || nextLatestSeq === null) return false;
  return nextLatestSeq > prevLatestSeq;
}

export type SessionBodyState =
  | "ready"
  | "loading"
  | "timeout"
  | "offline"
  | "connecting"
  | "outdated"
  | "no-permission"
  | "error"
  | "empty";

export function resolveSessionBodyState(input: {
  link: "online" | "connecting" | "offline" | "idle";
  messages: readonly unknown[] | null;
  problem: string | null;
  loadingTimedOut: boolean;
  hasLiveOverlay: boolean;
  about: AboutInfo;
}): SessionBodyState {
  if (input.messages !== null && input.messages.length > 0) return "ready";
  if (
    (input.about && Array.isArray(input.about.methods) && !input.about.methods.includes("transcript.tail")) ||
    input.problem === "UNKNOWN_METHOD" ||
    input.problem === "METHOD_NOT_FOUND" ||
    input.problem === "NO_METHOD" ||
    input.problem === "no-method"
  ) {
    return "outdated";
  }
  if (input.problem === "DENIED" || input.problem === "FORBIDDEN" || input.problem === "UNAUTHORIZED") {
    return "no-permission";
  }
  const disconnected = input.link === "offline" || input.link === "idle";
  if (input.problem) return disconnected ? "offline" : "error";
  if (disconnected) return "offline";
  if (input.messages === null) {
    if (input.link === "connecting") return input.loadingTimedOut ? "timeout" : "connecting";
    return input.loadingTimedOut ? "timeout" : "loading";
  }
  if (input.hasLiveOverlay) return "ready";
  return "empty";
}

export type EarlierFooterState = "none" | "button" | "loading" | "old-desktop";

export function resolveEarlierFooterState(input: {
  canLoadEarlier: boolean;
  loadingEarlier: boolean;
  earlierLimited: boolean;
}): EarlierFooterState {
  if (input.loadingEarlier) return "loading";
  if (input.canLoadEarlier) return "button";
  if (input.earlierLimited) return "old-desktop";
  return "none";
}
