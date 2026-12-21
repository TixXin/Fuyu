import type { TextKey } from "../../i18n/zh.ts";

export type ReplyCapabilities = {
  canSendPrompt?: boolean;
  needsUnlock?: boolean;
  needsDesktopControl?: boolean;
  bringsToFront?: boolean;
  canInterrupt?: boolean;
  canSteer?: boolean;
  reasonCode?: string;
};

export type ReplyBlockKind =
  | "control-off"
  | "unsupported"
  | "accessibility"
  | "automation"
  | "ide-extension"
  | "no-channel"
  | "old-desktop"
  | "legacy-cannot-reply";

export type ReplyActionKind = "recheck" | "open-desktop" | "open-computers";

export type ReplyBlockAction = {
  kind: ReplyActionKind;
  labelKey: TextKey;
  hintKey: TextKey;
};

export type ReplyBlock = {
  kind: ReplyBlockKind;
  titleKey: TextKey;
  bodyKey?: TextKey;
  action?: ReplyBlockAction;
};

export type ReplyAvailability = {
  canCompose: boolean;
  screenLocked: boolean;
  block: ReplyBlock | null;
  stopOnly?: ReplyBlock;
};

export type ReplyAvailabilityInput = {
  online: boolean;
  working: boolean;
  caps: ReplyCapabilities | null;
  capsError?: string | null;
  about?: { methods?: string[] } | null;
  demo?: boolean;
};

const OUTDATED_CODES = new Set(["DESKTOP_TOO_OLD", "UNKNOWN_METHOD", "METHOD_NOT_FOUND", "NO_METHOD", "no-method"]);

const RECHECK_ACTION: ReplyBlockAction = {
  kind: "recheck",
  labelKey: "replyActionRecheck",
  hintKey: "replyActionRecheckHint",
};

const OPEN_DESKTOP_ACTION: ReplyBlockAction = {
  kind: "open-desktop",
  labelKey: "replyActionOpenDesktop",
  hintKey: "replyActionOpenDesktopHint",
};

const OPEN_COMPUTERS_ACTION: ReplyBlockAction = {
  kind: "open-computers",
  labelKey: "replyActionOpenComputers",
  hintKey: "replyActionOpenComputersHint",
};

function isOutdatedCode(code: string | null | undefined): boolean {
  return typeof code === "string" && OUTDATED_CODES.has(code);
}

function isOldDesktop(input: ReplyAvailabilityInput): boolean {
  if (isOutdatedCode(input.caps?.reasonCode)) return true;
  if (isOutdatedCode(input.capsError)) return true;
  if (input.online && Array.isArray(input.about?.methods) && !input.about.methods.includes("control.sendPrompt")) return true;
  return false;
}

export function isScreenLockedCaps(caps: ReplyCapabilities | null | undefined): boolean {
  if (!caps) return false;
  if (caps.reasonCode === "DESKTOP_CONTROL_NOT_GRANTED" || caps.needsDesktopControl === true) return false;
  if (caps.reasonCode === "SCREEN_LOCKED") return true;
  return caps.canSendPrompt === true && caps.needsUnlock === true && !caps.reasonCode;
}

export function isUnlockSensitiveCaps(caps: ReplyCapabilities | null | undefined): boolean {
  if (!caps) return false;
  return caps.bringsToFront === true || isScreenLockedCaps(caps);
}

export function resolveReplyAvailability(input: ReplyAvailabilityInput): ReplyAvailability {
  const result = resolveAvailability(input);
  if (!input.working || !input.caps?.canInterrupt || result.block) return result;
  const idle = resolveAvailability({ ...input, working: false });
  return idle.block ? { canCompose: true, screenLocked: false, block: null, stopOnly: idle.block } : result;
}

function resolveAvailability(input: ReplyAvailabilityInput): ReplyAvailability {
  if (isOldDesktop(input)) {
    if (input.working && input.caps?.canInterrupt) return { canCompose: true, screenLocked: false, block: null };
    return {
      canCompose: false,
      screenLocked: false,
      block: {
        kind: "old-desktop",
        titleKey: "replyReasonOldDesktopTitle",
        bodyKey: "replyReasonOldDesktopBody",
        action: input.demo ? RECHECK_ACTION : OPEN_COMPUTERS_ACTION,
      },
    };
  }

  const { caps } = input;
  if (!caps) return { canCompose: true, screenLocked: false, block: null };

  if (caps.reasonCode === "DESKTOP_CONTROL_NOT_GRANTED" || caps.needsDesktopControl === true) {
    if (input.working && caps.canInterrupt) return { canCompose: true, screenLocked: false, block: null };
    return {
      canCompose: false,
      screenLocked: false,
      block: {
        kind: "control-off",
        titleKey: "replyReasonControlOffTitle",
        bodyKey: "replyReasonControlOffBody",
        action: RECHECK_ACTION,
      },
    };
  }

  if (isScreenLockedCaps(caps)) {
    return { canCompose: true, screenLocked: true, block: null };
  }

  if (caps.canSendPrompt === true) {
    return { canCompose: true, screenLocked: false, block: null };
  }

  if (input.working && caps.canInterrupt) {
    return { canCompose: true, screenLocked: false, block: null };
  }

  switch (caps.reasonCode) {
    case "NO_ACCESSIBILITY":
      return {
        canCompose: false,
        screenLocked: false,
        block: {
          kind: "accessibility",
          titleKey: "replyReasonAccessTitle",
          bodyKey: "replyReasonAccessBody",
          action: RECHECK_ACTION,
        },
      };
    case "NO_AUTOMATION":
      return {
        canCompose: false,
        screenLocked: false,
        block: {
          kind: "automation",
          titleKey: "replyReasonAutomationTitle",
          bodyKey: "replyReasonAutomationBody",
          action: RECHECK_ACTION,
        },
      };
    case "NEEDS_IDE_EXTENSION":
      return {
        canCompose: false,
        screenLocked: false,
        block: {
          kind: "ide-extension",
          titleKey: "replyReasonExtensionTitle",
          bodyKey: "replyReasonExtensionBody",
          action: RECHECK_ACTION,
        },
      };
    case "UNSUPPORTED": {
      const canOpenDesktop = !input.demo && (!Array.isArray(input.about?.methods) || input.about.methods.includes("surfaces.list"));
      return {
        canCompose: false,
        screenLocked: false,
        block: {
          kind: "unsupported",
          titleKey: "replyReasonUnsupportedTitle",
          bodyKey: "replyReasonUnsupportedBody",
          action: canOpenDesktop ? OPEN_DESKTOP_ACTION : RECHECK_ACTION,
        },
      };
    }
    case "NO_CONTROL_CHANNEL":
      return {
        canCompose: false,
        screenLocked: false,
        block: {
          kind: "no-channel",
          titleKey: "replyReasonChannelTitle",
          bodyKey: "replyReasonChannelBody",
          action: RECHECK_ACTION,
        },
      };
    default:
      return {
        canCompose: false,
        screenLocked: false,
        block: {
          kind: "legacy-cannot-reply",
          titleKey: "sessionCannotReply",
        },
      };
  }
}
