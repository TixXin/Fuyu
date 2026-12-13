import { hostedAvailable } from "../../core/client.ts";

export const LOAD_TIMEOUT_MS = 8000;

export type ScreenStateKind = "loading" | "empty" | "error" | "offline" | "noPermission" | "oldDesktop" | "ready";

export type ScreenStateInput = {
  online: boolean;
  hasData: boolean;
  isEmpty?: boolean;
  error?: string | null;
  timedOut?: boolean;
  allowed?: boolean;
  oldDesktop?: boolean;
  requiredMethod?: string;
  aboutMethods?: readonly string[] | null;
};

export function isOldDesktopError(code: string | null | undefined): boolean {
  return code === "UNKNOWN_METHOD" || code === "UNAVAILABLE" || code === "UNSUPPORTED";
}

export function isNoPermissionError(code: string | null | undefined): boolean {
  return code === "NOT_GRANTED" || code === "DENIED" || code === "COMPUTER_NOT_GRANTED";
}

export function isMissingMethod(aboutMethods: readonly string[] | null | undefined, method: string): boolean {
  return Array.isArray(aboutMethods) && !aboutMethods.includes(method);
}

export function readAboutMethods(answer: unknown): string[] | null {
  if (!answer || typeof answer !== "object" || Array.isArray(answer)) return null;
  const methods = (answer as { methods?: unknown }).methods;
  if (!Array.isArray(methods)) return null;
  return methods.filter((item): item is string => typeof item === "string");
}

export function resolveScreenState(input: ScreenStateInput): ScreenStateKind {
  if (input.oldDesktop || (input.requiredMethod && isMissingMethod(input.aboutMethods, input.requiredMethod)) || isOldDesktopError(input.error)) {
    return "oldDesktop";
  }
  if (input.allowed === false || isNoPermissionError(input.error)) {
    return "noPermission";
  }
  if (!input.online && !input.hasData) {
    return "offline";
  }
  if (!input.hasData && (input.error || input.timedOut)) {
    return "error";
  }
  if (!input.hasData) {
    return "loading";
  }
  if (input.isEmpty) {
    return "empty";
  }
  return "ready";
}

export const SHOW_HOSTED_RELAY_OPTION = hostedAvailable();
export type LinkModeOption = "auto" | "direct" | "selfHost" | "hosted";

export function visibleLinkModes(showHosted = SHOW_HOSTED_RELAY_OPTION): LinkModeOption[] {
  return showHosted ? ["auto", "direct", "selfHost", "hosted"] : ["auto", "direct", "selfHost"];
}
